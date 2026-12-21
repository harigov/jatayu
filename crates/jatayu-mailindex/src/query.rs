//! Translating [`MailQuery`] into the boolean, term, phrase and range
//! queries tantivy understands.
//!
//! # The shape of the translation
//!
//! [`MailQuery::any_of`] is an OR of groups, each group an AND of clauses —
//! [`build`] mirrors that exactly: an outer [`BooleanQuery`] of `Should`
//! clauses, one per group, each itself a [`BooleanQuery`] of `Must` (or
//! `MustNot`, for a negated clause) sub-queries. A negated group that is
//! *only* `MustNot` clauses (`-spam` on its own, say) is anchored against
//! [`AllQuery`] — tantivy's boolean query has no way to score "everything
//! except this" without a positive clause to start from, the same reason
//! every other boolean search engine needs the same trick.
//!
//! # Free text
//!
//! A clause with no field operator searches `subject`, `body_text`, the
//! message's labels and `from`, `to` and `cc` at once, `Should`-joined — the
//! same "search everything" behaviour Gmail's own bare-word search gives. A
//! field operator (`from:`, `subject:`, …) narrows to that one field.
//!
//! # Partial words
//!
//! An unquoted word is matched as a prefix, so typing `deep` finds a message
//! about `deepseek`; quoted phrases keep exact phrase semantics. Addresses
//! are matched through their ordinary word tokens (and the whole-address
//! token for a quoted address), so a partial name or a partial local part
//! finds the sender too.
//!
//! # Dates
//!
//! [`DateBound::Relative`] is resolved against `now`, passed in by the
//! caller rather than read from the clock here — see that variant's docs
//! in `jatayu_core::mailsearch` for why resolving it at parse time would
//! be wrong, and [`crate::index::MailIndex::search`] for where `now` comes
//! from.

use std::ops::Bound;

use jatayu_core::{
    Clause, DateBound, MailQuery, QueryGroup, QueryOp as Op, RelUnit, SearchCursor, TextMatch,
};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use tantivy::Index;
use tantivy::query::{
    AllQuery, BooleanQuery, EmptyQuery, FuzzyTermQuery, Occur, PhraseQuery, Query, RangeQuery,
    TermQuery, TermSetQuery,
};
use tantivy::schema::{Field, IndexRecordOption, Term};

use crate::schema::Fields;
use crate::tokenizer::address_tokens;

/// Translate `query`, resolving any relative date against `now`.
pub fn build(index: &Index, fields: &Fields, query: &MailQuery, now: Timestamp) -> Box<dyn Query> {
    let base = build_any_of(index, fields, &query.any_of, now);
    let mut musts: Vec<(Occur, Box<dyn Query>)> = vec![(Occur::Must, base)];
    if !query.accounts.is_empty() {
        musts.push((Occur::Must, accounts_filter(fields, &query.accounts)));
    }
    if let Some(threads) = &query.threads {
        musts.push((Occur::Must, threads_filter(fields, threads)));
    }
    match musts.len() {
        1 => musts.pop().expect("len checked above").1,
        _ => Box::new(BooleanQuery::new(musts)),
    }
}

/// The keyset boundary for a page after `cursor`: everything strictly
/// "later" than it in the total order [`crate::index::MailIndex`] enforces
/// (date descending, `message_key` descending as the deterministic
/// tiebreak) — see that module's docs on why the tiebreak is `message_key`
/// and not the ranking score.
pub fn cursor_filter(fields: &Fields, cursor: &SearchCursor) -> Box<dyn Query> {
    let cursor_date = cursor.date.as_microsecond();
    let older_date: Box<dyn Query> = Box::new(RangeQuery::new(
        Bound::Unbounded,
        Bound::Excluded(Term::from_field_i64(fields.date, cursor_date)),
    ));
    let same_date_and_key: Box<dyn Query> = Box::new(BooleanQuery::new(vec![
        (
            Occur::Must,
            Box::new(TermQuery::new(
                Term::from_field_i64(fields.date, cursor_date),
                IndexRecordOption::Basic,
            )) as Box<dyn Query>,
        ),
        (
            Occur::Must,
            Box::new(RangeQuery::new(
                Bound::Unbounded,
                Bound::Excluded(Term::from_field_text(fields.message_key, &cursor.message_key)),
            )) as Box<dyn Query>,
        ),
    ]));
    Box::new(BooleanQuery::new(vec![
        (Occur::Should, older_date),
        (Occur::Should, same_date_and_key),
    ]))
}

fn accounts_filter(fields: &Fields, accounts: &[String]) -> Box<dyn Query> {
    if accounts.len() == 1 {
        return raw_term(fields.account, &accounts[0]);
    }
    let subs = accounts.iter().map(|a| (Occur::Should, raw_term(fields.account, a))).collect();
    Box::new(BooleanQuery::new(subs))
}

/// Restrict matching documents to the named thread keys. `thread_key` is a
/// STRING field, so each key is one exact term; `TermSetQuery` matches the
/// set through a dictionary automaton rather than one boolean clause per
/// thread, which is what lets a category's whole set of threads narrow a
/// query without exploding into tens of thousands of sub-queries.
fn threads_filter(fields: &Fields, threads: &[String]) -> Box<dyn Query> {
    if threads.is_empty() {
        return Box::new(EmptyQuery);
    }
    let terms = threads.iter().map(|t| Term::from_field_text(fields.thread_key, t));
    Box::new(TermSetQuery::new(terms))
}

fn build_any_of(
    index: &Index,
    fields: &Fields,
    groups: &[QueryGroup],
    now: Timestamp,
) -> Box<dyn Query> {
    match groups.len() {
        0 => Box::new(AllQuery),
        1 => build_group(index, fields, &groups[0], now),
        _ => {
            let subs = groups
                .iter()
                .map(|g| (Occur::Should, build_group(index, fields, g, now)))
                .collect();
            Box::new(BooleanQuery::new(subs))
        }
    }
}

fn build_group(
    index: &Index,
    fields: &Fields,
    group: &QueryGroup,
    now: Timestamp,
) -> Box<dyn Query> {
    if group.clauses.is_empty() {
        return Box::new(AllQuery);
    }
    // `category:` and `has:invite` are not in the index, which therefore
    // cannot say whether a message holds to one, either way round.
    // `jatayu-service`'s `search_mail` takes them out before asking and
    // checks the threads itself; a caller that asks the index directly (the
    // assistant's own mail search) gets nothing for a group with one rather
    // than everything -- mail outside the category handed back as in it,
    // ready to be archived.
    if group.clauses.iter().any(|c| matches!(c.op, Op::Category(_) | Op::HasInvite)) {
        return Box::new(EmptyQuery);
    }
    let subs: Vec<(Occur, Box<dyn Query>)> = group
        .clauses
        .iter()
        .map(|c: &Clause| {
            let occur = if c.negate { Occur::MustNot } else { Occur::Must };
            (occur, build_clause(index, fields, &c.op, now))
        })
        .collect();
    if subs.iter().all(|(o, _)| *o == Occur::MustNot) {
        // See the module docs: an all-negative group needs a positive
        // anchor or tantivy's boolean query matches nothing at all.
        let mut anchored = vec![(Occur::Must, Box::new(AllQuery) as Box<dyn Query>)];
        anchored.extend(subs);
        Box::new(BooleanQuery::new(anchored))
    } else {
        Box::new(BooleanQuery::new(subs))
    }
}

fn build_clause(index: &Index, fields: &Fields, op: &Op, now: Timestamp) -> Box<dyn Query> {
    match op {
        Op::Text(m) => free_text_query(index, fields, m),
        Op::From(m) => address_field_query(fields.from, m),
        Op::To(m) => address_field_query(fields.to, m),
        Op::Cc(m) => address_field_query(fields.cc, m),
        Op::Subject(m) => text_field_query(index, fields.subject, m),
        Op::HasAttachment => bool_term(fields.has_attachment, true),
        Op::IsUnread => bool_term(fields.unread, true),
        Op::IsRead => bool_term(fields.unread, false),
        Op::IsStarred => bool_term(fields.starred, true),
        Op::In(mailbox) => raw_term(fields.mailboxes, mailbox),
        Op::Label(label) => raw_term(fields.labels, label),
        // Not indexed: `build_group` has already answered for a group
        // holding one of these.
        Op::Category(_) | Op::HasInvite => Box::new(EmptyQuery),
        Op::Before(d) => {
            date_range(fields.date, Bound::Unbounded, Bound::Excluded(resolve_date(*d, now)))
        }
        Op::After(d) => {
            date_range(fields.date, Bound::Excluded(resolve_date(*d, now)), Bound::Unbounded)
        }
        Op::OlderThan(d) => {
            date_range(fields.date, Bound::Unbounded, Bound::Excluded(resolve_date(*d, now)))
        }
        Op::NewerThan(d) => {
            date_range(fields.date, Bound::Excluded(resolve_date(*d, now)), Bound::Unbounded)
        }
        Op::OnOrAfter(ts) => {
            date_range(fields.date, Bound::Included(ts.as_microsecond()), Bound::Unbounded)
        }
        Op::OnOrBefore(ts) => {
            date_range(fields.date, Bound::Unbounded, Bound::Included(ts.as_microsecond()))
        }
    }
}

/// A bare word or phrase, matched against every text-bearing field at once.
fn free_text_query(index: &Index, fields: &Fields, m: &TextMatch) -> Box<dyn Query> {
    let subs: Vec<(Occur, Box<dyn Query>)> = vec![
        (Occur::Should, text_field_query(index, fields.subject, m)),
        (Occur::Should, text_field_query(index, fields.body_text, m)),
        (Occur::Should, text_field_query(index, fields.labels_text, m)),
        (Occur::Should, address_field_query(fields.from, m)),
        (Occur::Should, address_field_query(fields.to, m)),
        (Occur::Should, address_field_query(fields.cc, m)),
    ];
    Box::new(BooleanQuery::new(subs))
}

/// `subject` and `body_text` are indexed with
/// [`crate::tokenizer::CjkAwareTokenizer`] (see `schema.rs`); this runs the
/// same analyser over the query value so the terms line up with what was
/// indexed -- including a CJK substring tokenising to the same bigrams the
/// original text did.
fn text_field_query(index: &Index, field: Field, m: &TextMatch) -> Box<dyn Query> {
    let terms = tokenize(index, crate::tokenizer::CJK_AWARE_TOKENIZER, field, &m.text);
    if m.phrase { make_query(terms, true) } else { make_prefix_query(terms) }
}

/// `from`, `to` and `cc` use [`crate::tokenizer::address_tokens`] directly
/// rather than going through the registered analyser, and additionally
/// prefer an exact whole-address match when the value tokenised to exactly
/// one address run covering the whole value — see that module's docs.
fn address_field_query(field: Field, m: &TextMatch) -> Box<dyn Query> {
    let tokens = address_tokens(&m.text);
    if tokens.is_empty() {
        return Box::new(EmptyQuery);
    }
    let whole = tokens
        .iter()
        .find(|t| t.position_length > 1 && t.offset_from == 0 && t.offset_to == m.text.len());
    if !m.phrase {
        if let Some(whole) = whole {
            let term = Term::from_field_text(field, &whole.text);
            // A complete address is matched exactly, so `alice@example.com`
            // does not match `alice@example.com.evil`; an incomplete one
            // (no dotted domain yet) matches as a prefix so `from:noreply@deep`
            // reaches `noreply@deepseek.com`.
            if complete_address(&whole.text) {
                return Box::new(TermQuery::new(term, IndexRecordOption::WithFreqsAndPositions));
            }
            return one_term(term, true);
        }
        // A bare word or name (`from:ali`) matches the indexed words of the
        // address as prefixes. A value with `@` but no complete whole-address
        // token falls through here too, without the old cross-recipient
        // whole-address match.
        let terms: Vec<Term> = tokens
            .iter()
            .filter(|t| t.position_length == 1)
            .map(|t| Term::from_field_text(field, &t.text))
            .collect();
        if terms.is_empty() {
            let terms: Vec<Term> =
                tokens.iter().map(|t| Term::from_field_text(field, &t.text)).collect();
            return make_prefix_query(terms);
        }
        return make_prefix_query(terms);
    }
    if let Some(whole) = whole {
        return Box::new(TermQuery::new(
            Term::from_field_text(field, &whole.text),
            IndexRecordOption::WithFreqsAndPositions,
        ));
    }
    let terms: Vec<Term> = tokens
        .into_iter()
        .filter(|t| t.position_length == 1)
        .map(|t| Term::from_field_text(field, &t.text))
        .collect();
    make_query(terms, true)
}

/// Whether `text` has the shape of a complete address rather than a prefix
/// of one: something before `@`, and a dotted domain after it.
fn complete_address(text: &str) -> bool {
    let Some((local, domain)) = text.rsplit_once('@') else { return false };
    !local.is_empty() && domain.len() > 1 && domain.contains('.') && !domain.ends_with('.')
}

/// Match an exact term for a quoted phrase, or a prefix of one for an
/// unquoted word. Prefix queries use a zero-distance prefix automaton, so
/// there is no cap on how many dictionary terms a common prefix expands to.
fn one_term(term: Term, prefix: bool) -> Box<dyn Query> {
    if prefix {
        Box::new(FuzzyTermQuery::new_prefix(term, 0, false))
    } else {
        Box::new(TermQuery::new(term, IndexRecordOption::WithFreqsAndPositions))
    }
}

/// Every term must match; each matches as a prefix of an indexed term.
fn make_prefix_query(terms: Vec<Term>) -> Box<dyn Query> {
    match terms.len() {
        0 => Box::new(EmptyQuery),
        1 => one_term(terms.into_iter().next().expect("len checked above"), true),
        _ => {
            let subs = terms.into_iter().map(|t| (Occur::Must, one_term(t, true))).collect();
            Box::new(BooleanQuery::new(subs))
        }
    }
}

fn tokenize(index: &Index, analyzer_name: &str, field: Field, text: &str) -> Vec<Term> {
    let Some(mut analyzer) = index.tokenizers().get(analyzer_name) else {
        return Vec::new();
    };
    let mut stream = analyzer.token_stream(text);
    let mut terms = Vec::new();
    while let Some(tok) = stream.next() {
        terms.push(Term::from_field_text(field, &tok.text));
    }
    terms
}

/// `terms.len() == 1` is always a term match. More than one is a phrase
/// (adjacent, in order) when the source was quoted, and an unordered
/// co-occurrence otherwise — `subject:"quarterly report"` requires the
/// words adjacent; `subject:mother-in-law`, never quoted but still
/// tokenising to more than one term because of the hyphen, only requires
/// both words to appear.
fn make_query(terms: Vec<Term>, phrase: bool) -> Box<dyn Query> {
    match terms.len() {
        0 => Box::new(EmptyQuery),
        1 => Box::new(TermQuery::new(
            terms.into_iter().next().expect("len checked above"),
            IndexRecordOption::WithFreqsAndPositions,
        )),
        _ if phrase => Box::new(PhraseQuery::new(terms)),
        _ => {
            let subs = terms
                .into_iter()
                .map(|t| {
                    (
                        Occur::Must,
                        Box::new(TermQuery::new(t, IndexRecordOption::WithFreqsAndPositions))
                            as Box<dyn Query>,
                    )
                })
                .collect();
            Box::new(BooleanQuery::new(subs))
        }
    }
}

fn bool_term(field: Field, value: bool) -> Box<dyn Query> {
    Box::new(TermQuery::new(Term::from_field_bool(field, value), IndexRecordOption::Basic))
}

fn raw_term(field: Field, value: &str) -> Box<dyn Query> {
    Box::new(TermQuery::new(
        Term::from_field_text(field, &value.to_lowercase()),
        IndexRecordOption::Basic,
    ))
}

fn date_range(field: Field, lower: Bound<i64>, upper: Bound<i64>) -> Box<dyn Query> {
    let map = |b: Bound<i64>| match b {
        Bound::Included(v) => Bound::Included(Term::from_field_i64(field, v)),
        Bound::Excluded(v) => Bound::Excluded(Term::from_field_i64(field, v)),
        Bound::Unbounded => Bound::Unbounded,
    };
    Box::new(RangeQuery::new(map(lower), map(upper)))
}

/// Resolve a date bound to microseconds since the epoch, at the start
/// (UTC midnight) of the day in question. `docs/plans/mail.md` gives dates
/// on `before:`/`after:`/`older_than:`/`newer_than:` at day granularity —
/// there is no `HH:MM` in the syntax — so resolving to a day's start is
/// exact for [`DateBound::Absolute`] and a reasonable, documented rounding
/// for [`DateBound::Relative`], which only ever names a *count* of days,
/// months or years, not a time of day to be that precise about.
fn resolve_date(bound: DateBound, now: Timestamp) -> i64 {
    let date = match bound {
        DateBound::Absolute(date) => date,
        DateBound::Relative { amount, unit } => {
            let today = now.to_zoned(TimeZone::UTC).date();
            // `try_*` rather than the panicking `days`/`months`/`years`:
            // `MailQuery::parse` already clamps `amount` to jiff's
            // representable range (see `clamp_relative_amount` in
            // `jatayu_core::mailsearch`), but resolving a date is not the
            // place to trust that a value reaching here always went through
            // that clamp — a panic here runs under `panic = "abort"` in
            // release, so failing this fallibly and degrading to the
            // extreme end of what a `Date` can hold is the only acceptable
            // outcome for an amount this large, in either direction.
            let span = match unit {
                RelUnit::Days => Span::new().try_days(amount),
                RelUnit::Months => Span::new().try_months(amount),
                RelUnit::Years => Span::new().try_years(amount),
            };
            match span {
                Ok(span) => today.saturating_sub(span),
                // A negative amount subtracts a negative span, which moves
                // forward in time -- so an amount too large in magnitude to
                // represent lands at the far future end; a positive amount
                // too large lands at the far past end.
                Err(_) if amount < 0 => Date::MAX,
                Err(_) => Date::MIN,
            }
        }
    };
    date_start_micros(date)
}

/// `date`'s own range (`Date::MIN..=Date::MAX`, roughly ±9999 years) is very
/// slightly wider than what a UTC midnight can convert to a [`Timestamp`] --
/// the last couple of days at each end overflow it (`jiff` 0.2.35;
/// `Timestamp`'s own valid range is a handful of days narrower than
/// `Date`'s). That was unreachable in practice while every date here came
/// from a 4-digit-year `before:`/`after:` literal or a `saturating_sub` of a
/// span jiff itself had already bounded to something reasonable -- but
/// `resolve_date`'s fallback for an out-of-range relative amount saturates
/// deliberately to `Date::MIN`/`Date::MAX` (and an in-range amount can still
/// saturate `today.saturating_sub`/`saturating_add` there too, for an amount
/// merely large rather than absurd), so this can no longer assume the
/// conversion always succeeds.
fn date_start_micros(date: Date) -> i64 {
    match date.to_zoned(TimeZone::UTC) {
        Ok(z) => z.timestamp().as_microsecond(),
        // Saturate to whichever end of `Timestamp`'s own range is on the
        // same side -- a date this far out already meant "as far as this
        // store can represent," so losing the last day or two of precision
        // here distinguishes nothing any query actually cared about.
        Err(_) if date.year() < 0 => Timestamp::MIN.as_microsecond(),
        Err(_) => Timestamp::MAX.as_microsecond(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Timestamp {
        Date::new(2024, 6, 15).unwrap().to_zoned(TimeZone::UTC).unwrap().timestamp()
    }

    /// Regression for a process-killing panic: `older_than:<huge number>d`
    /// (or `m`/`y`) used to build `Span::new().days(amount)` directly, which
    /// panics outside roughly ±7,304,484 days per jiff 0.2.35's own doc
    /// comment -- and this crate's release profile sets `panic = "abort"`,
    /// so a search query alone could kill the whole app. `resolve_date` must
    /// degrade instead.
    #[test]
    fn a_huge_relative_amount_in_every_unit_does_not_panic() {
        for unit in [RelUnit::Days, RelUnit::Months, RelUnit::Years] {
            let bound = DateBound::Relative { amount: 50_000_000, unit };
            let resolved = resolve_date(bound, now());
            assert_eq!(
                resolved,
                date_start_micros(Date::MIN),
                "an amount this far out of range must degrade to the earliest \
                 representable date, not panic"
            );
        }
    }

    /// The most direct reproduction of the bug report: `i64::MAX`, which a
    /// model calling the `search_mail` tool (whose schema advertises this
    /// exact `older_than:`/`newer_than:` syntax) could plausibly send
    /// straight through, since `digits.parse::<i64>()` in
    /// `jatayu_core::mailsearch` never range-checked its result before
    /// this fix.
    #[test]
    fn i64_max_does_not_panic_in_any_unit() {
        for unit in [RelUnit::Days, RelUnit::Months, RelUnit::Years] {
            let bound = DateBound::Relative { amount: i64::MAX, unit };
            let resolved = resolve_date(bound, now());
            assert_eq!(resolved, date_start_micros(Date::MIN));
        }
    }

    /// The mirror case: a huge *negative* amount (reachable through
    /// `older_than:-...` before the value's sign is stripped) moves forward
    /// in time instead of back, so it must degrade to the opposite end.
    #[test]
    fn i64_min_does_not_panic_and_degrades_the_other_direction() {
        for unit in [RelUnit::Days, RelUnit::Months, RelUnit::Years] {
            let bound = DateBound::Relative { amount: i64::MIN, unit };
            let resolved = resolve_date(bound, now());
            assert_eq!(resolved, date_start_micros(Date::MAX));
        }
    }

    /// An ordinary, in-range amount must still resolve exactly as before --
    /// this fix must not change behaviour for every query that was already
    /// fine.
    #[test]
    fn an_ordinary_amount_still_resolves_normally() {
        let bound = DateBound::Relative { amount: 2, unit: RelUnit::Days };
        let resolved = resolve_date(bound, now());
        let expected = date_start_micros(Date::new(2024, 6, 13).unwrap());
        assert_eq!(resolved, expected);
    }
}

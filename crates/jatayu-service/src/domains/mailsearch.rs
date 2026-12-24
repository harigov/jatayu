//! Phase 4's two read commands: `search_mail`, over the sealed tantivy
//! index `crate::mail::sync::wiring` opens, and `suggest_addresses`, over the
//! in-memory contact index `crate::mail::sync::contacts` keeps.
//!
//! Kept apart from `domains::mail` -- which owns `list_threads` and
//! `get_thread`, the two read commands phase 2 shipped with -- because both
//! commands here reach into session state (`Service::mail_index`,
//! `Service::mail_contacts`) that domain's own read commands never touch,
//! and because the query-syntax and cursor-encoding logic below is enough
//! of its own thing to read better in a file that is only about it.
//!
//! # The shape `search_mail` answers with, and why
//!
//! `docs/plans/mail.md`'s phase 4 section asks for thread summaries, "the
//! same type `list_threads` returns" -- which is
//! [`jatayu_core::mail::Thread`] itself, not a second, search-specific
//! shape. `search_mail`'s `threads` field is therefore a plain
//! `Vec<Thread>`, exactly what `ThreadPage::threads` already is, so a
//! client's row-drawing code for one list works unchanged for the other.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use jatayu_core::id::{AccountId, MailboxId, ThreadId};
use jatayu_core::mail::{Address, MailSorting, Mailbox, MailboxRole, Thread};
use jatayu_core::{Clause, MailQuery, QueryGroup, QueryOp, SearchCursor, Vault};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchMail {
    pub query: String,
    #[serde(default)]
    pub account_ids: Option<Vec<AccountId>>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
}

/// Matches `list_threads`' own default page size (`domains::mail`'s
/// `default_page_size`) -- a search result list scrolls exactly like an
/// ordinary mailbox list, so it asks for the same amount of the first page.
fn default_search_limit() -> u32 {
    50
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchMailResult {
    pub threads: Vec<Thread>,
    /// Where each of `threads` is filed, by role: a result looks like any
    /// Inbox row, and one that is not in the Inbox says where it is instead.
    pub places: std::collections::BTreeMap<ThreadId, Vec<MailboxRole>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// `search_mail`'s own opaque cursor, one microsecond timestamp and a
/// message key joined by a colon -- [`jatayu_core::mail::MailMessageId`]
/// (what a real `message_key` always is once ingest has minted one) never
/// contains one, so this cannot be confused with the key itself. Encoded
/// and decoded only here: [`SearchCursor`] itself has no `Serialize` of its
/// own, on the same "an implementation detail of the index, not the wire"
/// reasoning [`jatayu_core::store::mail::ThreadPage`]'s own opaque cursor
/// string keeps.
fn encode_cursor(cursor: SearchCursor) -> String {
    format!("{}:{}", cursor.date.as_microsecond(), cursor.message_key)
}

fn decode_cursor(raw: &str) -> Option<SearchCursor> {
    let (us, key) = raw.split_once(':')?;
    let date = Timestamp::from_microsecond(us.parse().ok()?).ok()?;
    Some(SearchCursor { date, message_key: key.to_string() })
}

/// Resolve every `in:<name>` clause [`MailQuery::parse`] produced to the
/// mailbox id(s) actually indexed under it.
///
/// `jatayu-mailindex`'s query translation matches `Op::In` against the
/// indexed `mailboxes` field as a raw term, and what gets indexed there
/// (`crate::mail::sync::passes::mail_doc`, in the sync passes) is a bare
/// mailbox UUID -- never the folder name or role a person types. Left
/// unresolved, `in:inbox` builds a query for the literal term `"inbox"`,
/// which nothing was ever indexed as, and silently matches nothing.
///
/// Resolution is scoped to `query.accounts` -- the same accounts the search
/// itself is restricted to, or every account `vault` has when
/// unrestricted, matching `search_mail`'s own "every thread this caller may
/// read" default -- and matches a name against either a mailbox's
/// [`jatayu_core::mail::MailboxRole`] (`"inbox"`, `"archive"`, ...) or its
/// literal `remote_name`, lowercased, so both `in:inbox` and a custom
/// folder or Gmail label's own name work.
///
/// A name matching more than one mailbox -- the same role, or the same
/// folder name, across several accounts -- means a positive `in:` clause
/// fans its whole group out into one OR'd copy per match, so `in:inbox`
/// reaches every account's own inbox rather than only the first one this
/// happened to find. A negated `-in:` clause instead grows in place, within
/// the same group, into one negated clause per match: "not in any of them"
/// is already what several `MustNot` clauses ANDed together mean, so there
/// is nothing to duplicate. A name matching nothing at all is left as a
/// literal string nothing was ever indexed under -- exactly today's
/// behaviour for a name nobody recognises, just no longer wrong for one
/// that does.
///
/// `mail_doc` indexes every mailbox a message is filed under, so on Gmail
/// `in:inbox` and `in:<label>` both reach a message filed under All Mail,
/// the Inbox label and a user label at once. A membership added after the
/// message was last indexed is not picked up until it is indexed again.
///
/// `known` is every account's mailboxes, read once by the caller; an account
/// asked for that is not among them is read here.
fn resolve_mailbox_names(
    vault: &Vault,
    known: &[(AccountId, Vec<Mailbox>)],
    query: MailQuery,
) -> MailQuery {
    let accounts: Vec<AccountId> = if query.accounts.is_empty() {
        known.iter().map(|(id, _)| *id).collect()
    } else {
        query.accounts.iter().filter_map(|s| s.parse().ok()).collect()
    };
    let mailboxes: Vec<Mailbox> = accounts
        .iter()
        .flat_map(|&id| match known.iter().find(|(known, _)| *known == id) {
            Some((_, mailboxes)) => mailboxes.clone(),
            None => vault.mailboxes(id).unwrap_or_default(),
        })
        .collect();

    let resolve = |name: &str| -> Vec<String> {
        let matches: Vec<String> = mailboxes
            .iter()
            .filter(|mb| mb.role.as_str() == name || mb.remote_name.to_lowercase() == name)
            .map(|mb| mb.id.to_string())
            .collect();
        if matches.is_empty() { vec![name.to_string()] } else { matches }
    };

    let mut groups = Vec::with_capacity(query.any_of.len());
    for group in query.any_of {
        // Every clause in this group, fanned out into however many copies
        // a positive `in:` match with more than one mailbox needs -- one
        // list of clauses per eventual OR'd group; starts as a single
        // empty one and only ever grows past that when such a clause is
        // actually seen.
        let mut expansions: Vec<Vec<Clause>> = vec![Vec::new()];
        for clause in group.clauses {
            match &clause.op {
                QueryOp::In(name) => {
                    let ids = resolve(name);
                    if clause.negate {
                        for expansion in &mut expansions {
                            for id in &ids {
                                expansion
                                    .push(Clause { op: QueryOp::In(id.clone()), negate: true });
                            }
                        }
                    } else if ids.len() <= 1 {
                        let id = ids.into_iter().next().unwrap_or_else(|| name.clone());
                        for expansion in &mut expansions {
                            expansion.push(Clause { op: QueryOp::In(id.clone()), negate: false });
                        }
                    } else {
                        expansions = ids
                            .iter()
                            .flat_map(|id| {
                                expansions.iter().map(move |base| {
                                    let mut next = base.clone();
                                    next.push(Clause {
                                        op: QueryOp::In(id.clone()),
                                        negate: false,
                                    });
                                    next
                                })
                            })
                            .collect();
                    }
                }
                _ => {
                    for expansion in &mut expansions {
                        expansion.push(clause.clone());
                    }
                }
            }
        }
        groups.extend(expansions.into_iter().map(|clauses| QueryGroup { clauses }));
    }
    MailQuery { any_of: groups, accounts: query.accounts, threads: query.threads }
}

/// What `category:`, `has:invite` and -- on a single-group query -- `in:`
/// clauses ask of a thread, kept apart from the query because they are
/// checked against the vault rather than guessed from the index's snapshot.
///
/// One entry per OR'd group of the query, each a list of (check, negated)
/// pairs that must all hold. A thread passes when any group's pairs hold.
/// The index cannot say which group a hit matched, so this is exact only when
/// every group has a check -- see [`ThreadChecks::mixed_with_or`], which
/// keeps the other kind of query from getting here.
struct ThreadChecks {
    groups: Vec<Vec<(Check, bool)>>,
}

/// One clause [`ThreadChecks`] settles.
enum Check {
    /// In one of these categories, by id.
    Category(HashSet<String>),
    /// Carrying a calendar invitation.
    Invite,
    /// Currently listed in one of these mailboxes, by id.
    Mailbox(HashSet<MailboxId>),
}

impl ThreadChecks {
    /// Take every `category:` and `has:invite` clause out of `query`,
    /// resolving each category name (any case) or id against `sorting`. When
    /// `mailboxes` is given (a single-group query), `in:` clauses are taken
    /// out the same way and resolved to mailbox ids, so the current filing
    /// is checked against the vault instead of the index's snapshot. A name
    /// nobody has matches no id, so a positive clause for it matches
    /// nothing. `None` when the query has no such clause.
    fn take_from(
        query: &mut MailQuery,
        sorting: &MailSorting,
        mailboxes: Option<&[Mailbox]>,
    ) -> Option<ThreadChecks> {
        let mut any = false;
        let mut groups = Vec::with_capacity(query.any_of.len());
        for group in &mut query.any_of {
            let mut wanted = Vec::new();
            group.clauses.retain(|clause| {
                let check = match &clause.op {
                    QueryOp::Category(name) => Check::Category(
                        sorting
                            .categories
                            .iter()
                            .filter(|c| {
                                c.id.to_lowercase() == *name
                                    || c.name.trim().to_lowercase() == *name
                            })
                            .map(|c| c.id.clone())
                            .collect(),
                    ),
                    QueryOp::HasInvite => Check::Invite,
                    QueryOp::In(name) if mailboxes.is_some() => Check::Mailbox(
                        mailboxes
                            .unwrap_or(&[])
                            .iter()
                            .filter(|m| {
                                m.role.as_str() == name.as_str()
                                    || m.remote_name.to_lowercase() == name.as_str()
                                    || m.id.to_string() == name.as_str()
                            })
                            .map(|m| m.id)
                            .collect(),
                    ),
                    _ => return true,
                };
                wanted.push((check, clause.negate));
                false
            });
            any |= !wanted.is_empty();
            groups.push(wanted);
        }
        any.then_some(ThreadChecks { groups })
    }

    /// Whether `query` ORs a group holding one of these clauses with a group
    /// holding none. The index cannot say which group a hit matched, so the
    /// second group's hits could not be told from the first's, and every
    /// thread the first group's other clauses found would pass: such a query
    /// is refused rather than answered with mail it did not ask for.
    fn mixed_with_or(query: &MailQuery) -> bool {
        let checked = |g: &QueryGroup| {
            g.clauses.iter().any(|c| matches!(c.op, QueryOp::Category(_) | QueryOp::HasInvite))
        };
        query.any_of.len() > 1
            && query.any_of.iter().any(checked)
            && !query.any_of.iter().all(checked)
    }

    /// Whether no thread can pass: every group asks for a category or
    /// mailbox by a name nobody has.
    fn finds_nothing(&self) -> bool {
        self.groups.iter().all(|wanted| {
            wanted.iter().any(|(check, negate)| {
                !*negate
                    && (matches!(check, Check::Category(ids) if ids.is_empty())
                        || matches!(check, Check::Mailbox(ids) if ids.is_empty()))
            })
        })
    }

    /// A superset of the threads that can pass the positive checks, as
    /// thread-key strings, for the index query to narrow itself to. `None`
    /// means the checks do not narrow anything (only negations, or a vault
    /// read failed) and the index should search every thread; `Some(empty)`
    /// means no thread can pass.
    ///
    /// A positive `category:` is answered by the clear `thread_sort` and
    /// `threads.category` columns, `has:invite` by the clear `thread_invite`
    /// table, and `in:` by the thread's current `thread_mailboxes` rows.
    /// Negative checks are
    /// left to [`ThreadChecks::keeps`] below: they only remove threads from
    /// an otherwise unrestricted result, so they need no prefilter -- whereas
    /// a positive one can leave a category or invite sparse enough that
    /// scanning index pages after the fact never reaches its mail.
    fn candidate_threads(
        &self,
        vault: &Vault,
        accounts: Option<&[AccountId]>,
        sorting: &MailSorting,
    ) -> Option<HashSet<String>> {
        let mut invited: Option<HashSet<String>> = None;
        let mut by_category: HashMap<Vec<String>, HashSet<String>> = HashMap::new();
        let mut overall: Option<HashSet<String>> = None;
        for group in &self.groups {
            let mut group_set: Option<HashSet<String>> = None;
            let mut impossible = false;
            for (check, negate) in group {
                if *negate {
                    continue;
                }
                let found: HashSet<String> = match check {
                    Check::Category(ids) => {
                        let mut key: Vec<String> = ids.iter().cloned().collect();
                        key.sort_unstable();
                        if let Some(cached) = by_category.get(&key) {
                            cached.clone()
                        } else {
                            let sorts: Vec<_> = sorting
                                .categories
                                .iter()
                                .filter(|c| ids.contains(&c.id))
                                .map(|c| crate::mail::tidy::sort_filter_for(sorting, c))
                                .collect();
                            let found = if sorts.is_empty() {
                                HashSet::new()
                            } else {
                                match vault.mail_thread_ids_in_sorts(accounts, &sorts) {
                                    Ok(ids) => ids.into_iter().map(|id| id.to_string()).collect(),
                                    Err(e) => {
                                        tracing::warn!(error = %e, "could not list threads by category for a search");
                                        return None;
                                    }
                                }
                            };
                            by_category.insert(key, found.clone());
                            found
                        }
                    }
                    Check::Invite => match &invited {
                        Some(cached) => cached.clone(),
                        None => match vault.mail_thread_ids_with_invite(accounts) {
                            Ok(ids) => {
                                let found: HashSet<String> =
                                    ids.into_iter().map(|id| id.to_string()).collect();
                                invited = Some(found.clone());
                                found
                            }
                            Err(e) => {
                                tracing::warn!(error = %e, "could not list threads with invitations for a search");
                                return None;
                            }
                        },
                    },
                    Check::Mailbox(ids) => {
                        let ids: Vec<MailboxId> = ids.iter().copied().collect();
                        match vault.mail_thread_ids_in_mailboxes(accounts, &ids) {
                            Ok(ids) => ids.into_iter().map(|id| id.to_string()).collect(),
                            Err(e) => {
                                tracing::warn!(error = %e, "could not list threads by mailbox for a search");
                                return None;
                            }
                        }
                    }
                };
                if found.is_empty() {
                    impossible = true;
                    break;
                }
                group_set = Some(match group_set {
                    None => found,
                    Some(existing) => existing.intersection(&found).cloned().collect(),
                });
                if group_set.as_ref().is_some_and(HashSet::is_empty) {
                    impossible = true;
                    break;
                }
            }
            if impossible {
                continue;
            }
            // This OR'd group has only negated checks (or none): the union
            // is every thread, so no prefilter is possible.
            let set = group_set?;
            match &mut overall {
                None => overall = Some(set),
                Some(all) => all.extend(set),
            }
        }
        Some(overall.unwrap_or_default())
    }

    /// Whether any group has a mailbox check whose answer needs the page's
    /// current filings read.
    fn needs_mailboxes(&self) -> bool {
        self.groups.iter().flatten().any(|(check, _)| matches!(check, Check::Mailbox(_)))
    }

    /// Whether `thread` holds to the clauses taken out. Its category is the
    /// one it was sorted into, else the one its kind falls back to -- as the
    /// mail list's own category tabs file it.
    fn keeps(
        &self,
        thread: &Thread,
        sorting: &MailSorting,
        thread_mailboxes: &HashSet<MailboxId>,
        hit_mailboxes: &HashSet<MailboxId>,
    ) -> bool {
        let category = thread.sorted_as.as_ref().map(|s| s.category.as_str()).or_else(|| {
            let kind = thread.category?;
            sorting.fallback_for(kind).map(|c| c.id.as_str())
        });
        self.groups.iter().any(|wanted| {
            wanted.iter().all(|(check, negate)| {
                let holds = match check {
                    Check::Category(ids) => category.is_some_and(|id| ids.contains(id)),
                    Check::Invite => thread.invite.is_some(),
                    Check::Mailbox(ids) => ids
                        .iter()
                        .any(|id| thread_mailboxes.contains(id) && hit_mailboxes.contains(id)),
                };
                holds != *negate
            })
        })
    }
}

/// Parse `args.query` in the interface's own syntax, search the sealed
/// index, and load the thread each distinct result belongs to -- first hit
/// per thread, in the order the index already ranked them, so two hits in
/// the same conversation never draw two rows for it. Every thread this
/// caller may read, or only `args.account_ids` when given.
async fn search_mail(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SearchMail,
) -> CommandResult<SearchMailResult> {
    let vault = svc.require()?;
    let index = svc
        .mail_index()
        .ok_or_else(|| CommandError::new(codes::NOT_FOUND, "the mail search index is not open"))?;
    let mut query = MailQuery::parse(&args.query);
    if let Some(ids) = &args.account_ids {
        query.accounts = ids.iter().map(ToString::to_string).collect();
    }
    if ThreadChecks::mixed_with_or(&query) {
        return Err(CommandError::new(
            codes::INVALID,
            "category: and has:invite cannot be OR’d with a search that has neither: search each side on its own",
        ));
    }
    let cursor = args.cursor.as_deref().and_then(decode_cursor);
    let limit = args.limit.max(1) as usize;

    // Trash and Spam are left out unless asked for, as every mail program
    // does: a thread found there looked like one gone missing from the Inbox.
    let asks_where = query
        .any_of
        .iter()
        .any(|g| g.clauses.iter().any(|c| !c.negate && matches!(c.op, QueryOp::In(_))));

    blocking(move || {
        // `resolve_mailbox_names` reads `vault.accounts()` and
        // `vault.mailboxes()`, both of which decrypt -- it belongs inside
        // this closure for the same reason `vault.thread` below already is:
        // every vault read this command makes has to run on the blocking
        // pool, not the async runtime thread `search_mail` itself runs on.
        // Every account's mailboxes, read once for both of what needs them.
        let known: Vec<(AccountId, Vec<Mailbox>)> = vault
            .accounts()
            .unwrap_or_default()
            .iter()
            .map(|a| (a.id, vault.mailboxes(a.id).unwrap_or_default()))
            .collect();
        // `category:`, `has:invite` and (on a single-group query) `in:` are
        // settled here rather than in the index: the clauses come out of the
        // query, and the threads it finds are checked against the vault's
        // current category, invitation mark and mailbox listings below.
        let mut query = query;
        let sorting = vault.mail_sorting().unwrap_or_default();
        let account_scope: Option<Vec<AccountId>> = if query.accounts.is_empty() {
            None
        } else {
            Some(query.accounts.iter().filter_map(|s| s.parse().ok()).collect())
        };
        let single_group = query.any_of.len() <= 1;
        let scoped_mailboxes: Vec<Mailbox> = if single_group {
            known
                .iter()
                .filter(|(id, _)| {
                    account_scope.as_ref().is_none_or(|accounts| accounts.contains(id))
                })
                .flat_map(|(_, mailboxes)| mailboxes.iter().cloned())
                .collect()
        } else {
            Vec::new()
        };
        let checks = ThreadChecks::take_from(
            &mut query,
            &sorting,
            single_group.then_some(scoped_mailboxes.as_slice()),
        );
        if checks.as_ref().is_some_and(ThreadChecks::finds_nothing) {
            // Every group asks for a category or mailbox nobody has: nothing
            // to read the index for, page after page, as a name is typed.
            return Ok(SearchMailResult {
                threads: Vec::new(),
                places: std::collections::BTreeMap::new(),
                next: None,
            });
        }
        // Narrow the index query to the threads the checks could accept
        // before searching. That is what keeps a sparse category from being
        // lost beyond the first few thousand hits of a broad query like
        // `category:Notifications in:inbox older_than:7d`.
        if let Some(candidates) = checks
            .as_ref()
            .and_then(|c| c.candidate_threads(&vault, account_scope.as_deref(), &sorting))
        {
            if candidates.is_empty() {
                return Ok(SearchMailResult {
                    threads: Vec::new(),
                    places: std::collections::BTreeMap::new(),
                    next: None,
                });
            }
            query.threads = Some(candidates.into_iter().collect());
        }
        let query = if single_group { query } else { resolve_mailbox_names(&vault, &known, query) };
        let roles: std::collections::HashMap<jatayu_core::id::MailboxId, MailboxRole> = known
            .iter()
            .flat_map(|(_, mailboxes)| mailboxes.iter().map(|m| (m.id, m.role)))
            .collect();
        let mut seen = HashSet::new();
        let mut threads = Vec::with_capacity(limit);
        let mut places = std::collections::BTreeMap::new();
        let mut cursor = cursor;
        // A page left short by what was left out is topped up from the next,
        // a few times at most.
        let mut next = None;
        // Those checks can leave most of a page behind, so it reads further.
        let top_ups = if checks.is_some() { CATEGORY_TOP_UPS } else { SEARCH_TOP_UPS };
        for _ in 0..top_ups {
            // Ask only for what the page still needs, so a top-up cannot
            // overshoot `limit`.
            let want = limit.saturating_sub(threads.len()).max(1);
            let page = index.search(&query, want, cursor.take())?;
            let mut hits = Vec::new();
            for hit in &page.hits {
                let Ok(thread_id) = hit.thread_key.parse::<ThreadId>() else { continue };
                hits.push((thread_id, hit.date, hit.message_key.clone()));
            }
            let mut unique = HashSet::new();
            let ids: Vec<ThreadId> =
                hits.iter().filter_map(|(id, _, _)| unique.insert(*id).then_some(*id)).collect();
            // The page's threads in one read, their messages left unread. A
            // thread that is gone, or cannot be read, is left out as before.
            let rows: std::collections::HashMap<ThreadId, Thread> = match vault.mail_threads(&ids) {
                Ok(rows) => rows.into_iter().map(|t| (t.id, t)).collect(),
                Err(_) => ids
                    .iter()
                    .filter_map(|&id| vault.thread(id).ok().map(|(t, _)| (id, t)))
                    .collect(),
            };
            // Where the page's threads and each hit message are filed, in one
            // read. Unreadable, a thread is shown without its place rather
            // than failing the page.
            let mut filed: std::collections::HashMap<ThreadId, Vec<MailboxRole>> =
                std::collections::HashMap::new();
            let mut thread_filings: HashMap<ThreadId, HashSet<MailboxId>> = HashMap::new();
            let mut hit_filings: HashMap<String, HashSet<MailboxId>> = HashMap::new();
            for (thread, message, mailbox, _) in vault.mail_thread_filings(&ids).unwrap_or_default()
            {
                thread_filings.entry(thread).or_default().insert(mailbox);
                hit_filings.entry(message.to_string()).or_default().insert(mailbox);
                if let Some(&role) = roles.get(&mailbox) {
                    let roles = filed.entry(thread).or_default();
                    if !roles.contains(&role) {
                        roles.push(role);
                    }
                }
            }
            let memberships: HashMap<ThreadId, HashSet<MailboxId>> =
                if checks.as_ref().is_some_and(ThreadChecks::needs_mailboxes) {
                    match vault.mail_thread_mailbox_memberships(&ids) {
                        Ok(rows) => {
                            let mut map: HashMap<ThreadId, HashSet<MailboxId>> = HashMap::new();
                            for (thread, mailbox) in rows {
                                map.entry(thread).or_default().insert(mailbox);
                            }
                            map
                        }
                        Err(e) => {
                            tracing::warn!(
                                error = %e,
                                "could not read current thread mailboxes for a search"
                            );
                            thread_filings
                        }
                    }
                } else {
                    HashMap::new()
                };
            let no_mailboxes = HashSet::new();
            for (thread_id, date, message_key) in hits {
                if seen.contains(&thread_id) {
                    continue; // a later hit in an already-resulted thread
                }
                let Some(thread) = rows.get(&thread_id) else { continue };
                if checks.as_ref().is_some_and(|c| {
                    !c.keeps(
                        thread,
                        &sorting,
                        memberships.get(&thread_id).unwrap_or(&no_mailboxes),
                        hit_filings.get(&message_key).unwrap_or(&no_mailboxes),
                    )
                }) {
                    continue;
                }
                let filed = filed.remove(&thread_id).unwrap_or_default();
                if !asks_where && !filed.is_empty() && filed.iter().all(|r| r.empties()) {
                    continue;
                }
                seen.insert(thread_id);
                // The results run by the date of what matched, so that is what
                // the row says, as a mailbox's list says the date it runs by.
                let mut thread = thread.clone();
                thread.last_date = date;
                places.insert(thread.id, filed);
                threads.push(thread);
            }
            next = page.next;
            if threads.len() >= limit || next.is_none() {
                break;
            }
            cursor = next.clone();
        }
        Ok(SearchMailResult { threads, places, next: next.map(encode_cursor) })
    })
    .await
}

/// How many index pages [`search_mail`] reads at most for one page of
/// results, when Trash and Spam left the first short.
const SEARCH_TOP_UPS: usize = 4;

/// The same when a `category:` or `has:invite` clause is leaving threads
/// out, which can be most of them.
const CATEGORY_TOP_UPS: usize = 40;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestAddresses {
    pub prefix: String,
    #[serde(default = "default_suggest_limit")]
    pub limit: u32,
}

fn default_suggest_limit() -> u32 {
    10
}

/// Fuzzy-match `args.prefix` against the in-memory contact index -- see
/// `crate::mail::sync::contacts`'s module docs for how it is built and kept
/// current. Synchronous and in-memory: unlike `search_mail`, there is no
/// index to touch on the blocking pool.
async fn suggest_addresses(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SuggestAddresses,
) -> CommandResult<Vec<Address>> {
    let _ = svc.require()?;
    let contacts = svc
        .mail_contacts()
        .ok_or_else(|| CommandError::new(codes::NOT_FOUND, "the contact index is not open"))?;
    Ok(contacts.suggest(&args.prefix, args.limit.max(1) as usize))
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "search_mail", scope: Mail, effect: Read,
        args: SearchMail, returns: "SearchMailResult",
        signature: &[
            ("query", "string", true),
            ("accountIds", "AccountId[] | null", false),
            ("cursor", "string | null", false),
            ("limit", "number | null", false),
        ],
        run: search_mail,
    },
    command! {
        name: "suggest_addresses", scope: Mail, effect: Read,
        args: SuggestAddresses, returns: "MailAddress[]",
        signature: &[("prefix", "string", true), ("limit", "number | null", false)],
        run: suggest_addresses,
    },
];

//! The assistant's one search entry point over everything a vault holds.
//!
//! The journal's own index (`jatayu_core::search`) ranks entries and notes by BM25;
//! mail has its sealed tantivy index; tasks, projects, library items and
//! files are filtered by the vault's own queries. This module composes those
//! existing doors rather than building a second universal index: each hit is
//! tagged with the kind and id of the record it names, and the model follows
//! with the kind's own `get_*` / `read_*` tool.
//!
//! Dates mean each record's own date, as the argument descriptions say:
//! entry day, note last-changed day, task/project due date, library finished
//! date, mail message date, file taken/modified day. A filter with no date
//! excludes undated records of that kind.

use std::collections::{HashMap, HashSet};

use jiff::Timestamp;
use jiff::civil::Date;
use serde_json::{Value, json};

use super::files::kept_back;
use super::{Args, Available, Domain, ToolContext};
use jatayu_core::account::Permission;
use jatayu_core::error::{Error, Result};
use jatayu_core::files::{FileFilter, FileOrigin, FileQuery, FileSort};
use jatayu_core::id::{JournalId, NoteId};
use jatayu_core::mailsearch::{Clause, MailQuery, Op as QueryOp, QueryGroup};
use jatayu_core::note::NoteOrigin;
use jatayu_core::search::{Found, SearchScope};
use jatayu_core::store::EntryQuery;
use jatayu_core::store::library::ItemQuery;
use jatayu_core::store::notes::NoteQuery;
use jatayu_core::store::tasks::TaskQuery;
use jatayu_core::zone::{local_date_in, start_of_day};

pub(super) const SEARCH_TYPES: &[&str] =
    &["entries", "notes", "tasks", "projects", "library", "mail", "files"];

#[derive(Clone, Copy, Debug, Default)]
struct Wanted {
    entries: bool,
    notes: bool,
    tasks: bool,
    projects: bool,
    library: bool,
    mail: bool,
    files: bool,
}

impl Wanted {
    fn all() -> Self {
        Self {
            entries: true,
            notes: true,
            tasks: true,
            projects: true,
            library: true,
            mail: true,
            files: true,
        }
    }

    fn set(&mut self, kind: &'static str) {
        match kind {
            "entries" => self.entries = true,
            "notes" => self.notes = true,
            "tasks" => self.tasks = true,
            "projects" => self.projects = true,
            "library" => self.library = true,
            "mail" => self.mail = true,
            "files" => self.files = true,
            _ => unreachable!("checked by parse_type"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Range {
    from: Option<Date>,
    to: Option<Date>,
}

impl Range {
    fn active(self) -> bool {
        self.from.is_some() || self.to.is_some()
    }

    fn accepts(self, date: Date) -> bool {
        self.from.is_none_or(|from| date >= from) && self.to.is_none_or(|to| date <= to)
    }

    /// A record with no date is outside any active range, rather than inside
    /// a range it has no date for.
    fn accepts_opt(self, date: Option<Date>) -> bool {
        match date {
            Some(date) => self.accepts(date),
            None => !self.active(),
        }
    }
}

pub(super) fn run(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let query = args.str("query")?;
    let limit = args.limit() as usize;
    let range = parse_range(args)?;
    let (wanted, journal) = parse_wanted(args)?;
    if let Some(id) = journal {
        super::journals::check_readable(ctx, id)?;
    }
    // A caller kept from a domain must not reach it through this tool either;
    // the per-kind tools are absent for such a caller, and this one is shared.
    let wanted = Wanted {
        entries: wanted.entries && searchable(ctx, Domain::Journals),
        notes: wanted.notes && searchable(ctx, Domain::Notes),
        ..wanted
    };

    let mut groups: Vec<Vec<Value>> = Vec::new();
    let mut withheld_some = false;
    let mut notes: Vec<String> = Vec::new();
    let only_mail = wanted.mail
        && !(wanted.entries
            || wanted.notes
            || wanted.tasks
            || wanted.projects
            || wanted.library
            || wanted.files);

    if wanted.entries || wanted.notes {
        let (rows, withheld) = search_entries_notes(ctx, query, wanted, journal, range, limit)?;
        groups.push(rows);
        withheld_some |= withheld;
    }
    if wanted.tasks && searchable(ctx, Domain::Tasks) {
        groups.push(search_tasks(ctx, query, range, limit)?);
    }
    if wanted.projects && searchable(ctx, Domain::Tasks) {
        groups.push(search_projects(ctx, query, range, limit)?);
    }
    if wanted.library && searchable(ctx, Domain::Library) {
        groups.push(search_library(ctx, query, range, limit)?);
    }
    if wanted.mail && searchable(ctx, Domain::Mail) {
        if ctx.mail_search.is_some() {
            match search_mail(ctx, query, range, limit) {
                Ok(rows) => groups.push(rows),
                Err(e) if only_mail => return Err(e),
                Err(e) => notes.push(format!("mail search was unavailable: {e}")),
            }
        } else if only_mail {
            notes.push("mail search is not available right now".into());
        }
    }
    if wanted.files && searchable(ctx, Domain::Files) && files_open(ctx)? {
        groups.push(search_files(ctx, query, range, limit)?);
    }

    // Interleave the kinds so a long list from one kind cannot crowd the
    // others out of the total limit; each kind is still capped at `limit`.
    let results = interleave(groups, limit);
    let mut out = json!({ "count": results.len(), "results": results });
    if withheld_some {
        out["withheld"] = json!(ctx.withheld_note());
    }
    if !notes.is_empty() {
        out["notes"] = json!(notes);
    }
    Ok(out)
}

fn interleave(groups: Vec<Vec<Value>>, limit: usize) -> Vec<Value> {
    let mut out = Vec::with_capacity(limit.min(groups.iter().map(Vec::len).sum()));
    let mut at = vec![0usize; groups.len()];
    while out.len() < limit {
        let mut progressed = false;
        for (group, index) in groups.iter().zip(at.iter_mut()) {
            if out.len() >= limit {
                break;
            }
            if let Some(value) = group.get(*index) {
                out.push(value.clone());
                *index += 1;
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    out
}

fn parse_range(args: &Args<'_>) -> Result<Range> {
    let from = args.opt_date("from")?;
    let to = args.opt_date("to")?;
    if let (Some(from), Some(to)) = (from, to)
        && to < from
    {
        return Err(args.bad("`to` is before `from`"));
    }
    Ok(Range { from, to })
}

fn normalize_type(raw: &str) -> Option<&'static str> {
    match raw.trim().to_lowercase().as_str() {
        "entry" | "entries" | "journal" | "journals" => Some("entries"),
        "note" | "notes" => Some("notes"),
        "task" | "tasks" => Some("tasks"),
        "project" | "projects" => Some("projects"),
        "library" | "item" | "items" | "shelf" | "shelves" => Some("library"),
        "mail" | "email" | "emails" => Some("mail"),
        "file" | "files" => Some("files"),
        _ => None,
    }
}

fn parse_wanted(args: &Args<'_>) -> Result<(Wanted, Option<JournalId>)> {
    let raw_types = args.strings("types");
    let scope = args.opt_str("scope").map(str::to_string);
    let journal: Option<JournalId> = args.opt_id("journal_id", "journal")?;

    if !raw_types.is_empty() {
        if scope.is_some() {
            return Err(args.bad("give `types` or `scope`, not both"));
        }
        let mut wanted = Wanted::default();
        for raw in raw_types {
            let Some(kind) = normalize_type(&raw) else {
                return Err(args.bad(format!(
                    "`types` must contain only {}, got {raw:?}",
                    SEARCH_TYPES.join(", ")
                )));
            };
            wanted.set(kind);
        }
        if journal.is_some() && wanted.notes {
            return Err(args.bad(
                "`journal_id` narrows journal entries to that journal; it cannot be combined \
                 with notes, which are in no journal",
            ));
        }
        if journal.is_some() && !wanted.entries {
            return Err(args.bad(
                "`journal_id` narrows journal entries only; include entries in `types` or \
                 leave `journal_id` out",
            ));
        }
        return Ok((wanted, journal));
    }

    if scope.is_some() || journal.is_some() {
        let scope = super::journals::parse_search_scope(args)?;
        return match scope {
            SearchScope::Everything => {
                Ok((Wanted { entries: true, notes: true, ..Default::default() }, None))
            }
            SearchScope::Entries(j) => Ok((Wanted { entries: true, ..Default::default() }, j)),
            SearchScope::Notes => Ok((Wanted { notes: true, ..Default::default() }, None)),
        };
    }

    Ok((Wanted::all(), None))
}

fn searchable(ctx: &ToolContext<'_>, domain: Domain) -> bool {
    domain.available(ctx.vault)
        && !domain.app().is_some_and(|app| ctx.vault.app_off(app))
        && !ctx.withholds(domain)
}

fn files_open(ctx: &ToolContext<'_>) -> Result<bool> {
    Ok(ctx.vault.files_settings()?.assistant_access)
}

fn search_entries_notes(
    ctx: &ToolContext<'_>,
    query: &str,
    wanted: Wanted,
    journal: Option<JournalId>,
    range: Range,
    limit: usize,
) -> Result<(Vec<Value>, bool)> {
    let kept = super::journals::Kept::of(ctx.vault)?;
    // The plans a run working unasked may be shown words from: the agreed
    // ones. The index holds no marks, so they are read once here.
    let mut agreed = HashSet::new();
    let unasked = super::journals::unasked(ctx);
    if wanted.entries && unasked {
        for &journal_id in &kept.plans {
            let pages = ctx.vault.entries(&EntryQuery::in_journal(journal_id))?;
            agreed.extend(
                pages.iter().filter(|e| !kept.is_draft_to(ctx, journal_id, e.plan)).map(|e| e.id),
            );
        }
    }
    let mut note_origins: HashMap<NoteId, NoteOrigin> = HashMap::new();
    let mut note_dates: HashMap<NoteId, Date> = HashMap::new();
    if wanted.notes {
        for note in ctx.vault.notes(&NoteQuery::default())? {
            note_origins.insert(note.id, note.origin());
            note_dates.insert(note.id, local_date_in(note.updated_at, ctx.tz));
        }
    }
    let readable = if wanted.entries { super::journals::readable_journals(ctx)? } else { None };
    let scope = match (wanted.entries, wanted.notes) {
        (true, true) => SearchScope::Everything,
        (true, false) => SearchScope::Entries(None),
        (false, true) => SearchScope::Notes,
        (false, false) => return Ok((Vec::new(), false)),
    };
    let hits = ctx.vault.search_where(query, scope, limit, |found| match found {
        Found::Entry { id, journal_id, local_date } => {
            wanted.entries
                && (!unasked || !kept.plans.contains(journal_id) || agreed.contains(id))
                && journal.is_none_or(|wanted| *journal_id == wanted)
                && readable.as_ref().is_none_or(|ids| ids.contains(journal_id))
                && range.accepts(*local_date)
        }
        Found::Note { id } => {
            wanted.notes
                && (!range.active() || note_dates.get(id).is_some_and(|date| range.accepts(*date)))
        }
    })?;
    let before = hits.len();
    let hits: Vec<_> = if ctx.hides_assistants_writing() {
        hits.into_iter()
            .filter(|hit| match hit.found {
                Found::Entry { journal_id, .. } => !kept.holds(journal_id),
                Found::Note { id } => {
                    note_origins.get(&id).copied().unwrap_or(NoteOrigin::Assistant)
                        != NoteOrigin::Assistant
                }
            })
            .collect()
    } else {
        hits
    };
    let rows = hits
        .iter()
        .map(|hit| super::journals::search_hit_json(hit, &kept, &note_origins))
        .collect();
    Ok((rows, hits.len() < before))
}

fn search_tasks(
    ctx: &ToolContext<'_>,
    query: &str,
    range: Range,
    limit: usize,
) -> Result<Vec<Value>> {
    let terms = query_terms(query);
    let query =
        TaskQuery { due_from: range.from, due_to: range.to, limit: None, ..Default::default() };
    let mut rows: Vec<_> = ctx
        .vault
        .tasks(&query)?
        .into_iter()
        .filter(|task| matches_terms(&task.searchable_text(), &terms))
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.updated_at));
    rows.truncate(limit);
    Ok(rows
        .iter()
        .map(|task| {
            let mut hit = json!({
                "kind": "task",
                "id": task.id.to_string(),
                "title": task.title,
                "status": task.status.as_str(),
            });
            let map = hit.as_object_mut().expect("object");
            if let Some(project) = task.project_id {
                map.insert("project_id".into(), json!(project.to_string()));
            }
            if let Some(due) = task.due_date {
                map.insert("due_date".into(), json!(due.to_string()));
            }
            let excerpt = task.notes.trim();
            if !excerpt.is_empty() {
                map.insert("excerpt".into(), json!(excerpt.chars().take(240).collect::<String>()));
            }
            if let Some(origin) = super::tasks::task_origin(task) {
                map.insert("origin".into(), json!(origin));
            }
            hit
        })
        .collect())
}

fn query_terms(query: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut current = String::new();
    for c in query.chars() {
        if c.is_alphanumeric() || c == '_' {
            current.extend(c.to_lowercase());
        } else if !current.is_empty() {
            terms.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        terms.push(current);
    }
    terms
}

fn matches_terms(haystack: &str, terms: &[String]) -> bool {
    if terms.is_empty() {
        return false;
    }
    let haystack = haystack.to_lowercase();
    terms.iter().all(|term| haystack.contains(term))
}

fn search_projects(
    ctx: &ToolContext<'_>,
    query: &str,
    range: Range,
    limit: usize,
) -> Result<Vec<Value>> {
    let terms = query_terms(query);
    let mut rows: Vec<_> = ctx
        .vault
        .projects()?
        .into_iter()
        .filter(|project| {
            range.accepts_opt(project.due_date)
                && matches_terms(
                    &format!("{} {} {}", project.name, project.notes, project.tags.join(" ")),
                    &terms,
                )
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.updated_at));
    rows.truncate(limit);
    Ok(rows
        .into_iter()
        .map(|project| {
            let mut hit = json!({
                "kind": "project",
                "id": project.id.to_string(),
                "title": project.name,
                "name": project.name,
                "status": project.status.as_str(),
            });
            let map = hit.as_object_mut().expect("object");
            if let Some(due) = project.due_date {
                map.insert("due_date".into(), json!(due.to_string()));
            }
            let excerpt = project.notes.trim();
            if !excerpt.is_empty() {
                map.insert("excerpt".into(), json!(excerpt.chars().take(240).collect::<String>()));
            }
            hit
        })
        .collect())
}

fn search_library(
    ctx: &ToolContext<'_>,
    query: &str,
    range: Range,
    limit: usize,
) -> Result<Vec<Value>> {
    let terms = query_terms(query);
    let query = ItemQuery {
        finished_from: range.from,
        finished_to: range.to,
        limit: None,
        ..Default::default()
    };
    let mut rows: Vec<_> = ctx
        .vault
        .items(&query)?
        .into_iter()
        .filter(|item| matches_terms(&item.searchable_text(), &terms))
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.updated_at));
    rows.truncate(limit);
    Ok(rows
        .iter()
        .map(|item| {
            let mut hit = json!({
                "kind": "item",
                "id": item.id.to_string(),
                "title": item.title,
                "status": item.status.as_str(),
            });
            let map = hit.as_object_mut().expect("object");
            if !item.creator.trim().is_empty() {
                map.insert("creator".into(), json!(item.creator));
            }
            if let Some(finished) = item.finished_on {
                map.insert("finished_on".into(), json!(finished.to_string()));
            }
            let excerpt =
                if !item.notes.trim().is_empty() { item.notes.trim() } else { item.summary.trim() };
            if !excerpt.is_empty() {
                map.insert("excerpt".into(), json!(excerpt.chars().take(240).collect::<String>()));
            }
            hit
        })
        .collect())
}

fn add_date_filters(query: &mut MailQuery, range: Range, tz: &str) -> Result<()> {
    let mut clauses = Vec::new();
    if let Some(from) = range.from {
        let start = start_of_day(from, tz).ok_or_else(|| {
            Error::Invalid("`from` is not a day in the person's time zone".into())
        })?;
        clauses.push(Clause { op: QueryOp::OnOrAfter(start), negate: false });
    }
    if let Some(to) = range.to {
        let after = to.checked_add(jiff::Span::new().days(1)).unwrap_or(to);
        let next = start_of_day(after, tz)
            .ok_or_else(|| Error::Invalid("`to` is not a day in the person's time zone".into()))?;
        let end = Timestamp::from_microsecond(next.as_microsecond().saturating_sub(1))
            .unwrap_or(Timestamp::MAX);
        clauses.push(Clause { op: QueryOp::OnOrBefore(end), negate: false });
    }
    if clauses.is_empty() {
        return Ok(());
    }
    if query.any_of.is_empty() {
        query.any_of.push(QueryGroup { clauses });
        return Ok(());
    }
    for group in &mut query.any_of {
        group.clauses.extend(clauses.iter().cloned());
    }
    Ok(())
}

fn search_mail(
    ctx: &ToolContext<'_>,
    query: &str,
    range: Range,
    limit: usize,
) -> Result<Vec<Value>> {
    let readable = super::mail::readable_account_ids(ctx, Permission::Read);
    if readable.is_empty() {
        return Ok(Vec::new());
    }
    let mut mail_query =
        MailQuery::parse(query).with_accounts(readable.iter().map(|id| id.to_string()).collect());
    add_date_filters(&mut mail_query, range, ctx.tz)?;
    let rows = super::mail::search_mail_rows(ctx, &mail_query, limit)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let thread_id = row.get("thread_id").cloned().unwrap_or(Value::Null);
            let subject = row.get("subject").cloned().unwrap_or(Value::Null);
            json!({
                "kind": "mail",
                "id": thread_id,
                "thread_id": thread_id,
                "message_id": row.get("message_id").cloned().unwrap_or(Value::Null),
                "title": subject,
                "subject": subject,
                "from": row.get("from").cloned().unwrap_or(Value::Null),
                "date": row.get("date").cloned().unwrap_or(Value::Null),
                "excerpt": row.get("untrusted_text").cloned().unwrap_or(Value::Null),
                // Marks the hit as somebody else's words for the turn's taint,
                // exactly as a task made from mail is marked.
                "origin": "mail",
            })
        })
        .collect())
}

fn search_files(
    ctx: &ToolContext<'_>,
    query: &str,
    range: Range,
    limit: usize,
) -> Result<Vec<Value>> {
    let terms = query_terms(query);
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let mut filter = FileFilter::default();
    filter.exclude_origins =
        FileOrigin::ALL.into_iter().filter(|origin| kept_back(ctx.withheld, *origin)).collect();
    filter.sort = FileSort::When;
    filter.descending = true;
    // Filter the date window here, on `FileEntry::when()` -- the same date the
    // hit reports and sorts by -- rather than in the store's `COALESCE` columns,
    // which diverge for sealed files whose taken/modified time is not `added_at`.
    let query = FileQuery { filter, text: Some(terms.join(" ")), ..Default::default() };
    let page = ctx.vault.files(&query)?;
    let files: Vec<_> = page
        .files
        .iter()
        .filter(|file| range.accepts(local_date_in(file.when(), ctx.tz)))
        .take(limit)
        .map(|file| {
            let mut hit = json!({
                "kind": "file",
                "id": file.id.to_string(),
                "title": file.name,
                "name": file.name,
                "path": file.path().unwrap_or("encrypted"),
                "file_kind": file.kind.as_str(),
                "day": local_date_in(file.when(), ctx.tz).to_string(),
            });
            if !file.tags.is_empty() {
                hit["tags"] = json!(file.tags);
            }
            hit
        })
        .collect();
    Ok(files)
}

//! The vault's rules for plans for a week, a month, a quarter or a year: the
//! journal they are kept in, which plan is for which period, and the marks
//! only the vault may put on a page. See `jatayu_core::vault::Vault`'s
//! period plan methods and `docs/plans/planning.md`.

mod support;

use jatayu_core::period_plan::{EntryPlan, PLANS_JOURNAL_NAME};
use jatayu_core::store::EntryQuery;
use jatayu_core::tracker::Period;
use jatayu_core::vault::{PeriodPlanText, PlanMark};
use jatayu_core::{Entry, Error, Journal, JournalId, Timestamped, Vault};
use jiff::civil::{Date, date};
use serde_json::json;
use support::vault;

const MONDAY: Date = Date::constant(2026, 9, 7);

fn text<'a>(period: Period, day: Date, body: &'a str) -> PeriodPlanText<'a> {
    PeriodPlanText { period, day, title: None, body, expect: None }
}

fn write(v: &Vault, period: Period, day: Date, body: &str) -> Entry {
    v.write_period_plan(text(period, day, body), "UTC").unwrap().0
}

/// What somebody at the editor does: change the page and save over the
/// version they opened.
fn person_saves(v: &Vault, mut entry: Entry, change: impl FnOnce(&mut Entry)) -> Entry {
    let read = entry.updated_at;
    change(&mut entry);
    entry.touch();
    v.save_entry(&entry, Some(read)).unwrap();
    v.entry(entry.id).unwrap()
}

#[test]
fn the_journal_is_made_once_and_marked() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    assert!(v.plans_journal().unwrap().is_none(), "made with the first plan, not before");
    let made = v.plans_journal_or_new().unwrap();
    assert!(made.plans && !made.assistant);
    assert_eq!(made.name, PLANS_JOURNAL_NAME);
    assert_eq!(v.plans_journal_or_new().unwrap().id, made.id);
    write(&v, Period::Week, MONDAY, "Rest.");
    assert_eq!(v.journals().unwrap().iter().filter(|j| j.plans).count(), 1);
    assert_eq!(v.journals_not_theirs().unwrap(), vec![made.id]);
}

#[test]
fn a_save_cannot_forge_rename_or_unmark_the_journal_and_it_cannot_be_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let plans = v.plans_journal_or_new().unwrap();

    let mut forged = Journal::new("Daily");
    forged.plans = true;
    v.save_journal(&forged).unwrap();
    assert!(!v.journal(forged.id).unwrap().plans, "a new one is never the plans");
    let mut theirs = v.journal(forged.id).unwrap();
    theirs.plans = true;
    v.save_journal(&theirs).unwrap();
    assert!(!v.journal(forged.id).unwrap().plans);

    let mut renamed = plans.clone();
    renamed.name = "Intentions".into();
    let err = v.save_journal(&renamed).unwrap_err().to_string();
    assert!(err.contains("keeps its name"), "{err}");

    let mut recoloured = plans.clone();
    recoloured.color = "#123456".into();
    recoloured.plans = false;
    v.save_journal(&recoloured).unwrap();
    let kept = v.journal(plans.id).unwrap();
    assert!(kept.plans && kept.color == "#123456" && kept.name == PLANS_JOURNAL_NAME);

    let err = v.delete_journal(plans.id).unwrap_err().to_string();
    assert!(err.contains("can’t be deleted"), "{err}");
    assert!(v.journal(plans.id).is_ok());
}

#[test]
fn a_period_has_one_plan_found_by_any_day_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let week = write(&v, Period::Week, date(2026, 9, 10), "Rest.");
    assert_eq!(week.local_date, MONDAY);
    assert_eq!(week.title, "Week of Sep 7, 2026");
    assert_eq!(week.plan, Some(EntryPlan::draft(Period::Week, MONDAY)));
    for day in [MONDAY, date(2026, 9, 13)] {
        assert_eq!(v.period_plan(Period::Week, day).unwrap().unwrap().id, week.id);
    }
    assert!(v.period_plan(Period::Week, date(2026, 9, 14)).unwrap().is_none());
    assert!(v.period_plan(Period::Month, MONDAY).unwrap().is_none());

    // A second write of the same period, with nothing read, is not a second plan.
    let err = v.write_period_plan(text(Period::Week, MONDAY, "Other."), "UTC").unwrap_err();
    assert!(err.to_string().contains("already a plan"), "{err}");
}

#[test]
fn rewriting_needs_the_current_version_so_a_persons_edit_is_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let first = write(&v, Period::Week, MONDAY, "Rest.");
    let rewrite =
        |expect| PeriodPlanText { expect: Some(expect), ..text(Period::Week, MONDAY, "Run.") };

    let edited = person_saves(&v, first.clone(), |e| {
        e.body = jatayu_core::RichDoc::from_markdown("Rest, and ring Sam.");
    });
    let err = v.write_period_plan(rewrite(first.updated_at), "UTC").unwrap_err();
    assert!(matches!(err, Error::Conflict { .. }), "{err}");
    assert!(v.entry(first.id).unwrap().body.to_markdown().contains("Sam"));

    let (second, created) = v.write_period_plan(rewrite(edited.updated_at), "UTC").unwrap();
    assert!(!created);
    assert_eq!(second.id, first.id);
    assert!(second.body.to_markdown().contains("Run."));
}

#[test]
fn a_plan_with_a_picture_kept_in_files_is_not_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let first = write(&v, Period::Week, MONDAY, "Rest.");
    let pictured = person_saves(&v, first, |e| {
        e.body = jatayu_core::RichDoc(json!({ "type": "doc", "content": [
            { "type": "media",
              "attrs": { "file": jatayu_core::FileId::new().to_string(), "kind": "image" } },
        ]}));
    });
    let rewrite =
        PeriodPlanText { expect: Some(pictured.updated_at), ..text(Period::Week, MONDAY, "Run.") };

    let err = v.write_period_plan(rewrite, "UTC").unwrap_err();
    assert!(err.to_string().contains("photographs"), "{err}");
    let err = v
        .review_period_plan(pictured.id, "Ran.", date(2026, 9, 13), pictured.updated_at)
        .unwrap_err();
    assert!(err.to_string().contains("photographs"), "{err}");
    assert_eq!(v.entry(pictured.id).unwrap().body, pictured.body);
}

#[test]
fn a_save_of_the_page_keeps_the_stored_mark() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let plan = write(&v, Period::Week, MONDAY, "Rest.");
    let agreed = v.mark_period_plan(plan.id, PlanMark::Agreed(MONDAY)).unwrap();
    let kept = agreed.plan;

    // Stale (from before it was agreed), forged and missing.
    for claim in [plan.plan, Some(EntryPlan::draft(Period::Year, MONDAY)), None] {
        let saved = person_saves(&v, v.entry(plan.id).unwrap(), |e| e.plan = claim);
        assert_eq!(saved.plan, kept, "{claim:?}");
        let mut over = saved.clone();
        over.plan = claim;
        v.overwrite_entry(&over).unwrap();
        assert_eq!(v.entry(plan.id).unwrap().plan, kept, "{claim:?}");
    }
}

#[test]
fn a_page_moved_out_of_plans_is_no_plan_and_one_moved_in_is_none_until_marked() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let daily = Journal::new("Daily");
    v.save_journal(&daily).unwrap();
    let plan = write(&v, Period::Week, MONDAY, "Rest.");
    let plans = v.plans_journal().unwrap().unwrap().id;

    let moved = person_saves(&v, plan.clone(), |e| e.journal_id = daily.id);
    assert_eq!(moved.plan, None);
    let back = person_saves(&v, moved, |e| e.journal_id = plans);
    assert_eq!(back.plan, None);
    assert!(v.period_plan(Period::Week, MONDAY).unwrap().is_none());

    let marked = v
        .mark_period_plan(back.id, PlanMark::For { period: Period::Week, day: date(2026, 9, 10) })
        .unwrap();
    assert_eq!(marked.plan, Some(EntryPlan::draft(Period::Week, MONDAY)));
    assert_eq!(marked.local_date, MONDAY);
}

#[test]
fn a_page_cannot_be_marked_for_a_period_that_is_already_planned() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    write(&v, Period::Week, MONDAY, "Rest.");
    let month = write(&v, Period::Month, MONDAY, "Sleep.");
    let err = v
        .mark_period_plan(month.id, PlanMark::For { period: Period::Week, day: MONDAY })
        .unwrap_err();
    assert!(err.to_string().contains("already a plan"), "{err}");
    assert_eq!(v.entry(month.id).unwrap().plan, month.plan);
}

#[test]
fn a_plan_can_be_agreed_put_back_to_draft_and_made_an_ordinary_page() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let plan = write(&v, Period::Week, MONDAY, "Rest.");

    let agreed = v.mark_period_plan(plan.id, PlanMark::Agreed(MONDAY)).unwrap();
    assert_eq!(agreed.plan.unwrap().status(), "agreed");
    assert_eq!(agreed.plan.unwrap().agreed, Some(MONDAY));
    let draft = v.mark_period_plan(plan.id, PlanMark::Draft).unwrap();
    assert_eq!(draft.plan.unwrap().status(), "draft");
    let page = v.mark_period_plan(plan.id, PlanMark::NotAPlan).unwrap();
    assert_eq!(page.plan, None);
    let err = v.mark_period_plan(plan.id, PlanMark::Agreed(MONDAY)).unwrap_err();
    assert!(err.to_string().contains("isn’t the plan"), "{err}");
}

#[test]
fn a_look_back_is_added_after_the_plan_and_a_second_after_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let plan = write(&v, Period::Week, MONDAY, "Run three times.");

    let once =
        v.review_period_plan(plan.id, "Ran twice.", date(2026, 9, 13), plan.updated_at).unwrap();
    assert_eq!(once.plan.unwrap().reviewed, Some(date(2026, 9, 13)));
    let err =
        v.review_period_plan(plan.id, "Late.", date(2026, 9, 14), plan.updated_at).unwrap_err();
    assert!(matches!(err, Error::Conflict { .. }), "{err}");

    let twice =
        v.review_period_plan(plan.id, "Slept well.", date(2026, 9, 14), once.updated_at).unwrap();
    let text = twice.body.to_markdown();
    let at = |word: &str| text.find(word).unwrap_or_else(|| panic!("no {word:?} in {text}"));
    assert!(at("Run three times.") < at("How it went"), "{text}");
    assert!(at("Ran twice.") < at("Slept well."), "{text}");
    assert_eq!(text.matches("How it went").count(), 2, "{text}");
}

#[test]
fn the_plans_in_force_run_from_the_longest_period_to_the_shortest() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    for period in [Period::Week, Period::Year, Period::Day, Period::Month, Period::Quarter] {
        write(&v, period, MONDAY, "Rest.");
    }
    write(&v, Period::Week, date(2026, 9, 14), "Next.");
    let found: Vec<Period> =
        v.period_plans_in_force(MONDAY).unwrap().iter().map(|e| e.plan.unwrap().period).collect();
    assert_eq!(found, [Period::Year, Period::Quarter, Period::Month, Period::Week, Period::Day]);
}

#[test]
fn a_list_of_plans_holds_those_whose_periods_overlap_the_days_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let august = write(&v, Period::Month, date(2026, 8, 1), "Aug.");
    let september = write(&v, Period::Month, date(2026, 9, 1), "Sep.");
    let week = write(&v, Period::Week, MONDAY, "Week.");
    let ids = |period, from, to| -> Vec<_> {
        v.period_plans(period, from, to).unwrap().iter().map(|e| e.id).collect()
    };
    assert_eq!(ids(None, None, None), [week.id, september.id, august.id]);
    // One day at the edge of a period is enough.
    assert_eq!(ids(None, Some(date(2026, 8, 31)), Some(date(2026, 8, 31))), [august.id]);
    assert_eq!(ids(None, Some(date(2026, 9, 13)), None), [week.id, september.id]);
    assert_eq!(ids(Some(Period::Month), None, Some(date(2026, 9, 1))), [september.id, august.id]);
}

#[test]
fn the_plans_are_not_among_the_journals_open_to_learn_from() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut daily = Journal::new("Daily");
    daily.assistant_learns = true;
    v.save_journal(&daily).unwrap();
    let mut plans = v.plans_journal_or_new().unwrap();
    plans.assistant_learns = true;
    v.save_journal(&plans).unwrap();
    let mut settings = v.agent_settings().unwrap();
    settings.learn_from_journals = true;
    v.save_agent_settings(&settings).unwrap();

    let open: Vec<JournalId> =
        v.journals_open_to_assistant().unwrap().iter().map(|j| j.id).collect();
    assert_eq!(open, [daily.id]);
}

#[test]
fn an_older_client_leaves_out_one_journal_or_none_by_its_old_name() {
    let (a, b) = (JournalId::new(), JournalId::new());
    let read = |v| serde_json::from_value::<EntryQuery>(v).unwrap().not_journals;
    assert_eq!(read(json!({ "notJournal": a.to_string() })), [a]);
    assert!(read(json!({ "notJournal": null })).is_empty());
    assert!(read(json!({})).is_empty());
    assert_eq!(read(json!({ "notJournals": [a.to_string(), b.to_string()] })), [a, b]);
}

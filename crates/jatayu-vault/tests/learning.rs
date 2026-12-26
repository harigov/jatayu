//! What a real vault keeps to learn from: the answers to suggestions, what was
//! put back or moved by hand, the agreed plan beside its first draft, and what
//! goes again. See `jatayu_core::vault::learning` and
//! `docs/plans/learned-prompts.md`.

mod support;

use jatayu_core::Timestamped;
use jatayu_core::agent::changes::{Before, ChangeArea, ChangeDraft, RecordRef};
use jatayu_core::learning::{
    Act, CaseSource, Learnable, Learned, LearningCase, LeftOutNews, Lesson, MAX_LINE_CHARS,
    MAX_OWN_LINES, PartOfDay, told,
};
use jatayu_core::mail::{MailWriting, VoiceLearning};
use jatayu_core::proposal::{About, AboutKind, DeclineReason, Outcome, ProposalSource};
use jatayu_core::task::Session;
use jatayu_core::tracker::Period;
use jatayu_core::vault::PeriodPlanText;
use jatayu_core::{
    Area, BlockSubject, ConversationId, Goal, LessonId, Note, Payload, Proposal, ProposedRecord,
    RoutineRunId, Task, TaskId, TaskStatus, TimeBlock, Vault,
};
use jiff::civil::{Date, date};
use jiff::{SignedDuration, Timestamp};

/// A vault with the assistant on: nothing is kept to learn from without it.
fn vault(dir: &std::path::Path) -> Vault {
    let v = support::vault(dir);
    let mut settings = v.agent_settings().unwrap();
    settings.enabled = true;
    v.save_agent_settings(&settings).unwrap();
    v
}

fn now() -> Timestamp {
    Timestamp::now()
}

fn cases(v: &Vault, prompt: Learnable) -> Vec<LearningCase> {
    v.learning_cases(prompt, None).unwrap()
}

fn none_at_all(v: &Vault) {
    for prompt in Learnable::ALL {
        assert_eq!(cases(v, prompt), [], "{prompt:?}");
    }
}

fn suggest(v: &Vault, record: ProposedRecord, by: ProposalSource) -> Proposal {
    let proposal = Proposal::new(Payload::Create { record }, "Suggested", now(), "UTC").made_by(by);
    v.save_proposal(&proposal).unwrap();
    proposal
}

fn a_run() -> ProposalSource {
    ProposalSource::Run { run_id: RoutineRunId::new() }
}

fn a_task(title: &str) -> ProposedRecord {
    ProposedRecord::Task(Box::new(Task::new(title)))
}

/// A task suggested from the notes of a meeting, and that meeting's note.
fn from_a_meeting(v: &Vault, task: &Task) -> (Note, Proposal) {
    let note = Note::new("Planning");
    v.save_note(&note, None).unwrap();
    let mut proposal = Proposal::new(
        Payload::Create { record: ProposedRecord::Task(Box::new(task.clone())) },
        "Suggested",
        now(),
        "UTC",
    )
    .made_by(ProposalSource::Meeting { note_id: note.id });
    proposal.about = Some(About { kind: AboutKind::Note, id: note.id.to_string() });
    v.save_proposal(&proposal).unwrap();
    (note, proposal)
}

#[test]
fn accepting_a_runs_task_as_it_was_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let p = suggest(&v, a_task("Buy the paint"), a_run());
    v.accept_proposal(p.id, None, false, now()).unwrap();
    let kept = cases(&v, Learnable::Suggestions);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].act, Act::Kept);
    assert_eq!(kept[0].made, "Buy the paint");
    assert_eq!(kept[0].became, "");
}

#[test]
fn a_meetings_task_changed_first_keeps_both_texts_and_goes_with_its_note() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let task = Task::new("Send the deck");
    let (note, p) = from_a_meeting(&v, &task);
    let mut edited = task.clone();
    edited.title = "Send Maya the deck".into();
    let edited = ProposedRecord::Task(Box::new(edited));
    v.accept_proposal(p.id, Some(edited), false, now()).unwrap();

    let kept = cases(&v, Learnable::MeetingSteps);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].act, Act::Changed);
    assert_eq!(kept[0].made, "Send the deck");
    assert_eq!(kept[0].became, "Send Maya the deck");
    assert_eq!(kept[0].source, Some(CaseSource::Meeting { note: note.id }));

    v.delete_note(note.id).unwrap();
    assert_eq!(cases(&v, Learnable::MeetingSteps), []);
}

#[test]
fn a_dismissal_keeps_why() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let p = suggest(&v, a_task("Tidy the shed"), a_run());
    v.decline_proposal(p.id, Some(DeclineReason::NeverThis), now()).unwrap();
    let kept = cases(&v, Learnable::Suggestions);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].act, Act::Dismissed);
    assert_eq!(kept[0].why, "never this");
}

#[test]
fn a_failed_accept_and_suggestions_of_other_makers_teach_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    // Its project was never saved, so accepting it fails.
    let ghost = jatayu_core::Project::new("Never saved").id;
    let record = ProposedRecord::Task(Box::new(Task::new("Buy the paint").in_project(ghost)));
    let p = suggest(&v, record, a_run());
    assert!(v.accept_proposal(p.id, None, false, now()).is_err());

    let p = suggest(&v, a_task("Get in touch with Sam"), ProposalSource::KeepInTouch);
    v.accept_proposal(p.id, None, false, now()).unwrap();
    let conversation = ProposalSource::Conversation { conversation_id: ConversationId::new() };
    let p = suggest(&v, a_task("Look at this later"), conversation);
    v.decline_proposal(p.id, None, now()).unwrap();
    none_at_all(&v);
}

#[test]
fn nothing_is_kept_when_switched_off_or_without_the_assistant() {
    let dir = tempfile::tempdir().unwrap();
    let v = support::vault(dir.path());
    let p = suggest(&v, a_task("Buy the paint"), a_run());
    v.accept_proposal(p.id, None, false, now()).unwrap();
    none_at_all(&v);

    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    v.change_learned(Learnable::Suggestions, |l| {
        l.off = true;
        Ok(())
    })
    .unwrap();
    let p = suggest(&v, a_task("Buy the paint"), a_run());
    v.accept_proposal(p.id, None, false, now()).unwrap();
    none_at_all(&v);
}

fn moved_a_day(v: &Vault, run: Option<RoutineRunId>) -> jatayu_core::ChangeId {
    let mut task = Task::new("Draft the plan");
    task.due_date = Some(date(2030, 6, 4));
    v.save_task(&task).unwrap();
    let was = v.task(task.id).unwrap();
    let mut moved = was.clone();
    moved.due_date = Some(date(2030, 6, 6));
    moved.updated_at = was.updated_at + SignedDuration::from_secs(60);
    v.save_task(&moved).unwrap();
    let draft = ChangeDraft {
        tool: "update_task".into(),
        area: ChangeArea::Schedule,
        summary: "Moved “Draft the plan” to Thursday".into(),
        why: String::new(),
        before: vec![Before::Task(Box::new(was))],
        created: Vec::new(),
        event: None,
    };
    v.record_change(run, draft).unwrap().id
}

#[test]
fn undoing_a_runs_change_to_the_schedule_is_put_back() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let change = moved_a_day(&v, Some(RoutineRunId::new()));
    assert_eq!(cases(&v, Learnable::DayPlan), [], "only making a change teaches nothing");
    v.undo_change(change).unwrap();
    let kept = cases(&v, Learnable::DayPlan);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].act, Act::PutBack);
    assert_eq!(kept[0].made, "Moved “Draft the plan” to Thursday");
}

#[test]
fn a_task_a_run_moved_is_evidence_the_first_time_the_person_moves_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    moved_a_day(&v, Some(RoutineRunId::new()));
    let mut task = v.tasks(&Default::default()).unwrap().remove(0);
    // As the Tasks app saves: several at once.
    task.due_date = Some(date(2030, 6, 10));
    v.save_tasks_by_owner(&[Task::new("Another"), task.clone()]).unwrap();
    let kept = moves(&v);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].made, "Draft the plan; due Thu Jun 6");
    assert_eq!(kept[0].became, "Draft the plan; due Mon Jun 10");

    let mut task = v.task(task.id).unwrap();
    task.due_date = Some(date(2030, 6, 12));
    v.save_task_by_owner(&task).unwrap();
    assert_eq!(moves(&v).len(), 1, "the 10th was their own day");
}

fn a_block(v: &Vault) -> TimeBlock {
    let start: Timestamp = "2030-06-03T09:00:00Z".parse().unwrap();
    let mut block = TimeBlock::new(BlockSubject::Adhoc, start, 60, "UTC");
    block.title = "Gym".into();
    v.save_block(&block).unwrap();
    v.block(block.id).unwrap()
}

fn move_an_hour(v: &Vault, block: &TimeBlock) -> TimeBlock {
    let mut to = block.clone();
    to.start += SignedDuration::from_hours(1);
    to.end += SignedDuration::from_hours(1);
    v.save_block_by_owner(&to).unwrap();
    v.block(to.id).unwrap()
}

fn moves(v: &Vault) -> Vec<LearningCase> {
    cases(v, Learnable::DayPlan).into_iter().filter(|c| c.act == Act::Moved).collect()
}

#[test]
fn a_block_a_run_placed_is_evidence_the_first_time_it_is_moved() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let block = a_block(&v);
    let draft = ChangeDraft {
        tool: "create_block".into(),
        area: ChangeArea::Schedule,
        summary: "Set time aside for the gym".into(),
        why: String::new(),
        before: Vec::new(),
        created: vec![RecordRef::Block(block.id)],
        event: None,
    };
    v.record_change(Some(RoutineRunId::new()), draft).unwrap();

    let moved = move_an_hour(&v, &block);
    let kept = moves(&v);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].made, "Gym, Monday 09:00 to 10:00");
    assert_eq!(kept[0].became, "Gym, Monday 10:00 to 11:00");
    assert_eq!(kept[0].facts.minutes, Some(60));
    assert_eq!(kept[0].facts.part_of_day, Some(PartOfDay::Morning));

    move_an_hour(&v, &moved);
    assert_eq!(moves(&v).len(), 1, "theirs after the first move");
}

#[test]
fn moving_a_block_nobody_planned_teaches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let block = a_block(&v);
    move_an_hour(&v, &block);
    none_at_all(&v);
}

#[test]
fn an_agreed_week_is_set_beside_its_first_draft() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let write = |day: Date| {
        let text = PeriodPlanText {
            period: Period::Week,
            day,
            title: None,
            body: "Ship the report.",
            expect: None,
        };
        v.write_period_plan(text, "UTC").unwrap().0
    };

    let mut entry = write(date(2026, 9, 7));
    let read = entry.updated_at;
    entry.body = jatayu_core::RichDoc::from_markdown("Ship the report.\n\nSleep more.");
    entry.touch();
    v.save_entry(&entry, Some(read)).unwrap();
    let edited = v.entry(entry.id).unwrap();
    v.agree_period_plan(edited.id, date(2026, 9, 7), edited.updated_at).unwrap();

    let kept = cases(&v, Learnable::WeekPlan);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].act, Act::Changed);
    assert!(kept[0].became.contains("Sleep more."), "{:?}", kept[0]);
    assert_eq!(kept[0].source, Some(CaseSource::Plan { entry: entry.id }));

    let next = write(date(2026, 9, 14));
    v.agree_period_plan(next.id, date(2026, 9, 14), next.updated_at).unwrap();
    let kept = cases(&v, Learnable::WeekPlan);
    assert_eq!(kept.len(), 2);
    assert_eq!(kept.iter().filter(|c| c.act == Act::Kept).count(), 1);

    // A plan deleted takes what it taught with it, and its first draft.
    v.delete_entry(entry.id).unwrap();
    let left = cases(&v, Learnable::WeekPlan);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].source, Some(CaseSource::Plan { entry: next.id }));
    let draft = write(date(2026, 9, 21));
    assert_eq!(v.learned(Learnable::WeekPlan).unwrap().drafts.len(), 1);
    v.delete_entry(draft.id).unwrap();
    assert_eq!(v.learned(Learnable::WeekPlan).unwrap().drafts, []);
}

#[test]
fn what_was_left_in_a_deleted_meeting_is_not_told_of() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let leave_out = |note: &Note| {
        let news = LeftOutNews {
            meeting: note.title.clone(),
            note: note.id,
            steps: vec!["Thank Sam".into()],
            at: now(),
            told_at: None,
        };
        let set = |l: &mut Learned| {
            l.left_out = Some(news);
            Ok(())
        };
        v.change_learned(Learnable::MeetingSteps, set).unwrap();
    };
    let learned = || v.learned(Learnable::MeetingSteps).unwrap();
    let (first, second) = (Note::new("One to one"), Note::new("Planning"));
    v.save_note(&first, None).unwrap();
    v.save_note(&second, None).unwrap();

    leave_out(&first);
    v.delete_note(second.id).unwrap();
    assert!(told::telling(&learned()).is_some(), "another meeting's");
    v.delete_note(first.id).unwrap();
    assert_eq!(learned().left_out, None, "the next first time is told instead");

    // Told already: that it was stays, and nothing of the meeting.
    v.save_note(&second, None).unwrap();
    leave_out(&second);
    let telling = told::telling(&learned()).unwrap();
    v.change_learned(Learnable::MeetingSteps, |l| Ok(l.told(&telling, now()))).unwrap();
    v.delete_note(second.id).unwrap();
    let news = learned().left_out.unwrap();
    assert!(news.told_at.is_some() && news.meeting.is_empty() && news.steps.is_empty());
    assert_eq!(told::telling(&learned()), None);
}

#[test]
fn suggestions_answered_before_any_were_kept_say_what_was_made_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let v = support::vault(dir.path());
    let accept = |record: ProposedRecord, edited: ProposedRecord| {
        let p = suggest(&v, record, a_run());
        let p = v.accept_proposal(p.id, Some(edited), false, now()).unwrap();
        match p.outcome {
            Outcome::Accepted { saved_as, .. } => saved_as,
            other => panic!("{other:?}"),
        }
    };
    let start: Timestamp = "2030-06-03T14:00:00Z".parse().unwrap();
    let mut block = TimeBlock::new(BlockSubject::Adhoc, start, 60, "UTC");
    block.title = "Focus".into();
    let mut earlier = block.clone();
    earlier.start -= SignedDuration::from_hours(5);
    earlier.end -= SignedDuration::from_hours(5);
    accept(ProposedRecord::Block(block), ProposedRecord::Block(earlier));

    let so_far = v.cases_so_far(Learnable::DayPlan).unwrap();
    assert_eq!(so_far.len(), 1);
    assert_eq!(so_far[0].act, Act::Changed);
    assert_eq!(so_far[0].became, "Focus, Monday 09:00 to 10:00");

    // What they made of this one cannot be read any more.
    let task = Task::new("Buy the paint");
    let mut edited = task.clone();
    edited.title = "Buy the blue paint".into();
    let saved =
        accept(ProposedRecord::Task(Box::new(task)), ProposedRecord::Task(Box::new(edited)));
    assert_eq!(v.cases_so_far(Learnable::Suggestions).unwrap().len(), 1);
    v.delete_task(TaskId::parse(&saved).unwrap()).unwrap();
    assert_eq!(v.cases_so_far(Learnable::Suggestions).unwrap(), []);
}

#[test]
fn forgetting_clears_the_lines_and_cases_and_keeps_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let p = suggest(&v, a_task("Buy the paint"), a_run());
    v.accept_proposal(p.id, None, false, now()).unwrap();
    v.change_learned(Learnable::Suggestions, |l| {
        l.add_own("Nothing about the shed.", now())?;
        l.version = 1;
        l.lines.push(Lesson {
            id: LessonId::new(),
            text: "Suggest errands on Saturdays.".into(),
            why: String::new(),
            since: now(),
            cases: Vec::new(),
            from: Vec::new(),
        });
        Ok(())
    })
    .unwrap();

    v.forget_learned(Learnable::Suggestions, now()).unwrap();
    let learned = v.learned(Learnable::Suggestions).unwrap();
    assert!(learned.lines.is_empty());
    assert_eq!(learned.own.len(), 1);
    assert_eq!(learned.own[0].text, "Nothing about the shed.");
    none_at_all(&v);
}

fn with_notes(v: &Vault, edited: bool) {
    v.save_voice_learning(&VoiceLearning {
        notes: "- Keep it short.\n- Sign off with H.".into(),
        edited,
        ..VoiceLearning::default()
    })
    .unwrap();
}

#[test]
fn notes_nobody_edited_become_the_first_version_once() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    with_notes(&v, false);
    assert!(v.carry_over_voice_notes().unwrap());
    let learned = v.learned(Learnable::MailReplies).unwrap();
    assert!(!learned.off);
    assert_eq!(learned.version, 1);
    assert_eq!(learned.versions.len(), 1);
    let lines: Vec<&str> = learned.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(lines, ["Keep it short.", "Sign off with H."]);
    assert!(learned.own.is_empty());
    assert_eq!(v.voice_learning().unwrap().notes, "");

    assert!(!v.carry_over_voice_notes().unwrap(), "done once");
    assert_eq!(v.learned(Learnable::MailReplies).unwrap(), learned);
}

#[test]
fn edited_notes_become_their_own_lines_and_learning_off_stays_off() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    with_notes(&v, true);
    v.save_mail_writing(&MailWriting { learn: false, ..MailWriting::default() }).unwrap();
    assert!(v.carry_over_voice_notes().unwrap());
    let learned = v.learned(Learnable::MailReplies).unwrap();
    assert!(learned.off);
    assert!(learned.lines.is_empty());
    let own: Vec<&str> = learned.own.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(own, ["Keep it short.", "Sign off with H."]);
}

#[test]
fn more_notes_than_there_may_be_lines_all_come_over() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut notes: Vec<String> = (1..=45).map(|n| format!("- Rule number {n} of mine.")).collect();
    let long: Vec<String> = (1..=60).map(|n| format!("word{n}")).collect();
    notes.push(format!("- {}", long.join(" ")));
    notes.push(format!("- {}", "x".repeat(MAX_LINE_CHARS + 50)));
    let notes = notes.join("\n");
    v.save_voice_learning(&VoiceLearning { notes, edited: true, ..Default::default() }).unwrap();
    // Something else began the section first.
    v.change_learned(Learnable::MailReplies, |l| {
        l.read_through = Some(now());
        Ok(())
    })
    .unwrap();
    assert!(v.carry_over_voice_notes().unwrap());
    let own = v.learned(Learnable::MailReplies).unwrap().own;
    assert_eq!(own.len(), MAX_OWN_LINES);
    let all = own.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
    assert!((1..=45).all(|n| all.contains(&format!("Rule number {n} of mine."))), "{all}");
    assert!(all.contains("word1 word2") && all.contains("word60"));
    assert_eq!(all.matches("word").count(), 60, "a long one becomes several");
    assert!(!v.carry_over_voice_notes().unwrap(), "done once");
}

#[test]
fn plan_numbers_count_sessions_and_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let goal = Goal::new(area.id, "Get strong");
    v.save_goal(&goal).unwrap();

    let day = date(2026, 12, 9);
    let done_at: Timestamp = "2026-12-09T12:00:00Z".parse().unwrap();
    let save = |title: &str, session: bool, done: bool| {
        let mut task = Task::new(title);
        task.due_date = Some(day);
        task.session = session.then(|| Session::new(goal.id));
        if done {
            task.status = TaskStatus::Done;
            task.completed_at = Some(done_at);
        }
        v.save_task(&task).unwrap();
    };
    save("Squat", true, true);
    save("Press", true, false);
    save("Buy chalk", false, true);

    let numbers = v.plan_numbers(date(2026, 12, 14)).unwrap();
    assert_eq!(numbers.sessions.len(), 1);
    let slot = &numbers.sessions[0];
    assert_eq!((slot.weekday, slot.part), (day.weekday(), None));
    assert_eq!((slot.planned, slot.done), (2, 1));
    assert_eq!((numbers.tasks_planned, numbers.tasks_done), (1, 1));
}

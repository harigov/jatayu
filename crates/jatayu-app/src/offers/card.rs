//! The corner card as the panel draws it, the brief on it, and the presses
//! on it.

use super::*;

/// The meeting card as the panel draws it, made from the face it wears, the
/// offer, and the brief when there is one.
///
/// `seconds` is what is left on the countdown, and is read only on that face.
/// `now` and `zone` are the clock and the person's own time zone, passed in so
/// that this has no clock in it.
///
/// The kicker says when the meeting is, or what the countdown counts to. Under
/// the head the meeting is drawn as an event -- its hours in the person's own
/// time, the day, where it is, the call's service, the calendar, and a face
/// for each person coming with their answer to the invitation -- and then, with
/// a brief, who they are, what the meeting is for, what the person promised to
/// raise (boxes to tick), what is open between them and these people, the
/// invitation's agenda, and the context folded away: in that order, and with
/// nothing in it that is empty. A call nobody put on a calendar has no event
/// to draw.
pub(super) fn meeting_panel(
    phase: CardPhase,
    seconds: u32,
    payload: &OfferPayload,
    brief: Option<&MeetingBrief>,
    now: jiff::Timestamp,
    zone: &TimeZone,
) -> crate::panel::Panel {
    use crate::panel::{Action, Block, Kind, Owner, Panel, Tone};
    let counting = phase == CardPhase::Countdown;
    let event = event_card(payload, brief, now, zone).map(Block::Event);
    let from_brief = brief.map(brief_blocks).unwrap_or_default();
    let blocks: Vec<Block> = event.into_iter().chain(from_brief).collect();
    let not_now = |label: &str| Action::new("notNow", label).icon("close");
    Panel {
        id: payload.key.clone(),
        owner: Owner::Meeting,
        kind: Kind::Meeting,
        tone: if counting { Tone::Attention } else { Tone::Neutral },
        kicker: kicker(phase, payload, now),
        title: payload.title.clone(),
        count: counting.then(|| format!("{seconds}s")),
        body: None,
        meter: false,
        blocks,
        expires: None,
        actions: match phase {
            // Before the call is joined. With a link, both: start recording
            // (already in the meeting, or joining it yourself) and open the
            // link and record. Without one, there is nothing to join.
            CardPhase::Join => {
                let start = Action::new("take", "Start recording").icon("mic");
                let mut actions = if payload.join_url.is_some() {
                    vec![
                        start,
                        Action::new("join", "Join & start recording").primary().icon("join"),
                    ]
                } else {
                    vec![start.primary()]
                };
                actions.push(not_now("Not now"));
                actions
            }
            // An offer to carry on an earlier note: carrying it on, or a
            // new note -- the call that looked like a rejoin may be the next
            // meeting.
            CardPhase::Countdown if payload.continues.is_some() => vec![
                Action::new("take", "Continue").primary().icon("mic"),
                Action::new("fresh", "New note"),
                not_now("Cancel"),
            ],
            CardPhase::Ask if payload.continues.is_some() => vec![
                Action::new("take", "Continue").primary().icon("mic"),
                Action::new("fresh", "New note"),
                not_now("Not now"),
            ],
            CardPhase::Countdown => {
                vec![Action::new("take", "Take notes").primary().icon("mic"), not_now("Cancel")]
            }
            CardPhase::Ask => {
                vec![Action::new("take", "Take notes").primary().icon("mic"), not_now("Not now")]
            }
        },
        busy: false,
    }
}

/// The small line above the card's title: "Meeting · in 2 min", or, once the
/// countdown is running, what it counts to. A call with no event behind it is
/// a "Call", and has no time to say.
pub(super) fn kicker(phase: CardPhase, payload: &OfferPayload, now: jiff::Timestamp) -> String {
    if phase == CardPhase::Countdown {
        return "Recording starts in".to_string();
    }
    let what = if payload.event_id.is_none() { "Call" } else { "Meeting" };
    match payload.start {
        Some(start) => format!("{what} \u{b7} {}", timing(start, now)),
        None => what.to_string(),
    }
}

/// When a meeting is, said from where the person stands: "in 2 min", "now",
/// "started 3 min ago". A minute is whole minutes, to the nearest, so "now"
/// is the half-minute either side of the start.
pub(super) fn timing(start: jiff::Timestamp, now: jiff::Timestamp) -> String {
    let secs = start.as_second() - now.as_second();
    match ((secs.abs() + 30) / 60, secs > 0) {
        (0, _) => "now".to_string(),
        (minutes, true) => format!("in {}", span_words(minutes)),
        (minutes, false) => format!("started {} ago", span_words(minutes)),
    }
}

/// "12 min", "1 h", "2 h 5 min".
fn span_words(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// The meeting as an event: its hours in the person's own time ("10:00–10:30"),
/// the day said from today ([`day_words`]), where it is, the call's service,
/// the calendar, and the people coming as faces with their answers. `None`
/// for a call with no start, which is a call nobody put on a calendar.
///
/// Where it is comes from the brief's room; a brief that names only the
/// call's service, or none, leaves it to the service, which is drawn once.
fn event_card(
    payload: &OfferPayload,
    brief: Option<&MeetingBrief>,
    now: jiff::Timestamp,
    zone: &TimeZone,
) -> Option<crate::panel::EventCard> {
    let start = payload.start?;
    let clock = |at: jiff::Timestamp| at.to_zoned(zone.clone()).strftime("%H:%M").to_string();
    let when = match payload.end {
        Some(end) => format!("{}\u{2013}{}", clock(start), clock(end)),
        None => clock(start),
    };
    let join = payload.join_url.as_deref().and_then(join_service).map(str::to_owned);
    let place = brief
        .and_then(|b| b.location.as_deref())
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter(|l| join.as_deref().is_none_or(|j| !l.eq_ignore_ascii_case(j)))
        .map(str::to_owned);
    let calendar = payload.calendar_name.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let calendar = calendar.map(str::to_owned);
    let people = brief
        .map(|b| {
            b.people
                .iter()
                .filter(|p| !p.name.trim().is_empty())
                .map(|p| crate::panel::Person { detail: None, ..person_of(p) })
                .collect()
        })
        .unwrap_or_default();
    Some(crate::panel::EventCard {
        title: payload.title.clone(),
        when,
        date: Some(day_words(start, now, zone)),
        place,
        join,
        calendar,
        people,
        rsvp: None,
    })
}

/// The day a meeting is on, said from today in the person's own time:
/// "Today", "Tomorrow", or the weekday and the date -- "Thu 27 Nov".
pub(super) fn day_words(start: jiff::Timestamp, now: jiff::Timestamp, zone: &TimeZone) -> String {
    let day = start.to_zoned(zone.clone()).date();
    let today = now.to_zoned(zone.clone()).date();
    if day == today {
        "Today".to_string()
    } else if today.tomorrow().is_ok_and(|t| t == day) {
        "Tomorrow".to_string()
    } else {
        day.strftime("%a, %b %-d").to_string()
    }
}

/// Somebody on the brief as the panel draws a person: their name, address,
/// the line on who they are, and their answer to the invitation.
fn person_of(p: &jatayu_core::meeting::brief::MeetingBriefPerson) -> crate::panel::Person {
    crate::panel::Person {
        name: p.name.trim().to_string(),
        email: p.email.clone(),
        detail: Some(p.line.trim()).filter(|l| !l.is_empty()).map(str::to_owned),
        status: p.response.map(rsvp_of),
        organizer: false,
        you: false,
    }
}

/// An answer to an invitation, as the calendar keeps it, as the panel draws
/// it.
pub(super) fn rsvp_of(response: jatayu_core::mail::AttendeeResponse) -> crate::panel::Rsvp {
    use crate::panel::Rsvp;
    use jatayu_core::mail::AttendeeResponse;
    match response {
        AttendeeResponse::Accepted => Rsvp::Accepted,
        AttendeeResponse::Tentative => Rsvp::Tentative,
        AttendeeResponse::Declined => Rsvp::Declined,
        AttendeeResponse::NeedsAction => Rsvp::NeedsAction,
    }
}

/// The most agenda lines the card shows. The brief keeps more, for the
/// calendar; a card with room for twelve would be a page.
const CARD_AGENDA: usize = 5;
/// More people than this are folded under "More".
const CARD_PEOPLE_OPEN: usize = 3;

/// What the brief adds to the card under the event, in the order that matters
/// walking in: who the people are (folded when there are more than
/// [`CARD_PEOPLE_OPEN`]), what the meeting is for, what to raise (the boxes),
/// what is open between the person and the people there (not folded: it is
/// what they most need to read), the invitation's agenda, and the context,
/// which is the longest and so the one folded away. A part with nothing in it
/// is left out.
fn brief_blocks(brief: &MeetingBrief) -> Vec<crate::panel::Block> {
    use crate::panel::{Block, Check, Item, Section};
    let plain = |text: &String| Item { text: text.trim().to_string(), detail: None, check: None };
    let lines = |lines: &[String]| -> Vec<Item> {
        lines.iter().filter(|l| !l.trim().is_empty()).map(plain).collect()
    };
    let list = |heading: &str, items: Vec<Item>, folded: bool| {
        (!items.is_empty())
            .then(|| Block::List(Section { heading: heading.to_string(), items, folded }))
    };

    let people: Vec<crate::panel::Person> =
        brief.people.iter().filter(|p| !p.name.trim().is_empty()).map(person_of).collect();
    let folded_people = people.len() > CARD_PEOPLE_OPEN;
    let people = (!people.is_empty()).then(|| Block::People {
        heading: Some("Who\u{2019}s coming".to_string()),
        people,
        folded: folded_people,
    });
    let summary = brief
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Block::Text { heading: None, text: s.to_string(), folded: false });
    // The one thing they are trying that matters with somebody coming: their
    // own feedback, so it sits right under what the meeting is for, open.
    let for_you = brief.for_you.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| {
        Block::Text { heading: Some("For you".into()), text: s.to_string(), folded: false }
    });
    let to_raise: Vec<Item> = brief
        .talking_points
        .iter()
        .map(|point| Item {
            text: point.text.trim().to_string(),
            detail: Some(point.with.trim()).filter(|w| !w.is_empty()).map(|w| format!("with {w}")),
            check: Some(Check { action: format!("done:{}", point.task_id), done: point.done }),
        })
        .collect();
    let mut agenda = lines(&brief.agenda);
    agenda.truncate(CARD_AGENDA);
    [
        people,
        summary,
        for_you,
        list("To raise", to_raise, false),
        list("Worth covering", lines(&brief.open), false),
        list("Agenda", agenda, false),
        list("Context", lines(&brief.context), true),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A button on a meeting card was pressed, or a box on it ticked. See
/// [`crate::panel::on_action`].
///
/// A button is answered as the notification's would be. A box is a talking
/// point -- `done:{taskId}` -- and ticking it completes the task. Closing the
/// card ([`crate::panel::DISMISS`]) is "Not now".
pub fn on_panel_action(app: &AppHandle, key: &str, action: &str) {
    if action == crate::panel::DISMISS {
        // Closed: the card's own "Not now". Down at once, and its countdown
        // with it -- one left running would take notes when it reached
        // nought, whether or not the answer had got there first.
        if drop_notice(app, key).is_none() {
            crate::panel::dismiss(app, key);
        }
        on_notice_action(app, key, "notNow", None, None);
    } else if matches!(action, "take" | "fresh" | "join" | "notNow") {
        on_notice_action(app, key, action, None, None);
    } else if let Some(task) = point_of(action) {
        let (app, key) = (app.clone(), key.to_string());
        tauri::async_runtime::spawn(async move { complete_point(&app, &key, task).await });
    } else {
        tracing::debug!(key, action, "a press on a meeting card that means nothing");
    }
}

/// The task a talking point's `done:{taskId}` action names.
pub(super) fn point_of(action: &str) -> Option<TaskId> {
    action.strip_prefix("done:")?.parse().ok()
}

/// Complete the task behind a talking point and tick the point. A failure
/// leaves it unticked, and the card as it was: the person can try again, and a
/// card that said done about a task that is not would be worse than one that
/// said nothing.
///
/// Only a task that is a point on this card's own brief is completed: the
/// action comes from the page, and what a card may do is what it shows.
async fn complete_point(app: &AppHandle, key: &str, task: TaskId) {
    let Some(done) = offers(app).with(|o| o.point(key, task)) else {
        tracing::debug!(key, task = %task, "a talking point that is not on the card");
        return;
    };
    // Ticked already, in the brief: the page drew the box again, and what is
    // wanted is the card as it was.
    if !done && let Err(e) = finish_task(app, task).await {
        tracing::warn!(error = %e, key, task = %task, "could not complete a talking point's task");
        return;
    }
    offers(app).with(|o| o.tick_point(key, task));
    redraw(app, key);
}

/// Mark task `id` done, the way the interface does: the task as the service
/// has it, made done ([`mark_done`]), and saved back whole.
///
/// The task is edited as the JSON the service sent, not decoded into this
/// build's [`jatayu_core::Task`] and encoded again, for the reason
/// [`turn_mic_offers_off`] gives: a field a newer vault's task has, which
/// this build does not know, would be saved away. There is no command that
/// changes a task's status alone.
async fn finish_task(app: &AppHandle, id: TaskId) -> CommandResult<()> {
    let session = app.state::<AppState>().session().as_session();
    let mut task = session.call(Ctx::local(), "get_task", json!({ "id": id })).await?;
    mark_done(&mut task, jiff::Timestamp::now())?;
    session.call(Ctx::local(), "save_task", json!({ "task": task })).await?;
    Ok(())
}

/// `task`, as `get_task` sent it, with what finishing it changes and nothing
/// else: `status`, `completedAt` and `updatedAt`. This is what
/// [`jatayu_core::Completable::set_status`] does to a decoded task --
/// stamped `now` the first time it is done, and left alone if it already was,
/// so "finished on Tuesday" does not become "finished on Friday" -- and what
/// the interface's `toggleDoneOf` writes.
pub(super) fn mark_done(task: &mut Value, now: jiff::Timestamp) -> CommandResult<()> {
    let Some(fields) = task.as_object_mut() else {
        return Err(CommandError::new("invalid", "get_task answered oddly"));
    };
    let stamped = fields.get("completedAt").filter(|at| !at.is_null()).cloned();
    fields.insert("status".to_string(), json!(TaskStatus::Done));
    fields.insert("completedAt".to_string(), stamped.unwrap_or_else(|| json!(now)));
    fields.insert("updatedAt".to_string(), json!(now));
    Ok(())
}

/// A meeting's brief is ready (`jatayu_service::meeting::brief`): kept for
/// its offer, and drawn on the card if the card is up.
pub fn on_meeting_brief(app: &AppHandle, brief: MeetingBrief) {
    let key = brief.key.clone();
    offers(app).with(|o| o.keep_brief(brief, jiff::Timestamp::now()));
    redraw(app, &key);
}

/// A card has gone up for `payload` with no brief behind it: ask the service
/// once for one it has already prepared, and draw the card again if there is
/// one. The service answers from what it holds and never waits on a model, so
/// this is quick, but it is a call to a service that may be remote, and the
/// card goes up without waiting for it.
///
/// Once, not on every change of face: the countdown redraws the card five
/// times a second, from the brief kept here.
pub(super) fn fetch_brief(app: &AppHandle, payload: &OfferPayload) {
    let (Some(calendar_id), Some(uid)) = (payload.calendar_id, payload.uid.clone()) else {
        return;
    };
    if offers(app).with(|o| o.briefs.contains_key(&payload.key)) {
        return;
    }
    let (app, key) = (app.clone(), payload.key.clone());
    tauri::async_runtime::spawn(async move {
        let session = app.state::<AppState>().session().as_session();
        let args = json!({ "calendarId": calendar_id, "uid": uid });
        let brief = match session.call(Ctx::local(), "meeting_brief", args).await {
            Ok(Value::Null) => return,
            Ok(value) => match serde_json::from_value::<MeetingBrief>(value) {
                Ok(brief) => brief,
                Err(e) => {
                    tracing::debug!(error = %e, "meeting_brief answered oddly");
                    return;
                }
            },
            Err(e) => {
                tracing::debug!(error = %e, "no brief for the meeting card");
                return;
            }
        };
        // Answered, or withdrawn, while the service was deciding: a brief
        // kept for an offer that is gone would sit there until its meeting
        // ended.
        if offers(&app).with(|o| o.book.find(&key, jiff::Timestamp::now()).is_none()) {
            return;
        }
        on_meeting_brief(&app, brief);
    });
}

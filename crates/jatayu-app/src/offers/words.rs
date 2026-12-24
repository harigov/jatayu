//! The keys offers go by, what they look like on the wire, and what the
//! notifications say.

use super::*;

// ---- keys and payloads ------------------------------------------------------

/// The key of an offer about a calendar event, however it was noticed.
pub(super) fn event_key(calendar_id: CalendarId, uid: &str) -> String {
    format!("event:{calendar_id}:{uid}")
}

/// Whether an offer should start capture on its own, without a press.
///
/// "Always" mode and a transcriber that can actually run: the service never
/// sets `automatic` on an offer that is not `ready`, but this checks both
/// anyway, so a version skew between a remote vault and this shell cannot
/// turn a "set meeting notes up" prompt into a recording that fails
/// silently.
pub(super) fn starts_automatically(offer: &MeetingOffer) -> bool {
    offer.automatic && offer.ready
}

/// What a [`MeetingOffer`] looks like on the wire to the interface, noticed
/// by `source` -- and, for the microphone, whichever application had it.
pub(super) fn calendar_payload(
    offer: &MeetingOffer,
    source: OfferSource,
    app_name: Option<String>,
) -> OfferPayload {
    OfferPayload {
        key: event_key(offer.calendar_id, &offer.uid),
        source,
        event_id: Some(offer.event_id),
        calendar_id: Some(offer.calendar_id),
        uid: Some(offer.uid.clone()),
        series: offer.series.clone(),
        title: offer.title.clone(),
        start: Some(offer.start),
        end: Some(offer.end),
        calendar_name: Some(offer.calendar_name.clone()),
        app: app_name,
        join_url: offer.join_url.clone(),
        ready: offer.ready,
        automatic: starts_automatically(offer),
        auto_record: offer.auto_record,
        recording_id: None,
        continues: None,
        follows: None,
    }
}

/// An offer for a call nobody put on a calendar: the microphone went live
/// and there is no event to tie it to.
pub(super) fn mic_payload(n: u64, app_name: Option<String>, ready: bool) -> OfferPayload {
    OfferPayload {
        key: format!("mic:{n}"),
        source: OfferSource::Microphone,
        event_id: None,
        calendar_id: None,
        uid: None,
        series: None,
        title: match &app_name {
            Some(name) => format!("Call on {name}"),
            None => "Call".to_string(),
        },
        start: None,
        end: None,
        calendar_name: None,
        app: app_name,
        join_url: None,
        ready,
        automatic: false,
        auto_record: false,
        recording_id: None,
        continues: None,
        follows: None,
    }
}

// ---- what the notification says ---------------------------------------------

/// A desktop notification's words, for [`crate::notice::show`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NoticeText {
    pub(super) summary: String,
    pub(super) body: String,
    /// `(action key, label)`, in the order the buttons are drawn.
    pub(super) actions: Vec<(&'static str, &'static str)>,
}

/// The notification for an offer that is a question.
///
/// A calendar offer says which calendar the meeting is on and that it is
/// starting; one the microphone noticed says which application has it
/// instead, since "starting now" is not what the shell knows. A call with
/// no event has nothing to name but the application. A "Join" button is
/// offered first when there is a link to join -- the usual next thing a
/// person does with a meeting that is starting -- and an offer that is not
/// `ready` swaps its buttons for the one that fixes that: taking notes
/// would only fail. When the meeting's brief is known its first line goes on
/// the end of the body ([`brief_line`]).
pub(super) fn notice_text(p: &OfferPayload, brief: Option<&MeetingBrief>) -> NoticeText {
    let in_call_with_no_event = p.source == OfferSource::Microphone && p.event_id.is_none();
    let summary = if in_call_with_no_event {
        "Taking a call? Take notes".to_string()
    } else {
        format!("Take notes for {}?", p.title)
    };
    let mut body = match p.source {
        OfferSource::Calendar => match &p.calendar_name {
            Some(name) => format!("{name} \u{b7} starting now"),
            None => "Starting now".to_string(),
        },
        OfferSource::Microphone => {
            let who = p.app.as_deref().unwrap_or("Another app");
            if in_call_with_no_event {
                format!("{who} is using your microphone.")
            } else {
                format!("{who} is using your microphone")
            }
        }
    };
    if !p.ready {
        if !body.ends_with('.') {
            body.push('.');
        }
        body.push_str(" Meeting notes aren't set up yet.");
        return NoticeText {
            summary,
            body: with_brief(body, brief),
            actions: vec![("setup", "Set up meeting notes"), ("notNow", "Not now")],
        };
    }
    let actions = if p.join_url.is_some() {
        vec![("join", "Join & take notes"), ("take", "Take notes"), ("notNow", "Not now")]
    } else {
        vec![("take", "Take notes"), ("notNow", "Not now")]
    };
    NoticeText { summary, body: with_brief(body, brief), actions }
}

/// The notification for an offer that was not a question: "Always" mode has
/// already started the recording. The one button is how to take it back.
pub(super) fn automatic_notice_text(p: &OfferPayload, brief: Option<&MeetingBrief>) -> NoticeText {
    NoticeText {
        summary: format!("Taking notes for {}", p.title),
        body: with_brief("Started automatically".to_string(), brief),
        actions: vec![("stop", "Stop recording")],
    }
}

/// `body` with the brief's [`brief_line`] under it, if there is a brief with
/// anything to say.
fn with_brief(body: String, brief: Option<&MeetingBrief>) -> String {
    match brief.and_then(brief_line) {
        Some(line) => format!("{body}\n{line}"),
        None => body,
    }
}

/// The most people a notification names before "+2".
const NOTICE_PEOPLE: usize = 3;
/// The longest a notification's brief line is, in characters. A banner shows
/// a line or two of its body, and what it cuts off is not read.
pub(super) const NOTICE_LINE_CHARS: usize = 100;
/// The longest the topic in that line is, so one long agenda item cannot push
/// the people off the end of it.
const NOTICE_TOPIC_CHARS: usize = 56;

/// The one line of a brief a notification has room for: who is coming and the
/// first thing worth knowing -- "With Jake, Petra · Agenda: Q3 budget".
///
/// What the person promised to raise comes before anything else, because it is
/// theirs; what is open between them and these people before the agenda,
/// because it is what they owe and are owed; the agenda before the summary,
/// because it is what the meeting is to cover. `None` for a brief that names
/// nobody and says nothing.
pub(super) fn brief_line(brief: &MeetingBrief) -> Option<String> {
    let mut parts = Vec::new();
    let names: Vec<&str> =
        brief.people.iter().map(|p| p.name.trim()).filter(|n| !n.is_empty()).collect();
    if !names.is_empty() {
        let shown = names[..names.len().min(NOTICE_PEOPLE)].join(", ");
        parts.push(match names.len().saturating_sub(NOTICE_PEOPLE) {
            0 => format!("With {shown}"),
            more => format!("With {shown} +{more}"),
        });
    }
    let topic = brief
        .talking_points
        .iter()
        .find(|p| !p.done)
        .map(|p| format!("To raise: {}", p.text.trim()))
        .or_else(|| {
            let first = brief.open.iter().map(|l| l.trim()).find(|l| !l.is_empty());
            first.map(|o| format!("Open: {o}"))
        })
        .or_else(|| {
            let first = brief.agenda.iter().map(|l| l.trim()).find(|l| !l.is_empty());
            first.map(|a| format!("Agenda: {a}"))
        })
        .or_else(|| {
            let summary = brief.summary.as_deref().map(str::trim);
            summary.filter(|s| !s.is_empty()).map(str::to_owned)
        });
    parts.extend(topic.map(|t| shorten(&t, NOTICE_TOPIC_CHARS)));
    (!parts.is_empty()).then(|| shorten(&parts.join(" \u{b7} "), NOTICE_LINE_CHARS))
}

/// `text` cut to `max` characters, on a character boundary, with an ellipsis
/// where anything was cut.
pub(super) fn shorten(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.truncate(out.trim_end().len());
    out.push('\u{2026}');
    out
}

/// What to tell somebody whose recording stopped because the call did.
pub(super) fn call_ended_text(title: &str, app_name: Option<&str>) -> NoticeText {
    NoticeText {
        summary: "Call ended \u{2014} writing your notes".to_string(),
        body: format!(
            "Recording of {title} stopped when {} let go of the microphone.",
            app_name.unwrap_or("the call")
        ),
        actions: Vec::new(),
    }
}

/// What to tell somebody whose rejoined call went into the same note.
///
/// `sure` is a rejoin of the same calendar meeting, which goes into the same
/// note; otherwise the pipeline decides whether it was the same conversation.
pub(super) fn continuing_text(title: &str, sure: bool) -> NoticeText {
    let body = if sure {
        "You are back in the call; this goes into the same note."
    } else {
        "You are back in the call. If it is the same conversation these notes are joined to \
         the earlier ones; if not, they are a note of their own."
    };
    NoticeText {
        summary: format!("Continuing notes for {title}"),
        body: body.to_string(),
        actions: vec![("stop", "Stop recording")],
    }
}

/// What to tell somebody whose call changed hands -- another call began as
/// the last one ended, and notes go on without asking.
pub(super) fn following_text() -> NoticeText {
    NoticeText {
        summary: "Still taking notes".to_string(),
        body: "A new call has started, so these are fresh notes. If it turns out to be the \
               same conversation as before, they are joined to the earlier ones."
            .to_string(),
        actions: vec![("stop", "Stop recording")],
    }
}

/// What to tell somebody whose recording moved on to the next meeting.
pub(super) fn rollover_text(from: &str, to: &str) -> NoticeText {
    NoticeText {
        summary: format!("Taking notes for {to}"),
        body: format!("Notes from {from} are being written. Now taking notes for {to}."),
        actions: vec![("stop", "Stop recording")],
    }
}

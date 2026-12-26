//! The contract with the page: the events it listens for and the cards it
//! draws. Mirrored field for field in `ui/src/panel/panel.ts`.

use serde::{Deserialize, Serialize};

/// Tauri event: the whole stack, on every change. Payload: `Vec<Panel>`. The
/// panel window listens, and nothing else.
pub const STATE_EVENT: &str = "jatayu://panel/state";

/// Tauri event: how loud the microphone is for one card. Payload:
/// [`PanelLevel`].
pub const LEVEL_EVENT: &str = "jatayu://panel/level";

/// Tauri event: the theme the main window is showing, resolved (`"dusk"`,
/// never `"system"`), so the panel -- which may be another process with no
/// storage of its own -- is drawn in it. Payload: `Option<String>`.
pub const THEME_EVENT: &str = "jatayu://panel/theme";

/// The most cards drawn at once. Older ones beyond it wait, still in the
/// stack, until one above them goes.
pub const MAX_SHOWN: usize = 3;

/// What the close button every card wears in its head sends ([`on_action`]):
/// the person wants the card gone without doing anything else with it. Each
/// owner says what that means for its card, and takes it down -- a question
/// left unanswered (a no), a meeting offer let go ("Not now"), new mail
/// closed without handing its notification on, the action items left as
/// proposals, the talk key's conversation ended, voice typing cancelled, and
/// a recording's card put away while the recording goes on.
pub const DISMISS: &str = "dismiss";

// ---- the contract with the page ------------------------------------------------
//
// Everything below is mirrored field for field in `ui/src/panel/panel.ts`.
// Every type is camelCase on the wire; an optional field is absent, never
// null; a list that is empty is absent.

/// Which part of the shell a card belongs to, and so who hears its buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Owner {
    /// A meeting about to start, its brief -- [`crate::offers`].
    Meeting,
    /// Voice typing into another application -- [`crate::voicetyping`].
    VoiceTyping,
    /// A conversation started from the talk key -- [`crate::talk`].
    Talk,
    /// New mail and invitations, answered on the card -- [`crate::mailcard`].
    Mail,
    /// A meeting's notes written, and the action items found in them --
    /// [`crate::notescard`].
    Notes,
    /// A meeting being recorded: your own notes, questions about what has
    /// been said -- [`crate::recordcard`].
    Recording,
    /// The assistant needs a yes, a no or an answer -- [`crate::askcard`].
    Ask,
}

/// What a card is about: its mark (the app symbol beside the kicker) and its
/// accent colour (that app's `--app-*`). Independent of [`Owner`]: mail's
/// owner draws both [`Kind::Mail`] and [`Kind::Invite`] cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Notice,
    /// A meeting about to start, or one being recorded: the calendar's.
    Meeting,
    /// A message: mail's.
    Mail,
    /// An invitation to answer: the calendar's.
    Invite,
    /// Notes written, action items: notes'.
    Notes,
    /// The assistant talking or asking: the assistant's.
    Assistant,
    /// Voice typing: the assistant's, with a microphone.
    VoiceTyping,
}

/// What a card is doing, for its accent colour and the mark beside its
/// kicker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tone {
    #[default]
    Neutral,
    /// Hearing the person: the microphone is open.
    Listening,
    /// Working something out.
    Working,
    /// Done, and fine.
    Success,
    /// Needs the person: a question, a countdown.
    Attention,
    /// Something went wrong.
    Trouble,
}

/// One card. Sent whole, in [`STATE_EVENT`]'s stack, on every change.
///
/// The head (kicker, title, count, body) is always drawn the same way; what is
/// under it is a list of [`Block`]s, each a structured thing drawn as itself --
/// an event as an event, a task as a task, who said what as a conversation --
/// rather than as lines of text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Panel {
    /// Which card this is: `event:{calendarId}:{uid}` for a meeting offer,
    /// `mail:{messageId}`, `notes:{recordingId}`, `recording:{id}`,
    /// `ask:{questionId}`, `voice-typing`, `talk`. Showing a card with the same
    /// id replaces it.
    pub id: String,
    pub owner: Owner,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub tone: Tone,
    /// The small line above the title: "Meeting · in 5 min", "New mail".
    /// Written as a sentence; the renderer decides its case.
    pub kicker: String,
    pub title: String,
    /// A large number beside the title: the countdown's "12s".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<String>,
    /// A line under the title: why something failed, which key ends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// What the card holds, top to bottom.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    /// Show a level meter in the head, fed by [`level`].
    #[serde(default)]
    pub meter: bool,
    /// The buttons along the foot, in order of importance: the primary one --
    /// at most one is -- first. Renderers draw them with the primary one
    /// rightmost ([`drawn_order`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    /// Something is under way that the card is waiting on: a spinner, and the
    /// buttons stay pressable.
    #[serde(default)]
    pub busy: bool,
    /// The card goes by itself after a while, unless the person is reading it
    /// (the pointer on it, or typing in it, holds it: [`hold`]). The hub keeps
    /// the time; see [`Expiry`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<Expiry>,
}

/// When a card goes by itself.
///
/// The owner sets `after_ms` and `action`. The hub counts from when the card
/// (or this expiry) was first drawn -- one of the first [`MAX_SHOWN`] -- and
/// stops counting while the card is held or waits under "+N more",
/// and when the time is up tells the owner `action` through [`on_action`] and
/// then takes the card down if the owner has not. `remaining_ms` and `held`
/// are the hub's, filled in on the copy sent to the renderer so it can draw
/// the time draining; what an owner puts there is ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Expiry {
    pub after_ms: u64,
    pub action: String,
    #[serde(default)]
    pub remaining_ms: u64,
    #[serde(default)]
    pub held: bool,
}

/// One structured part of a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Block {
    /// What is happening right now: listening, thinking, speaking,
    /// recording -- and the tool at work, with its mark.
    Activity {
        mode: Mode,
        /// Said instead of the mode's own word: "Working out what you said…".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool: Option<ToolUse>,
    },
    /// Who said what, in turn: the person on one side, the assistant on the
    /// other, never run together.
    Conversation { turns: Vec<Turn> },
    /// A calendar event.
    Event(EventCard),
    /// A mail message.
    Mail(MailCard),
    /// People: who is coming, and who they are.
    People {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        heading: Option<String>,
        people: Vec<Person>,
        /// Under "More" until the card is opened.
        #[serde(default)]
        folded: bool,
    },
    /// A task.
    Task(TaskCard),
    /// A note.
    Note(NoteCard),
    /// A paragraph, perhaps headed: an agenda, a description, a summary.
    Text {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        heading: Option<String>,
        text: String,
        #[serde(default)]
        folded: bool,
    },
    /// Text shown whole and exactly, in a well: what is about to be typed or
    /// copied, the thing a question is about.
    Quote {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        text: String,
    },
    /// A titled list.
    List(Section),
    /// Things to take or leave one by one: a meeting's action items. A press
    /// sends `accept:{id}` or `reject:{id}`.
    Proposals {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        heading: Option<String>,
        items: Vec<Proposal>,
    },
    /// A meeting's next steps that were not suggested as tasks, folded to a
    /// line. A press sends `make:{id}`; `openTask:{taskId}` opens the last
    /// one made.
    LeftOut {
        items: Vec<LeftOut>,
        /// The task just made from one of them, which the card says.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        added: Option<String>,
    },
    /// Who spoke how much in a meeting, and how loud: a bar each.
    Voices {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        heading: Option<String>,
        voices: Vec<VoiceShare>,
    },
    /// Answers to pick from, one press each: a question's choices.
    Choices {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prompt: Option<String>,
        choices: Vec<Action>,
    },
    /// A box to type in: a quick reply, a note, a question. Typing in it takes
    /// the keyboard (the window asks for it then and gives it back after).
    Input(Input),
    /// A running clock, counted by the renderer from `since_ms` (Unix ms), so
    /// it ticks without the stack being sent every second.
    Clock {
        since_ms: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
}

/// What an [`Block::Activity`] is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Idle,
    Starting,
    /// The microphone is open, waiting for words.
    Listening,
    /// Words are coming.
    Hearing,
    Thinking,
    /// A tool is at work.
    Working,
    Speaking,
    /// What is said is typed where the person was typing.
    Dictating,
    Muted,
    /// Waiting for the person: a yes or no, an answer.
    Waiting,
    /// A meeting is being recorded.
    Recording,
    Sending,
    Done,
    Failed,
}

/// A tool at work, as a card shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolUse {
    /// The tool's own name: `search_mail`.
    pub name: String,
    /// What it is doing, in words: "Searching your mail…".
    pub label: String,
    /// Which mark it gets.
    #[serde(default)]
    pub icon: ToolIcon,
}

/// The mark a tool gets: what it touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolIcon {
    #[default]
    Generic,
    Mail,
    Calendar,
    Tasks,
    Notes,
    Journal,
    Web,
    Files,
    Image,
    Typing,
    Memory,
    Money,
    Health,
    News,
}

/// One turn of a [`Block::Conversation`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub who: Speaker,
    /// The name shown over it: the assistant's own name. The renderer says
    /// "You" for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub text: String,
    /// Still coming: still being heard, or still being written. A caret.
    #[serde(default)]
    pub pending: bool,
}

/// Who said a [`Turn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Speaker {
    /// The person, to the assistant.
    You,
    /// The assistant.
    Assistant,
    /// What voice typing heard, which is going elsewhere.
    Heard,
    /// What has been typed where the person was typing.
    Typed,
}

/// A calendar event, as a card shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventCard {
    pub title: String,
    /// "10:00–10:30", or "All day".
    pub when: String,
    /// "Today", "Tomorrow", "Thu 27 Nov".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// The service a join link is for: "Zoom", "Google Meet".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<String>,
    /// The calendar it is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<String>,
    /// Who is coming, as faces in a row; a [`Block::People`] says who they
    /// are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<Person>,
    /// The person's own answer to it, where it is an invitation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rsvp: Option<Rsvp>,
}

/// Somebody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// Who they are, in a line: "Design lead at Acme".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Their answer to the invitation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Rsvp>,
    #[serde(default)]
    pub organizer: bool,
    /// The person themself.
    #[serde(default)]
    pub you: bool,
}

/// An answer to an invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rsvp {
    Accepted,
    Tentative,
    Declined,
    NeedsAction,
}

/// A mail message, as a card shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailCard {
    pub from: Person,
    pub subject: String,
    /// The first words of it, until the body itself can be drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    /// The stored message, so the card can draw the body as Mail does --
    /// the sanitised HTML -- rather than only those first words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    /// "2:14 pm".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub received: Option<String>,
    /// Which of the person's addresses it came to, where they have several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default)]
    pub attachments: u32,
}

/// A task, as a card shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskCard {
    pub title: String,
    /// A quieter line: the project, who it is with, "Added to your tasks".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// "Fri", "Tomorrow".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default)]
    pub done: bool,
    /// A box to tick, sending this action. None draws no box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

/// A note, as a card shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteCard {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// One person in a [`Block::Voices`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceShare {
    pub name: String,
    #[serde(default)]
    pub you: bool,
    /// Their share of the words, in whole per cent.
    pub percent: u8,
    /// How loud they were: "\u{2212}24 dB".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    /// What that comes to, in a word or two: "steady", "3 dB louder than
    /// usual".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// How fast they spoke: "142 wpm".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<String>,
}

/// One step in a [`Block::LeftOut`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub id: String,
    /// The step as the notes put it.
    pub words: String,
    /// Why it was left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// One thing to take or leave in a [`Block::Proposals`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    pub title: String,
    /// Who it is for, where it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default)]
    pub state: Decision,
}

/// Where a [`Proposal`] stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    #[default]
    Pending,
    Accepted,
    Rejected,
}

/// A box to type in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    /// The action a submit sends, with the text, when there are no
    /// [`Input::modes`].
    pub id: String,
    pub placeholder: String,
    /// The submit button's word: "Send", "Add", "Ask".
    pub submit: String,
    #[serde(default)]
    pub multiline: bool,
    /// Ready-made texts: a press puts one in the box, to send or change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<Suggestion>,
    /// Ways to use the box, one at a time -- "Note" or "Ask" -- picked above
    /// it; a submit sends the picked mode's id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<InputMode>,
    /// Kept out of the way until wanted: drawn as a button for each mode
    /// (or one for the box) along the card's foot, and opened, with the
    /// keyboard in it, by a press on one. It stays open while it has words,
    /// the keyboard, an error or is busy, and folds away again after. For a
    /// card that is mostly looked at -- a recording -- rather than typed in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tucked: bool,
    /// What was sent is being dealt with: the box waits.
    #[serde(default)]
    pub busy: bool,
    /// What went wrong with the last submit. The renderer puts the text back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A ready-made text for an [`Input`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// A few words on the chip: "Sounds good".
    pub label: String,
    /// What goes in the box.
    pub text: String,
}

/// One way to use an [`Input`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InputMode {
    pub id: String,
    pub label: String,
    pub placeholder: String,
    pub submit: String,
}

/// A titled list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub heading: String,
    pub items: Vec<Item>,
    /// Folded under "More" until the person opens the card: the long parts
    /// of a brief.
    #[serde(default)]
    pub folded: bool,
}

/// One entry in a [`Section`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub text: String,
    /// A second, quieter line: who somebody is, where a fact came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// A box to tick. Ticking it sends `check.action`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// The action [`on_action`] is told when the box is ticked.
    pub action: String,
    pub done: bool,
}

/// A button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    /// What [`on_action`] is told when it is pressed.
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub primary: bool,
    /// Drawn as a warning: delete, decline.
    #[serde(default)]
    pub danger: bool,
    /// A mark beside the label, from a fixed set the renderer knows:
    /// `reply`, `archive`, `read`, `open`, `close`, `check`, `x`, `copy`,
    /// `join`, `mic`, `micOff`, `stop`, `send`, `sparkle`, `later`,
    /// `noteNew`, `noteSplit`. One it does not know draws no mark. A live
    /// card (a recording under way) draws its buttons as the mark alone,
    /// the label as its tooltip, so each of its buttons wants one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Text the renderer puts on the clipboard itself when the button is
    /// pressed, before reporting it: on Wayland only a window that is pressed
    /// may set the clipboard, and that is the renderer's, not the shell's.
    /// [`on_action`] is told whether it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
}

impl Action {
    /// A plain button.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Action {
        Action {
            id: id.into(),
            label: label.into(),
            primary: false,
            danger: false,
            icon: None,
            copy: None,
        }
    }

    /// The button that goes ahead.
    pub fn primary(mut self) -> Action {
        self.primary = true;
        self
    }

    pub fn danger(mut self) -> Action {
        self.danger = true;
        self
    }

    pub fn icon(mut self, icon: &str) -> Action {
        self.icon = Some(icon.to_string());
        self
    }
}

impl Panel {
    /// A card with nothing but its head, for an owner to fill in.
    pub fn new(
        id: impl Into<String>,
        owner: Owner,
        kind: Kind,
        kicker: impl Into<String>,
        title: impl Into<String>,
    ) -> Panel {
        Panel {
            id: id.into(),
            owner,
            kind,
            tone: Tone::Neutral,
            kicker: kicker.into(),
            title: title.into(),
            count: None,
            body: None,
            blocks: Vec::new(),
            meter: false,
            actions: Vec::new(),
            busy: false,
            expires: None,
        }
    }
}

# Activity: one record of what happened, and what is expected of you

Status: final design, December 28 2026. Two hostile reviewers read two drafts and
rejected both; what that changed, and what was kept against their advice, is at
the end.

## What was asked

> Whenever anything happens and I get some notification, it's unclear what
> happened, what is expected. Some kind of a feed that I can go look up, serve as
> a record for all these things. … all of the activity that was performed either
> by the user or by the agent.

1. "Many times I get a vague notification on phone about 'You have a new
   notification.' and that's it. When I click on it, it takes me somewhere and I
   don't know what the notification is about."
2. Mainly for checking on Jatayu. Sometimes for a laptop left open: "I should be
   able to quickly check".
3. A permanent record, configurable.

## 1. Notifications that say something

"You have a new notification." is what the relay sends Apple in the clear, and
the phone's own code replaces it. Today the same sentence is also what a phone set
to hide words shows, and what iOS may leave standing when our replacement has an
empty body, which is what Mail, Health, Money, accounts and the assistant are
sent. So it is both a fault and undiagnosable.

- **No push has an empty body.** `Notice::lock_words()` in `jatayu-core` answers
  one phrase of ours, never the content's: "Needs your answer." when it asks, "New
  message." for mail, "Reminder." for a reminder, else "Open Jatayu to read
  this." The title already says who or what, as the careful setting promises;
  these add nothing to it that a lock screen should not say. `push_payload` always
  sets a body. What a phone schedules for itself has no notice, so the phone's
  `words()`, Swift's `reword()` and Kotlin's `Alarms` say "Open Jatayu to read
  this." where they said nothing.
- **Too long**: `fit` clips the title to 60 before it gives up the body.
- **Each cause reads differently**, so the next vague one is its own diagnosis:

  | Reads | Means |
  | --- | --- |
  | "Something new in Jatayu." | the phone is set to hide the words |
  | "Open Jatayu to see what this is." | it could not be opened (as now); also the web app's push that cannot be read, which said "Something from Jatayu" |
  | "You have a new notification." | iOS never ran our code, or the phone's app is older than this |

- `private` on a phone's reminder comes from the domain, not from whether there
  was more to say.
- Raisers that say nothing: "News from X", "{n} updates" and "While you were out"
  get a body that says from where; "{n} more things about your subscriptions" →
  "{n} more changes to your subscriptions"; "What I changed" → "What Jatayu
  learned"; "{kind} is ready" names what; a new event's body begins "New event ·"
  or "Invitation ·". Titles that are "who it is from" stay: the panel, email and
  calls read them.

## 2. The tap explains itself

A push and a desktop notification carry `&from=<notice id>` at the end of the
address they already have, when it stays under 500 characters and does not already
open Activity. The sink adds it for today's own notifications, which are most of
them. Older builds ignore it. macOS's own notifications cannot say which was
clicked, and gain nothing.

The page opens the thing as now, and a toast says why:

> **Rescheduled for you**
> Moved “Draft the Q1 plan” to Thursday. Nothing for you to do.  *Show in Activity*

It stays 8 seconds, or 20 when an answer is wanted, which stays in Activity. It is not shown when
the message or the event it is about is what opened: that explains itself. The
words come from the record by the notice's id (falling back to the log), and are
held until the vault is open, so a tap that starts the app is explained too. No
such row, no toast.

## 3. The page

Settings → Activity becomes a page of its own. A **bell** at the right of the top
bar, beside **?**, opens it, with an accent dot when something needs an answer or
is new. On a phone it is the first row of **More**, with the count, and More
carries the dot. The Assistant's dot, and "What Jatayu did" and "Needs you" in its
sidebar, go: the bell is the one place. It is a full view like Settings, not an
app: nothing to create, pin, color or switch off. `g` then `v`.

**Nothing people use today is lost**: the views are the old tabs, better joined.

| View | Is |
| --- | --- |
| **Recent** | Needs you (questions and suggestions, answered in place as today), Working now, then the record: what Jatayu did, in a chat, on its own or for a mail rule, what other AI tools did, and what you were told |
| **Notifications** | every notification, one a row |
| **Changes** | today's Changes, with Undo, and mail actions under it |
| **Background work** | today's What Jatayu did: next check, watches, research, routines, with Stop and Delete |
| **Security** | when Jatayu was used, and section 5's events |

```
Activity   Recent  Notifications  Changes  Background work  Security      ⋯

Needs you
  ?  Send this to Ana Costa?                                  Send   Don’t
  ✦  Task: Book the dentist                                         ✓  ✕
Working now
  ◌  Research: heat pumps · reading energy.gov

Today
  ▣  Nightly review: 3 changes to your schedule                    2:04 AM
     Moved “Draft the Q1 plan” to Thursday, and 2 more
  ✉  Dr. Rao, Ana Costa and 10 more                                1:10 AM
     12 notifications from Mail
  ♥  Dexcom stopped updating                                      12:40 AM
     Failed · Sign in to Dexcom again
```

- **Folding is drawing, never the record.** Next to each other and from the same
  chat, tool or source, three or more are one row that opens in place. Never one
  that failed, asks, is urgent, deletes or sends.
- **A row** has the app's symbol, the sentence, who and why, the time. Failed is
  red and says what to do.
- **Opened**, in the right-hand column (`DetailShell`), over the list on a phone:
  what happened; **For you to do**; each part with Open, and Undo while that change
  is kept (30 days, then "Can’t be undone after 30 days"); where you were told and
  when; Open chat.
- **Filter** (menu): by app, Failed. **Search** is the top bar's. Both look through
  2,000 rows at a time and say how far they got: "Searched back to September 14",
  *Search earlier*. Never "nothing found" for what was not looked at.
- **⋯**: Mark all as seen; How long it is kept (Settings).
- What marks a notification seen keeps today's rules word for word.
- **Addresses stay**: `/?settings=activity&part=…` and `/?notice=<id>` are in
  notifications already delivered and phones not yet updated. They open this page;
  `&part=row:<id>` opens a row, and an older build opens its old page for it.

## 4. The record

One table, `activity(id, at_us, kind, failed, data)`, schema 20. `kind` and
`failed` are in the clear beside the time, so a view reads only its own rows;
everything else is sealed under a pinned label.

```rust
pub struct Activity {
    pub id: ActivityId,
    pub at: Timestamp,             // when it happened, or began
    pub until: Option<Timestamp>,
    pub kind: ActivityKind,        // Notice | Work | Chat | Tool | MailRule | Use | Security
    pub by: String,                // "Nightly review", "Claude Code"
    pub device: String,            // its name then: a removed phone has none to look up
    pub app: String,               // the interface's section, "" for none
    pub text: String,
    pub detail: String,
    pub why: String,
    pub parts: Vec<ActivityPart>,  // at, until, text, app, record, change; at most 100
    pub more: u32,                 // parts past those
    pub outcome: ActivityOutcome,  // Done | Failed | Stopped
    pub weighty: bool,             // sends, deletes, or urgent: never folded
    pub about: Option<ActivityId>, // a notice about a night's work
    pub told: Vec<Told>, pub answer: String, pub asks: bool,
    pub source: String,            // a notice's source; what folding goes by
    pub run, job, conversation: Option<…>, pub opens: String,
}
```

- A `RecordKind` like a learning case: kept as things happen, left out of an
  export, never trashed or learned from. **`record_activity` never calls `wrote`**, so
  it cannot look like something a command changed; on a vault open read-only it
  does nothing; it logs a failure and never fails the act.
- **A notice, a run and a job lend it their own id**, so saving one again changes
  its row, and the import can stop and start. The time never moves.

| Kind | Written by | |
| --- | --- | --- |
| Notice | the router's save pass, beside the log, for notices changed since the last | so one recorded while locked is written after |
| Work | `Vault::save_run` and `Vault::save_job`, when what is saved is finished | parts are the run's `Change`s |
| Work | `Vault::record_change`, for a change with no run | |
| Chat | the end of a turn a person asked for (not a routine's or a job's) | one row a turn that wrote or sent; not the turn that brings a job's answer back |
| Tool | `run_tool` over MCP | one row a call that wrote or sent |
| MailRule | the callers that queue a batch (screening, tidying, skip-inbox) | senders and how many, never subjects; not "notice" or an answered invitation |

- **The words of a tool call** are `activity_line(tool, result)`, not the chat
  card's fragment: a past-tense sentence with the thing's name, no raw output. A
  test walks every tool that writes.
- A notice about a run or a job (`about`) is drawn on that row in Recent.
- **It keeps the names of what was deleted**, not contents: a record that forgets
  what was destroyed cannot answer the second question. Privacy's page and the
  dialog that empties Recently deleted say so.
- **Read by** the whole app (`Scope::All`) and Jatayu in a chat (`list_activity`,
  never another AI tool; it taints the turn as `list_changes` does, and is refused
  to a turn kept from any part of the app, since a row may be about any of them).
- **Cleared stays cleared**: a notice, run or job from before, saved again, does not
  bring its row back. What a run changed goes after 30 days; its row keeps it.
- **Locking** first saves what the router has not, so the last seconds are kept.
- **The first time**, notices, runs, jobs and changes still kept become rows: a
  sweep, a batch a pass, that stops at a lock and has a saved mark when done.

## 5. When Jatayu was used, and by which device

**One row a stretch of use on each device** (`Use`), ended by ten quiet minutes:
"Used on work-laptop, 2:10 – 2:25 PM". Opened, it is a timeline by the minute of
which apps were on screen, with any quiet of two minutes or more between them, and
what was done:

> 1:30 – 2:08  Notes
> *quiet for 2 minutes*
> 2:10 – 2:14  Mail · 2:14 – 2:25  Money
> 2:22  Deleted a note, “Trip to Kyoto”

So a stranger two minutes after you is on the timeline, though the row is one.

- **Which app**: `touch` gains an optional `app`. The interface sends it at once
  when the app on screen changes, and with its ordinary touches. A touch without
  one (hands-free voice keeping the key) is not use. The windows of one computer
  are one device, and so are the tabs of one browser. `Ctx` carries the device's
  name, which only the server's list of devices knows.
- **What was done**: a command says it on its own row, `records:`, one of
  `Deletes("a note", Note)`, `Saves("a note", Note)` or `Says("Exported your
  data")`. The name is read before the command runs, since afterwards a deleted
  thing has none; nothing there before means Added. Every `Destructive` command
  must have one or say `unrecorded: "why"`, and so must every one that sends, trashes
  or empties, whatever its effect; a test holds it. Reading, marking as
  read and starting a draft are not things done.
- Written when a part or an app is new, else once a minute.

**Security** (`note_security`), at the place each is decided, worked or
not: unlocked, and how; a wrong password; the password or recovery code changed; a
device or browser connected or removed; a key for another AI tool; sharing or web
access switched; auto-lock changed; an export; a backup's destination; an account,
a connection or an AI key added, changed or removed; mail access given to other AI
tools; Activity cleared or shortened. What happens while the vault is locked waits
in a small file beside `vault.json` (time, which kind, device; at most 64; its owner's
only, and never in a backup) and is written at the next unlock, so quitting does
not lose it.

**Said on the page**: "This shows ordinary use. It cannot tell who was at the
keyboard or what was only read inside an app, and somebody who knows how can copy
or change files on an unlocked computer without a trace. Lock the screen when you
step away."

## 6. Settings

Settings → Security, section **Activity**: **Keep activity** (Forever, 1 year, 90
days, 30 days; a shorter one asks first, as it cannot be undone) and **Clear
activity…** Each leaves a Security row, and clearing keeps the Security rows and
says so. A nightly sweep drops what is past. Neither goes to Recently deleted: a
record kept after being cleared would not have been cleared.

## 7. Building it

Slices, each compiled and tested before the next, each with its docs and help:
notifications and the tap; the record, its writers and the page; use, security and
settings. An unmerged branch also claims schema 20: whichever lands second
takes 21 with a step of its own, as a vault already at 20 is never stepped again,
and the next protocol number. `PROTOCOL` rises by one, `MIN_PROTOCOL` stays: an older
computer has no `list_activity`, and the page then says to update it and still
shows the other views.

## What the reviews changed

Cut from draft 1: a table of 472 commands; a row for each thing a person saves; a
two-second queue; hashed keys and redaction; a sixteenth app; a line drawn over
every page; passwords on settings; the claim that it cannot be cleaned up. From
draft 2: "written on the same thread" (the router never touches the vault);
one-place claims about runs and jobs that were false; names read after a delete;
card fragments as sentences; three places that had lost controls; decrypting years
to find failures; a toast that never left.

Kept against advice:

- **Recording what the person did.** It was asked for, and it answers the café.
- **Forever as the default.** Asked for.
- **No hash chain, no copy on the phone.** They would catch somebody with a
  database tool; the case is somebody at an open window. The page says so.
- **Not waiting to see the fault on a device before fixing §1.** Every cause now
  reads differently, which settles it at the next one.
- **No counter in the iPhone's extension** ("ran 7 of the last 10"): the sentence
  is the counter.

The last check, by both, approved it with changes, all taken: refused to a turn kept
from anything; held events written before they are forgotten; no toast without an
end; failed notices marked so; device names; mail sent and emptied by hand counted.

## Not in this

An item's own history. Undo for what was done in a chat. Alerts for unusual use.
Commands run from a terminal against the vault's own files.

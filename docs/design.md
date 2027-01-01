# How Jatayu is designed

This is the long-form design rationale that used to be the project's README.
It explains *why* things are the way they are -- the trade-offs behind the
storage, the encryption, the assistant and each app -- rather than how to
run them. For installing, self-hosting, building and contributing, see the
[README](../README.md); per-feature design notes are in [plans/](plans/).
Where an older note in `plans/` points at a section of "the README" (such as
"Leaving with your writing", "New events, and where they go", the encryption
section or "Letting another agent in"), that section is here now.

A private journal, a notebook, a todo app, a calendar, a library, a reader
for the sites and newsletters you follow, a place where they all add up, and an assistant that works while you are not looking —
for macOS, Linux and Windows. Rich text with photos and video, projects and
tasks on a list or a board, a calendar that knows where your week went, a
shelf for everything you mean to read and watch and cook, standing
work the assistant does on a schedule and leaves for you to read, storage on
this computer or on a Postgres server you choose, encryption you actually hold
the key to, and a door out of it: every app writes itself to Markdown,
iCalendar and CSV you can walk away with.

## Why this stack

The brief was: native, cross-platform, extensible to iOS and Android later,
fast, small, beautiful, and with excellent font rendering. That set of
constraints points fairly firmly at one answer.

**Rust core + [Tauri 2](https://tauri.app) shell + Svelte/TipTap interface.**

- **Font rendering.** Every platform's text stack — CoreText, DirectWrite,
  Pango/FreeType — is better than anything an app can ship, and it is what the
  OS has already tuned and cached. Tauri renders in the system webview, so
  text is rasterised by the platform itself. The *shapes* are ours, though:
  the app bundles two variable faces — [Inter](https://rsms.me/inter/) for the
  interface and [Source Sans 3](https://github.com/adobe-fonts/source-sans)
  for entry bodies — because "the system UI face" means San Francisco on one
  machine and whatever fontconfig picked on another, and a journal should not
  look like a different application depending on where it is opened. Nothing
  is fetched at runtime: the woff2 files are embedded in the binary and load
  from `'self'`, so the app still starts with no network.
- **Size and memory.** The webview is already resident on every target OS, so
  the binary is a Rust core plus a few hundred KB of interface, not a bundled
  browser. That is the difference between roughly 10 MB and roughly 150 MB.
- **Rich text.** A competent editor — selection models, input methods,
  undo across embedded media, spellcheck, accessibility — is years of work in
  a native toolkit. ProseMirror already solved it. This is the single largest
  reason not to reach for a pure-native GUI here.
- **Mobile later.** Tauri 2 targets iOS and Android from the same core. The
  shell is a *library* with a `run()` entry point precisely so that adding a
  mobile target is a new shell, not a rewrite.

The honest trade: the interface runs in a webview, so it is not "native
widgets". In exchange you get native *text*, a mature editor, and one
codebase. For a journal — an app that is essentially a text canvas — that is
the right side of the trade.

## Fourteen apps, one vault

A bar down the left edge switches between **Home**, **Mail**, **Calendar**,
**Tasks**, **Notes**, **Library**, **Feed**, **Money**, **Screen time**,
**Files**, **Health**, **Practice**, **Assistant** and **Journal** (`Ctrl/Cmd
J` cycles); right-clicking one of them offers what that app can start from a
standing stop — the same actions the tray offers, from the same registration.
They share a vault, a password and a lock; they share nothing else — except
that two of them are views over what the others already store. The calendar
draws the journal's and the Tasks app's records on one grid, and Home says
what all four amounted to. That is the whole point of both.

The order is the order of a day rather than the order they were built in, in two
groups with a short line between them. The first five are what a day is run
from, and are five so that they can be learnt: Home, the page you arrive at and
made of whatever cards its owner put on it, then mail, the calendar, tasks and
notes. The rest are the ones you go to with something in mind; the journal is
last because it is the one you go to on purpose, to write. `BAR_ORDER` in
`lib/apps.ts` is the list, and `Ctrl/Cmd 1`–`9` count along it.

The bar sits outside the sidebar because it is not any one app's navigation:
everything to the right of it changes completely when one is pressed, and it
does not. The apps were a segmented control at the top of the sidebar while
there were two of them, which stopped working at four — the labels no longer
fitted on a row, and a control that wraps to two rows of two reads as a set
of filters over the list below it. **Settings** and **Lock** are at the foot
of the bar, under a rule, for the same reason: they belong to the vault
rather than to whichever app is open.

Across the top of the window runs one strip with two things in it, both of
which belong to no app either. **The bar** in the middle searches whatever app
is open and does anything the application can do — see [The bar at the
top](#the-bar-at-the-top). It replaced a search field per app, five of them
in five shapes and places, and the command palette's dialog. **The fold
button** at its left hides the open app's sidebar (`Ctrl/Cmd \`), per app and
remembered: folding the mail app's folders says nothing about the notes app's
list of notes. A folded sidebar is one gesture away — rest the pointer on the
window's left edge, beside the app bar, or on the fold button, and it is drawn
over the app for a quick choice and goes again when the pointer leaves. Over
rather than beside, so the list you were reading does not move under you. In a
window under 1040 pixels wide it is folded without being asked, and one unfolded
there is only so until the window is wide again.

Settings is a page drawn where an app would be, with its own list of pages
down the side in groups: the app itself, You, AI, Apps, and Security & data. A
box above the list finds any setting by the words somebody would use for it. On
a phone the list comes first and a page opens over it. Where a new setting
goes, and how each kind is drawn and worded, is
[plans/settings.md](plans/settings.md).

**About you** is where the assistant learns whose vault this is (see [Who it
works for](#who-it-works-for)) and where the **areas** are defined. **Import &
export** is where the vault is written out as files anything can read and read
back again — see [leaving with your writing](#leaving-with-your-writing).

The **Assistant** app is the conversation: the whole window, one long thread
that carries on from wherever it was left, with the earlier ones down the
sidebar. See [Talking to it](#talking-to-it).

The same conversation follows you into every other app as **Ask**, at the end of
the bar at the top, because that is what it acts on there: the task you can see,
the entry you are writing. It was a round button in the bottom right-hand corner,
where it lay on the last row of every list and on the footers of forms; a phone,
whose lists run under a floating bar anyway, still has it there. It opens a rail beside that app rather
than replacing it, and the rail can be dragged wider — a table or a fenced
block of configuration in a 340px column is a column of wrapped fragments. It
is the same thread as the page, not a second assistant, so a question started
in one is finished in the other. Every message from the rail carries what is
on screen — the open email, the selected task, the week on the grid — so
"draft a reply turning this down" knows which email; a line over the message
box says what is going along, and a click leaves it out of one message. See
[What it can see](#what-it-can-see).

Its standing work — routines, what they did, what it remembers, what it left
for you to decide — is in Settings, under Assistant, and in [Activity](#activity).
Those are things set up once and looked over now and then; they were
the Assistant app's four panes, and the one thing nobody could do in an app
called Assistant was talk to it. See [An assistant that keeps its own
appointments](#an-assistant-that-keeps-its-own-appointments).

The Tasks app has projects, tasks and subtasks — a subtask is just a task with
a parent, so the two levels the interface offers are a UI decision rather
than a schema. Everything carries a title, description, due date and time,
start date, priority, effort estimate and tags. There is a **list** view,
grouped by due date, status, priority or **goal**, and a **kanban board** whose
columns are the six task statuses. Tags go on projects, tasks and blocks of
time alike; a *purpose* goes on all three too, which is what Home
counts — see [areas and goals](#areas-goals-and-where-the-week-went).

Capture is the part that had to be fast, so adding a task is one line and one
Enter, and the line carries its own fields:

```
Book the flights #travel !high ~1h30 @fri @16:30
└── title ──────┘ └tag─┘ └prio┘ └est┘ └── when ──┘
```

`@` takes `today`, `tomorrow`, a weekday, `3d`/`2w`, `2026-09-12`, or a clock
time. Anything not understood is left in the title rather than silently
dropped. The field clears and keeps focus, and submissions queue rather than
being ignored, so twelve tasks cost twelve lines and twelve Enters.

### Where the time went

A task does not have a "scheduled at" field. It has any number of **time
blocks** pointing at it, each either *planned* or *actual*:

```
Project ──┬── Task ──┬── Task (subtask)
          │          │
          └──────────┴── TimeBlock   planned while ahead, actual once it ends
```

Which one is decided by the clock, not by you: a block whose end has passed
is time spent, and goals, Home and a task's logged time add those up.
The vault settles it on every save and once a minute after
(`Vault::settle_blocks`). The one exception is a plan that overlaps a record
of the same thing — a clock's time, say — which stays uncounted so the
hour is not counted twice. A block can also point at a project, or at nothing
(a dentist appointment), which is the shape a calendar needs.

## The first run

`ui/src/components/onboarding/` takes somebody new from nothing to a page
about their own day, in about ten minutes. It is its own set of screens, drawn
in one frame (`Stage.svelte`): a mark, a title, a line, the choice, and a bar
with Back, the quiet way past, and one filled button. Nothing from Settings is
drawn inside it.

**Order**: password, recovery code, name and town, apps, mail and calendar, AI
provider, using this computer, morning brief, what matters now. Mail comes before the provider so
that the question "may Jatayu work with this mail?" can be asked with both names
in it: whose mail, and who it is sent to. Every step after the recovery code can
be passed over, closing the app resumes where it stopped (`setup` in the vault
keeps what was done and skipped), and Settings → General → **Set up again** goes
through it once more without taking anything away: every step starts from what
is already set.

**Nothing is asked that is already known.** The name starts from the saved
profile, else from the computer's account (`jatayu_os::account`: the full name
on Linux, macOS and Windows, never the login name or an installer's placeholder;
a phone does not say). On a phone the name, town and
address fields carry the `autocomplete` words that let the keyboard offer the
person's own contact card. The town is guessed from the time zone, and it and
the zone are kept even when that screen is passed over, since Weather needs a
place. The locale gives the rest (`ui/src/lib/locale.ts`): the language to
reply in when it isn't English, the working days ticked in the interview, and
Money's currency while no account says one. Each is shown as a value to change,
and none is written over something already chosen. Ticked days passed over
with **Skip** are not taken as an answer.

**An address, not a provider.** `lib/accounts/new-account.ts` works out who
runs a mailbox from its domain, asks when the domain does not say, and gives
that provider's way of making an app password. `Mailbox` (`mailbox.svelte.ts`)
is the whole of connecting one, and Settings → Accounts uses it too. A Google
or Microsoft password opens mail and not calendars, which
`Account::has_calendars` knows, so neither is promised: a Google calendar is
added by its private address, to read.

Both servers are asked before anything is promised: `check_receiving` signs in
to the one mail comes from and closes, and the sending one answers the check it
always did. The sentence on a refusal names the server that refused. An attempt
that fails takes its account away with it, so trying again never leaves two.

**Connecting grants nothing.** The account is saved with no access for the
assistant and none for other AI tools. A yes on the consent screen turns on
reading, sorting, summaries and writing help for the provider named there, and
never sending. Drafting ahead of time stays a switch of its own.

**One provider for every kind of work it can do** (`lib/models/connect.ts`),
and the assistant is on from then. Choosing another one starts from the
settings from before the first, or the first would keep whatever the second
can't do; and only once the new one has answered, so a mistyped key leaves
things as they were.

**Using the computer is asked, not assumed.** Opening apps, links and files,
and seeing the screen and using the mouse and keyboard, are off until somebody
turns them on. With a provider connected, the desktop app on a vault of its own
asks, with two boxes left unticked (`ComputerStep`). A vault on another
computer is asked about on the computer it would use: connecting has a box, the
connection's row changes it, and the answer is kept and enforced there
(`Connection::lends_desk`), whatever the server believes. The panel, a timer
ringing and Jatayu's own window work either way.

**Get more from Jatayu**, on Home, holds what was passed over and a few things
for the first week, each only while it would do something (`more.ts`). It goes
when it is empty or put away.

The last screen offers the video "Your first day" over its three suggestions. It
plays over that screen, and never by itself.

## Help

The **?** at the top right, F1, and ⌘? or Ctrl+Shift+? open help on the page for
whatever is on screen, before the vault is open too. On a phone it is in More.

The pages are Markdown in `ui/src/help/`, one an app and one for each thing that
crosses them. A few lines at the head of each say which app and which pages of
Settings it is for, what it is related to, and what people call it that the page
does not. `lib/help/` finds, searches and draws them.

**The assistant reads the same files.** They are compiled into
`jatayu-assistant` and `search_help` searches them, so "how do I snooze this?"
is answered from what the page says a button does, and not from what software
like this usually has. The ranking is written once in each language and has to
stay the same in both. The text is ours, so reading it arms no taint.

**A page can have a video on it.** They are about two minutes each, one for an
app or a skill, and the same ones are on the website's Learn page.
`lib/help/videos.json` lists them, with the pages each belongs on; it is written
by `launch/video/scripts/lessons.mjs data` from the videos themselves, and
`search_help` reads it too, so Jatayu can offer one. They are streamed from
getjatayu.app and none comes with the app. Until somebody presses Play nothing
is asked for: the card is drawn from the app's own symbol and color, where a
still would have been a request. The two window policies (`tauri.conf.json`,
`web/routes.rs`) let sound and pictures come from that one site, and a test
holds them to it. See `docs/plans/videos.md`.

`privacy.md` has the list of what leaves the computer, grouped by kind: what is
sent, when, to whom and how to stop it. Anything that sends something
somewhere new adds its row there, and the website's privacy policy
(`site/privacy/`) changes with it when the new thing is of a kind it does not
name.

## The calendar

Day, week and month, with three things drawn on the same grid and told apart
by weight rather than by colour — colour is already spoken for, it says which
project or which calendar something belongs to.

```
  block           a light fill, a bar     your own time, past or ahead
  event           the same, lighter       somebody else's calendar
  task            a ring and its name     due that day, not booked
```

A block looks the same before and after it happens, the way an event does in
every other calendar; there is no plan/record toggle. See "Where the time
went" for how a block becomes time spent.

Where several things share an hour they overlap a little rather than each
taking a thin column: the longer one is behind, and the shorter one stands on
it, set in, with its own name still readable (`week-layout.ts`).

Scheduling is dragging. **To schedule**, in the title row, says how many open
tasks have nothing booked against them and opens them as a list on the right;
it starts closed, since a week is mostly read. The list stands beside the days at
any width, as each of them has to be there to drop on; an event opened in a
narrow window lies over them. Drag one onto Tuesday afternoon
and it becomes a planned
block pointing at that task, as long as its estimate — and drops off the list,
because a plan you have already made is not a thing to be nagged about. Drag
blocks to move them, drag their bottom edge to resize, drag on empty grid to
make an event out of nothing; in the month, drag a block onto another day.
Everything snaps to a quarter hour. (Dragging
is the better gesture, so Enter on a task in the list finds it the first free
slot instead — a feature only a mouse can reach is one half the people using
it do not have.)

**Where the day actually went.** The list's top strip answers "what am I
doing right now", and once something is running, so does the line under the
page's title: it offers whatever you planned for this minute, or the
meeting that is on, or a line you type, and starting it runs a clock. That
clock is a [session](#sessions-step-by-step) with one step, kept in the vault,
so one started on the computer is there on the phone, and it is never ended
for you. **Stop** writes an *actual* block for the time it ran. It used to be
kept in one browser's storage; a clock left running by that version is booked
once and forgotten.

The calendar also knows about the journal: a day you wrote something on
carries a small mark, in the week header and in the month cell.

### New events, and where they go

A new event goes to **the default calendar**. Out of the box that is this
computer: the event is a planned block of your own time, exactly as above.
Choose one of an account's calendars instead — *New events go to* at the
foot of the calendar list, or *Use for new events* on a calendar's own menu
— and from then on a click or a drag on empty grid opens an event for that
calendar, the command bar's **Book:** row puts the sentence there, and the
assistant's `create_event` does too. Each of them can still name another
calendar for one event. The choice is kept in the vault, not the window, so
the assistant, the command bar and every open window agree on it.

An event on an account's calendar has what an invitation needs:

- **A repeat** — every day, every weekday, every week on the days you pick,
  every month on a date or on "the second Tuesday", every year — ending
  never, on a day, or after a number of times. Google and CalDAV are sent an
  `RRULE`, Graph its own `patternedRecurrence`, and the server expands the
  series, which comes back through the calendar's sync like anything else.
- **Guests**, added and removed by address. The server invites them — Google
  and Microsoft by their own mail, iCloud and Fastmail by CalDAV scheduling
  — and tells them when the event moves or is cancelled.
- **A description** and a location, as plain text.

Changing an event reads it fresh from its server first — the whole
description, every guest by address, the series' rule — rather than
trusting what the last sync left, so a change made on a phone in the
meantime is not quietly undone. A repeating event asks whether a change
means this occurrence or the whole series, and an event somebody else
organised says it is theirs to change.

Moving one is the same drag as moving a block: pick it up and put it down at
another time or on another day, or drag its bottom edge to change its
length. A meeting at 10:05 moves by quarter hours from where it was, to 10:20
or 11:05, so one put back where it began has not moved. In the month, and in
the all-day band over the week, drag it onto another day and it keeps its
time. It is drawn where it was dropped straight away, faded until its server
has the change, and goes back if the server refuses. A plain move of an event
with nobody else on it asks nothing. A repeating one asks whether you mean
this one or all of them — all of them shift by the same amount, so a weekly
Tuesday dragged to Thursday becomes a weekly Thursday; a repeat that cannot
follow to another day (Monday and Wednesday, one with an ending) offers only
this one — and one with guests says they are about to be told before
anything is sent. Somebody else's meeting is not offered to drag at all,
because the sync records whose each event is. With its editor open, a drag
changes the times in the editor instead, for Save to write.

A repeat on this computer is written out as one block per occurrence, two
years ahead — the same reach an account calendar's sync has — so the grid
and the reports stay date-range scans with no recurrence engine near them.
Each block is still yours to move or delete on its own; *Apply changes to
following* rewrites the rest of the series from the block you are on, and
deleting one asks whether you mean it, the rest from there, or all of them.
Guests need a server to invite them, so an event on this computer has none.

### Other people's calendars

Google, Outlook and Apple all publish a calendar as an
[iCalendar](https://www.rfc-editor.org/rfc/rfc5545) feed at a secret URL, and
all three let you revoke that URL without touching the account. Paste one in
and its events appear on the grid, read-only, in a colour you choose. A
`.ics` file can be imported instead, and any other publisher of a feed works
the same way — a team calendar, a fixture list, your country's public
holidays.

Subscriptions rather than accounts, by default. There is no OAuth client
registered with a vendor, no redirect server, no token to refresh and no
scope that could grow later — which is the only arrangement that keeps
working for an application that is a binary you built yourself rather than a
product with a client id. The honest trade: **a feed is one way.** Nothing
you do here reaches it; for a calendar you can add events to, sign in to its
account instead.

### The calendars already on a phone

An iPhone or an Android phone has its owner's calendars before Jatayu is
installed, so the app reads those rather than ask for an address and a password
again. Setup and **Add a calendar** offer them first on a phone (so do *On this
phone*, after pairing and under Settings → Accounts): one question from the
system, then
a list with all of them checked but birthdays and any already in Jatayu. Each
chosen one is a `Calendar` whose origin is
`Device`, read-only like a feed, and never fetched from here: the phone sends
it on a sync when something on it changed, a year back and two forward, with
the repeats worked out by the phone. It works the same for a phone that keeps
the vault and for one paired with a computer, except that a paired Android
phone sends only while the app runs. When an account that signs in
later brings a calendar of the same name, the phone's copy is taken away.
See `docs/plans/iphone-calendars.md`.

### Calendars that sign in

A calendar can also come from an [account](#accounts) instead of a feed —
the same record mail uses, with calendar switched on for it. That buys two
things a feed cannot: a token revoked from the provider's own settings
rather than a secret URL that has to be regenerated, and a calendar that
can be written to. Google's and CalDAV's sync also asks only for what changed
since last time rather than downloading the whole calendar again.

Where that sync goes depends on who is asking. Google's calendars come
through the Calendar API rather than through CalDAV, even though Google
publishes a CalDAV endpoint of its own (`apidata.googleusercontent.com`) —
the REST API is the stabler of the two, and this application already has a
client for it. Microsoft's come through Graph's `calendarView`, the whole
synced window each time and compared with what was there, with `Prefer:
outlook.timezone="UTC"` so every time arrives as a plain instant. What is
stored is what happens on a day: one-off events and the occurrences of a
series, never the series master, so changing or deleting one of them touches
that one alone. iCloud, Fastmail, Yahoo and a self-hosted server all
speak CalDAV instead, over `libdav`: discovered the way RFC 6764 describes —
a principal URL, then a calendar-home-set, then the calendars inside it —
and kept current with an etag diff or, where the server advertises it, the
RFC 6578 `sync-collection` REPORT this application writes by hand, because
`libdav` does not implement that one request.

Unlike a feed, these can be written to — see [New events, and where they
go](#new-events-and-where-they-go) — but never by editing the copy here. A
change goes to the server, and once the server has said yes the calendar's
own sync brings it back, exactly as it would bring back one made on a phone:
one way into the vault for every change, whoever made it, which is what
keeps the sync's tokens, etags and ids honest. Google is written with
`events.insert` and `patch` (`sendUpdates=all`, so guests hear), Graph with
`/me/events`, and CalDAV with a `PUT` guarded by the resource's etag, so an
event changed on the server since the last sync is refused rather than
overwritten. A calendar its server says this account cannot change —
somebody else's, shared to read; a holidays calendar — is marked read-only
and never offered for a new event. An account signed in before events could
be written holds a read-only grant, and asks to be signed in again, once,
for the wider one: `calendar.events` beside `calendar.readonly` for Google,
`Calendars.ReadWrite` for Microsoft — still not the all-powerful `calendar`
scope, which could delete or reshare a whole calendar.

Recurrence is still expanded once, at sync, but through a different reader
than a plain feed's —
`calcard`'s own engine, because CalDAV hands back `RRULE`-bearing
resources one at a time rather than one static document, and a second,
hand-rolled expander for that shape would be the DST-boundary risk the
[three-model section](#three-models-one-for-each-size-of-work) warns
about elsewhere, just doubled. An invitation that arrives in **mail** —
accept, tentative, decline — sends its reply as an ordinary email back to
whoever organised it, rather than through the calendar API: it works the
same for a calendar this application can write to and one it cannot.

Some care went into a feed's parts that are easy to get wrong:

- **Recurrence is expanded at sync time, not at draw time.** A weekly
  stand-up arrives as one `VEVENT` with an `RRULE` and is stored as one row
  per week within a window of a year back and two forward. That makes the
  grid a date-range index scan with no recurrence engine near the draw path,
  at the cost of some rows. `RECURRENCE-ID` overrides — the week the Tuesday
  stand-up moved to Wednesday — replace exactly the occurrence they name.
- **Time zones come from the system database, not from the feed.** A
  `VTIMEZONE` block is read for its `TZID` and its offset rules are ignored,
  because the machine's tz database knows about the rule change the feed was
  generated before. Windows zone names (`W. Europe Standard Time`) are
  mapped; a floating time is read in your own zone, which is what a floating
  time means.
- **Calendars refresh in the service, not a window.** One supervised task,
  running from unlock to lock whether or not the calendar has been opened,
  because the meeting notices and the tray read these events with no window
  at all. An account's calendars are asked what changed every 15 minutes; a
  feed, which sends everything each time, is fetched hourly. A calendar has to
  have been failing for an hour before a notification says so, since the first
  pass after a laptop wakes usually finds no wifi yet.
- **A failed refresh keeps what was already there.** A captive portal, an
  expired link, a 200 with an error page in it: all of them parse to zero
  events, and all of them would otherwise empty a working calendar. Anything
  that is not an iCalendar document is refused before it can replace one, and
  the reason is recorded beside the calendar rather than raised as a dialog —
  the same rule an account calendar's own sync follows when a provider
  answers with nothing usable.
- **The feed URL is a credential** and is sealed like everything else — never
  in a clear column, and never in an error message, which is a place error
  strings have a habit of ending up. An account calendar has no URL of its
  own to leak: its credential is the account's, sealed once in
  `record_secrets` and never repeated per calendar.

The network. This application has no telemetry, no crash reporter and no
analytics. The desktop app asks GitHub once a day whether there is a newer
release, which can be turned off ([updates](plans/updates.md)). Two features from the very first version open a
socket — refreshing a subscribed calendar, and looking up what a book is
called — and both do it through one client in `crates/jatayu-service-base/src/http.rs`,
so the timeout, the redirect limit and the size cap are decided once. Every
feature that has since joined that client — a calendar account's own sync,
a remote image, sending a call's speech to a transcriber you configured — is
decided by the same settings, and named below. `jatayu-core` still has no
async runtime, no TLS stack and no way to reach the network at all, which is
what keeps the difficult halves — RFC 5545, recurrence and zones on one
side, five reply formats and five rating scales on the other — testable
offline. The webview's own permissions are unchanged and remain none: its
content security policy allows no outbound connection, so neither a feed's
contents nor a search result can cause a request of their own.

Mail, account calendars and meeting notes open sockets of their own, and
every host any of them can reach is named here rather than left to a packet
capture to discover:

- **The account's own IMAP and SMTP servers** — whatever you configured or a
  preset filled in — over TLS, for the mail a mail-enabled account fetches
  and sends.
- **The OAuth authorisation and token endpoints of the provider you
  configured** — Google's, Microsoft's, or whatever a custom account's
  preset names — only while signing in and while a token is being renewed.
- **`www.googleapis.com`, for a Google account's calendar**, and
  **`graph.microsoft.com`, for a Microsoft one** — only once calendar is
  switched on for that account, never for mail alone. iCloud, Fastmail,
  Yahoo and a self-hosted server are reached at the host their own account
  names, over CalDAV.
- **An image host, only for a sender you have allowed or a message you asked
  to load images on this once** — fetched by the app's own protocol handler,
  never by the message, so the sender learns nothing from you opening it.
- **The model provider you configured, and only for mail features you have
  separately switched on** — categorising, summaries, auto-drafts and the
  assistant's own mail tools each stay off until you turn them on, per
  account, and each says so at the switch.
- **The speech model you chose in Settings → Models — OpenAI, Google, or a
  compatible server's base URL — and only while a call is being recorded for
  [meeting notes](#meetings).** What travels there is speech, cut from silence
  locally first, never a whole recording and never a voiceprint. Choosing "on
  this computer" instead sends nothing anywhere; a call is transcribed with
  nothing leaving the machine.
- **The pinned address a local speech model is downloaded from, only while
  you press Download.** Every byte is checked against a SHA-256 recorded in
  this application's own source before it is trusted, and nothing is
  fetched again once it is.

Nothing above is contacted unless the account, the calendar, or the feature
it belongs to is turned on — the same rule the two original sockets follow.

## Meetings

When a calendar event that looks like an online call starts — a join link
from Zoom, Google Meet, Teams, Webex, a Slack huddle or a dozen other hosts,
with at least one other attendee — the app asks *"Take notes for Design
sync?"*. Nothing is recorded until you say yes. That is the **Ask** mode,
and it is the default. **Always** records every detected call on the
calendars, or the areas, you choose, without asking, and still shows the
recording pill the whole time so it is never silent about it. **Off** never
offers at all. *"Never for this meeting"* turns the offer off for that
whole series, not just the occurrence that prompted it; *"Not now"* only
skips it for the rest of this session. A call that is not on the calendar
can be started the same way from the notes app.

**One computer records each meeting.** With **Always** on, every computer on the
vault is offered the same call, so each waits according to who is at it
(`jatayu_core::meeting::automatic_start_after`). A locked computer never starts
by itself. A computer that is the only one listening (only computers
allowed to record meetings count, not phones or browsers), or already on the call,
starts at once. Otherwise one in use waits a few seconds, one whose use cannot
be told waits longer, and one untouched for five minutes asks instead. The
first to begin claims the meeting (`begin_recording` with `claim`): a later
one is answered `taken` when that occurrence has a recording that is live or
has audio, and drops its offer without a word. "Recording" is announced only
once the microphone is open. Audio that has not reached the vault when a
recording ends stays in memory and is retried for up to twelve hours while the
app runs; only the person discards a recording. Windows has no watcher for
another application taking the microphone yet (`micwatch::SUPPORTED`), so the
switches that need one are not drawn there.

**Two tracks, from the moment recording starts.** The microphone is you.
Whatever the computer plays is everybody else, captured as its own track
rather than picked out of the microphone's echo of it — the cheapest
speaker identification there is, and for a one-to-one call the only kind
needed. Without headphones your own track ends up carrying the call too,
and the pill notices and says so the first time it does: *"Using speakers?
Headphones give cleaner notes."*

**Where the audio goes depends on what you choose, and nothing is chosen
for you.** The switch stays off until a speech model is chosen, on its own
card in **Settings → Models** — a platform setting rather than a meetings
one, so anything else that turns speech into text uses the same model and
key. Pick **on this computer** and a call never leaves the machine — a downloaded,
checksummed local model does the recognising, entirely offline. Pick
**OpenAI**, **Google**, or a compatible server's base URL (whisper.cpp's
`server`, Speaches, anything else that speaks OpenAI's transcription API)
and speech — never silence, cut out locally first — is uploaded in chunks
as the call happens. Either way, the audio is deleted the instant the note
is written; what stays is the transcript, with its timings, its speakers, how
loud each line was, and the few other things [kept from the
sound](#what-is-kept-from-the-sound).

**Who spoke, how fast and how loud.** The card that says the notes are ready
shows, under the action items, each person's share of the words, their pace
and their typical level while speaking, and the transcript shows the same on
each name. Pace is in words a minute of *voiced* time, so that a silence
inside a line does not slow anybody down: the middle of the lines of three
seconds or more, by length, and nothing at all with under thirty seconds of
them, or for text written without spaces between words. Where there is no
record of when there was a voice, it goes by the length of the lines instead,
for everybody in the meeting, so that the figures side by side were had one
way. The level is in dBFS, measured from the recording before it is deleted: 0
is the loudest a recording can hold, and it is not a sound level in a room.
Yours is set against your own other meetings on the same microphone (the
newest ten, and at least three), never against the others on the call, who
were recorded separately and at another gain. A room heard on one microphone,
where the voices were not told apart, shows none of this.

**Voices are optional, biometric, and never leave the vault.** Off by
default. Turned on, a voice heard on a call is matched against a
*voiceprint* — yours, from a 20-second recording made once in the Meetings
tab, and anyone else's you have since named — never uploaded, never shared
between vaults, and deletable one at a time or all at once. Deleting one also
takes the voice kept beside it in past meetings' transcripts (all of them,
when all are deleted, and switching matching off offers that); the names stay,
and backups made before still hold them. A voice nobody
recognises is labelled "Unknown 1" and shown as a chip reading *"Who is
this?"*: pick an attendee or type a name, and every occurrence of that
label in the note is relabelled with it, with the option to rewrite the
summary now that the name is known.

Recording is native — the webview is never given microphone access — which
is also why this is **desktop only**: there is nothing to record from a
browser tab or a headless `jatayu serve`, though a paired desktop client
records the same way the machine holding the vault does. **Linux** needs a
running PipeWire session for the call's own track (the microphone still
works without one, just not the other side of the call); **macOS** needs
14.6 or later, for its Core Audio process tap; **Windows** captures through
WASAPI loopback. Linux is the only one of the three tested against a real
call so far.

### What is kept from the sound

The audio is deleted once the notes are written, so what is not worked out or
written down by then can never be had. A transcript therefore keeps, for each
recording that went into it (`TranscriptPart`): when it began and ended and in
which time zone, whether its words are the finished ones, whether it was one
room, what recognised the speech, the call application, the computer, how many
people were invited, which recurring meeting it was, which microphone, and an
outline of where there was a voice on each track (`meeting/outline.rs`). The
outline is in frames of 20 ms against one noise floor for the whole recording,
stored as run lengths, a few thousand small numbers for an hour. It holds
times only, and no sound can be made from it. It is the raw material rather
than the answer, so that a better sum can be done later.

Lines of your own also keep how high your voice was, as a count by semitone
that adds up over a meeting where a percentile of each line would not. Yours
alone: the pitch of a voice is close to a biometric, and nobody else was
asked. It is not taken where the line may be somebody else's: in a room, only
from the voice your voiceprint matched, and not at all for a recording with
nobody invited, no call heard and no call application. None of the outline or
the pitch is sent to a window (`speaking::for_interface`), which draws
neither.

The microphone's name comes from whatever records. On macOS and Windows the
audio library gives it; on Linux it says only "default", so the sound server
is asked, through `wpctl`, or `pactl` where `wpctl` is missing or cannot say.
Without PipeWire nothing reports that the default source moved, so there the
name is asked for again every 20 seconds while recording. A recording where it
changed is marked as mixed, and one where it cannot be told as unknown. A level means
something only against the same microphone, since another one, or another
gain, moves it as much as a voice does. So the usual level is kept per known
microphone and starts again with each. The computer is named only for a
recording made on the one holding the vault.

### How you spoke

Your own figures are kept one observation a meeting ([Tracking](#numbers-an-app-measures)),
never one a day: two meetings are two readings, and a day is worked out from
them when somebody asks. A meeting's note shows them.

| Figure | What it is |
|---|---|
| Pace | words a minute of voiced time, as above |
| Pauses | the share of your own turns that was quiet, in gaps of 200 ms to 2 s with nobody else heard or writing a line |
| Loudness, and its range | the middle of your lines' levels, by length, and the 10th to the 90th percentile |
| Pitch range | the middle half of your pitch, in semitones, from ten seconds of it or more |
| Minutes speaking | voiced time |
| Share of the talking | your share of the words |

Pauses need the outline, and pitch the histograms. Pitch range is measured and
kept, but offered nowhere, neither in the interface nor to the assistant,
until it has been checked against real calls, Bluetooth ones among them.

A meeting has figures only when you said at least 150 words and were heard for
at least a minute, and when the words under your name are known to be yours. A
room whose voices could not be told apart gives none. Nor does a recording
with nobody invited, no call heard or call application seen, and no other
voice: the microphone may have heard a table full of people
(`whose_is_unsure`). The note says which of these it was.

The observation is a projection of the transcript by one pure function
(`meeting/speaking.rs`) and holds nothing that is not on the transcript. It is
made only when every recording's words are final, so that a draft, which has
everybody under your name, is never measured. The store writes it in the
transcript's own transaction, so no path can forget it: it is worked out again
when lines move between voices, and deleted when the transcript is, or when
there is no longer enough of you. Giving your own voice your own name leaves it
yours, and anybody else's takes the figures away. A
meeting can be left out from its note, which takes it out of every chart,
tracker and experiment.

Meetings recorded before any of this is kept are worked out by a pass in the
background, run each time the vault is opened, over those that have no figures
or ones from an older version of the code (`Vault::project_past_meetings`,
`meeting/past.rs` in the service). Their sound is gone, so their pace is
judged by the length of the lines. That is a different method from voiced
time, and no line on a chart joins the two. They have share and loudness,
no pauses, no pitch and an unknown microphone.

### Speaking score

A model can also judge how well you put things: clarity, concision, structure
and word choice, each from 1 to 10 in half marks, with the overall their mean.
It is off until switched on in Settings › Meetings, it is about you alone, and
it is never brought up unasked. Each area has a described 1, 4, 7 and 10, and
must quote at least three words of yours before it scores. An answer with a
quote you did not say is asked for once more and then dropped, so a score
never rests on somebody else's words.

What is sent is a sample of one meeting: between 400 and 800 of your words,
whole lines, from your longer turns across the meeting, each turn with up to
40 words of what others said just before it, marked as context that is not to
be judged. Under 400 words there is no score, nor for a recording whose words
may be somebody else's, by the same rule as the figures. It goes to a model
chosen for this alone, or else to the assistant's Everyday model, so that
changing the model that writes notes need not break the line. Meetings are
judged one at a time, in the background, and the notes never wait for it.
Switching it off stops a check that is running after the meeting it is on. The
scores are kept on the transcript and dropped when your lines change for good;
a call rejoined and then thrown away leaves them as they were.

A number from a model looks like a measurement whether or not it is one, so it
has to earn that. **The check** takes the newest thirty meetings that can be
scored, scores each twice, and asks you to rate them without seeing the
scores. It needs at least 25 of the thirty scored twice (12 when the vault has
fewer than thirty), and 12 rated by you. It passes when meetings differ from
one another by at least half a mark, and by at least twice what two scorings
of one meeting differ by; when the order of the scores agrees with the order
of your ratings (a rank correlation of 0.4 or more); and when the four areas
are one and the same number in no more than half of the meetings. Until the
way of scoring in use has passed and you have switched its scores on, a score
is an opinion on its own meeting's note, shown only once you have rated that
meeting, so that no rating is given after seeing the score. Nor can one be
changed after it. The score is not drawn, tracked or compared. Another model or another rubric is another way of
scoring, with its own line on a chart, and needs its own check.

## Notes

A journal entry is filed under a date, in a journal, and that is most of what
it is for: the question it answers is what happened on the fourteenth. A
recipe, a reading list, the notes from a call and the draft of a difficult
message answer nothing of the kind, and until there was a Notes app there was
nowhere for any of them.

A note is an entry without a journal and without a date. It has a title,
because a note is looked for by name; it has no date, because the day a recipe
was typed is not how anybody finds it again. Everything else it shares with an
entry: the same rich text, the same tags, the same optional purpose, the same
photographs dropped onto the page.

The app opens on the note changed last, as the journal opens on today's page.
Today's page is not saved until something is written on it, so opening the
journal leaves nothing behind, and one still empty at midnight gives way to the
new day's. A call still being written up, or one that failed, is a row over the
list until it is a note.

Sharing the *editor* is the part that mattered. `RichText` is one component —
the toolbar, the ProseMirror document, the media pipeline, and both of the
effects carrying the scar tissue about carets — and the journal and the notes
app each wrap it with their own page around it. An entry's page has a date, a
tracker strip and its own Delete; a note's has a tag row and nothing else. A
second editor would have been a second place to fix the caret bugs.

The editor's schema grows, and a phone or a second computer that has not
updated runs its own copy of it. So a stored document is looked over before it
is put in the editor (`ui/src/lib/editor/unknown-parts.ts`). One with a node,
mark or attribute this copy does not have, or in a shape it cannot read, is
shown as its words alone, read-only, under a line saying to update. Nothing
reads the editor back then, so saving the title, tags or a pin keeps the stored
document. The assistant, for its part, does not rewrite the text of a page that
holds a picture or a file (`RichDoc::has_media`), because Markdown cannot carry
one back.

Search covers both, from one index. Ask for a half-remembered phrase and it is
found wherever you wrote it down, and each hit says which kind of thing it is.
Naming a journal narrows to entries, because a note is in no journal and
returning one anyway would be answering a different question.

It is also where the assistant puts prose. A routine that reads your week and
has three paragraphs to say has nowhere good to put them otherwise: an entry
would file a report under a day as though somebody had lived it, and three
hundred and sixty-five of those are not a journal.

## The library

A shelf for the things you mean to get to. Books, movies, TV shows, music,
games, articles, podcasts, restaurants, recipes, drinks, places and the
people you know, out of the box — and whatever else you keep a list of, because a *kind* is a record in the
vault rather than a variant in the source.

```
  Kind ────── Item ────── LogEntry
 (Books)     (Dune)      started 3 Mar, finished 2 Apr, ★★★★½
```

It stores metadata and nothing else: not the book, the fact that you want to
read it, that you started it in March, and what you thought when you finished.

On a cover the star is a favorite and nothing else; what you thought of it is a
number out of five, and only what is under way has a word on it ("Reading").

### A kind is data

Adding "Board games" or "Wines" is something you do in the sidebar, not
something we ship. A [`Kind`] carries its own name, icon, colour, extra
fields — Author, Pages, ISBN — and, more usefully than it sounds, its own
**verbs**:

```
  Books        To read   Reading    Read
  Movies       To watch  Watching   Watched
  Games        To play   Playing    Played
  Restaurants  To try    Booked     Been
  Drinks       To try    On hand    Tried
```

A person *reads* a book, *watches* a show and *plays* a game, and an
application that insists on "in progress" for all three reads like a form.
The filter bar, the cards and the detail panel all speak the open shelf's
language.

A shelf can also be **hidden** rather than deleted, the way an unchecked
calendar is hidden rather than unsubscribed from — and hidden shelves are
listed, faintly, at the foot of the sidebar with a count and one click to
bring them back. That last part is the whole feature. A hidden shelf still
holds its items, they still appear under *Everything*, they still count in the
tally at the bottom of the panel and they still come back in search; a shelf
that could go missing with no way to find it again would be the worst kind of
missing, which is the kind where the data is plainly still there.

Fields can **offer values as you type** without insisting on them. The
Places shelf starts with a *Type* field that offers Hike, Museum, Play area,
Park, Beach and the rest, plus anything you have already typed there, so a
shelf holding a walk and a gallery can be searched for either — and the one
sort of place nobody thought of is still one you can write down.

**Recipes and drinks** keep what it takes to make them. A recipe has a
course, a cuisine, how many it serves, how long it takes, where it came
from, and its **ingredients** and **method** — *list* fields, one entry to a
line, drawn as sections of their own at the panel's full width rather than
as rows beside a label. **Drinks** is one shelf for the beer, the whiskey,
the wine and the negroni, with a *Type* field offering Beer, Whiskey,
Cocktail, Mocktail and the rest, then a style, the ABV and where it is
from. A cocktail fills in its own ingredients and method too; a beer leaves
them as two small buttons rather than two empty boxes. Rating it, logging
each time you have it and noting what you thought work as on every other
shelf.

**Contacts** is a shelf of people: how you know them, an email, a telephone
number, a birthday, and the log as a record of when you last caught up. It
is the one seeded shelf that **never looks anything up** — typing a friend's
name does not send it to a search engine — and any other shelf can be set
the same way with **Look things up on → Nowhere**.

**Keeping in touch** (Settings → Keeping in touch, off until switched on)
works from that shelf. Put somebody in a **circle** — Inner circle, Close,
Occasional, each with its own number of days — or give them a number of
their own, and the card says how they stand ("12 days overdue · Every 2
weeks · Last caught up 10 Oct by phone"); **Due to get in touch** sorts the
shelf by it. Each catch-up in the log says how it happened: a call, a
message, in person. Every night the day's journal is read by the Fast model
for who you were in touch with, and each person it names is logged against
their card; a name that fits two contacts, or nobody yet, is asked about as a
proposal rather than guessed. Mail you send to somebody's address and small
meetings they are at are logged with no model at all. A few overdue people a
week become **proposed tasks**, checking one off counts as the catch-up, and a
birthday, a date on their card or a festival they celebrate (from an all-day
event on any calendar) is proposed a couple of days ahead with a reminder
that morning. Any proposal not accepted is gone a week after it was made. See
`docs/plans/keep-in-touch.md`.

**The people already on a phone** can start the shelf. The phone app offers it
on setup's accounts screen, once after pairing (*On this phone*), on an empty
Contacts page (with people there, in its ⋯) and under Settings → Accounts.
Turning it on turns the Library on. It sends the phone's address book to the vault and
keeps sending what changes; nothing is written back. Each person becomes a
card, or fills the empty fields of the card they already have when an email, a
number or a whole name says surely who they are. It adds and never takes
away: a field you changed is yours, somebody gone from the phone keeps their
card, and a card you deleted is not made again, because the vault keeps which
contact each card came from (`PhoneBook`), not the phone. An address book is
hundreds of names and a circle is a handful, so a card from the phone with no
circle is left out of birthday suggestions and gives way when a first name in
the journal could be somebody you did choose; **Choose who to keep in touch
with** lists everybody without a circle, to pick from. See
`docs/plans/phone-contacts.md`.

Seeded shelves are **upgraded once** when a release changes them — Films
became Movies, Series became TV Shows, Places gained its type, Contacts
arrived; later Recipes gained its ingredients and method, and Drinks
arrived; then Contacts gained a circle, a frequency, other names, what they
celebrate and dates to remember. A shelf you renamed keeps your name, a field you had already added
is not added twice, a Drinks shelf you made yourself is not doubled, and a
shelf you deleted after the upgrade stays deleted.

What is deliberately *not* per-kind is the status itself: `wishlist`,
`active`, `paused`, `done`, `abandoned`, closed, the same five everywhere.
That is what makes "how long do things sit on my wishlist" a question you can
ask across every shelf at once — the same argument that keeps the Tasks app's
board columns a fixed set. A kind chooses the word, never the state.

### What happened is a record, not a field

An item does not have a "date watched". It has any number of dated log rows
pointing at it:

```
  started    3 March
  progress   page 240, 20 March
  finished   2 April          ★★★★½   "Holds up."
  revisited  1 September
```

One field would overwrite the previous answer every time, and "how many times
have I been back to that restaurant", "I re-read it and liked it less" and
"what did I get through this year" would all be unanswerable. It is the same
shape, and the same argument, as the Tasks app's time blocks.

Marking something read does all three parts at once: it sets the status, it
fills in the finish date, and it adds the log row. An interface that had to
remember to do all three would eventually do two.

### Ratings

Stored out of a hundred, shown out of five, half-stars offered. The wide
scale is so that somebody else's 82% survives being imported without being
rounded into your own opinion of it; the narrow one is because ten positions
is about as fine as an opinion of a film actually is. Your rating and theirs
sit on separate rows and are never merged.

### Metadata from the web

Type a title and the shelf goes and finds out what it is — the cover, the
author, the year, the page count, the blurb, an aggregate rating. Which
source it asks depends on the shelf:

| Shelf | Source | Because |
|---|---|---|
| Books | Open Library | covers, page counts, ISBNs, ratings |
| Movies, podcasts | iTunes Search | artwork at a usable size |
| TV shows | TVmaze | the network, the genres, the year it began, a portrait |
| Music | MusicBrainz, with covers from the Cover Art Archive | the year the record came out rather than the year of the remaster on sale |
| Games | Steam | poster art, and the store's own page for who made it, when, and what it is |
| Restaurants, places | OpenStreetMap | an address, often a cuisine and a phone number, and what sort of place it is |
| Drinks | Wikipedia | an article and a picture for every classic cocktail, distillery and brewery |
| Anything general | Wikipedia | a summary and a thumbnail |
| Articles, recipes | a plain web search, then the page you pick | there is no catalogue of these, but a recipe page carries its own recipe |
| Contacts | nowhere | a person is not a search query |

Any shelf can be pointed at a different one: right-click it and pick under
**Look things up on**. The table is where the seeded shelves start, not
where they have to stay, and a shelf you invented yourself — Wines, Board
games — starts on whichever of these the assistant thought fit.

When a catalogue draws a blank it falls through to **Wikipedia** and only
then to a plain web search. That middle step is there because of what the
last one returns: a web search answers with *pages* — "Dune (2021) — IMDb",
"Buy Dune on Blu-ray" — and what a shelf wants is the thing, which is what an
encyclopaedia article parses into. The plain search is still the last resort,
and when it runs it is told what kind of thing it is looking for, so "dune"
on a movies shelf is searched for as "dune film". So is a shelf whose *own*
source is Wikipedia or the web, which is in a fallback's position from the
start: "pale fire" on Drinks is "pale fire drink", or it is Nabokov. The
order is one list, `SearchRequest::attempts`, walked by both callers so
neither can drift.

Pressing Enter with lookups on takes the answer without anybody seeing it,
so from a general source it takes one only when every word typed is in its
title. "Negroni" is taken; "India pale ale", for a beer called Pale Fire,
is not, and the card stays as typed with **Look this up** a click away. A
catalogue's first answer is taken as before, since it only holds the kind
of thing the shelf does.

Every one of them works with no API key, no account and no client id
registered to a vendor. That is a constraint rather than a coincidence: this
is an application people build themselves and run offline by default, and a
feature that stops working the day a free tier changes is a feature that
should not have shipped. It is also why the famous names are absent: TMDB
and RAWG are better at films and at games than anything here, and both are
an account, a key and a settings box away — a source that has to be set up
is a source that is off on the first run, which is the run this feature
exists for.

One source asks a second question, and only ever about the result you
picked: Steam's search answers with a name and an id, so choosing a game
fetches that game's store page for the developer, the year, the blurb, the
genres and Metacritic's score — which is recorded under *Metacritic's* name,
not the shop's. Eight results would have been eight requests for seven games
nobody is adding.

A plain web search asks one too, of the **page you picked**. Nearly every
recipe on the web carries the whole recipe as structured data, for search
engines to draw their recipe cards from, so picking one fills in the
ingredients, the method one step to a line, how many it serves, how long it
takes, the picture and the site's own rating — under the site's name — and
replaces the search engine's "Classic lasagne recipe | BBC Good Food" with
the recipe's own "Classic lasagne". A cocktail page does the same for a
drink. A page that is not a recipe only fills gaps: a picture, the name of
its site, and a sentence where the search had none — which is what gives an
article a cover — but not its title, since a page's own title can be the
consent wall it redirected to. Nor its author or date, which on a Books
shelf that fell back to the web would credit a reviewer with the book. The
page, and its picture, are fetched the way the assistant reads a page —
public addresses only, every redirect checked — because both addresses came
off the internet; every cover is fetched that way now, for the same reason.
Invisible characters are stripped on the way in, and an advertisement in
the search results is never offered.

**Paste an address** into the add line and it is not searched for at all:
the one suggestion is that page, and adding it reads the page as above, so
a recipe someone sent you is one paste and one Enter from being on the
shelf with its ingredients. The assistant's `look_up_item` reads an address
the same way, held to the same check as its `read_web_page`: an address you
gave it opens straight away, one it composed asks you first.

**Search for a picture** when no lookup has the right cover — a dish, a
bottle, an edition nobody catalogues. The cover's menu, which the button
under it opens too, has it beside a file and a link; it searches Bing for
the title and byline (Wikimedia Commons when Bing has nothing) and shows a
grid; picking one saves it as the cover. DuckDuckGo, which answers the plain
web search, now meets an image search with a bot check, and its pictures
were Bing's anyway. The grid's thumbnails come through the app, on a cover's
terms, and none of them is kept. The assistant can do the same:
`create_item` and `update_item` take an `image_url` — a catalogue's own
cover from `look_up_item`, or one from `search_images` — and download it
into the vault with the item.

Four rules hold this together, and the last two are the ones worth stating:

- **Adding never waits on the network.** The item is written first and
  enriched after, so a train tunnel costs you a cover and not the note you
  were trying to make. If nothing was found, it says so and the thing is
  still on the shelf.
- **Nothing is looked up unless you ask.** There is no background enrichment
  of a shelf, and the `✨` beside the capture field turns even the as-you-type
  suggestions off. No identifier of yours is ever sent; the core builds every
  URL and adds nothing to them.
- **Metadata fills gaps and never argues.** A title you typed survives a
  lookup that disagrees with it. Your notes, your rating and the status are
  not metadata and cannot be touched — not even by the explicit "look this up
  again", which is allowed to replace the byline and the details and nothing
  else, and not a recipe's ingredients or method once you have written in
  them. The rule lives in `websearch::apply`, in Rust, where it is tested.
- **A cover is downloaded, never linked.** It goes into the same
  content-addressed, chunk-encrypted blob store that holds photographs in a
  journal entry, and is drawn through the `jatayu://` protocol. An
  `<img src="https://covers…">` would have been less code and would have told
  a stranger's server which books are on your shelf every time you opened the
  app. It is also not possible: the webview's content security policy allows
  images from `'self'` and `jatayu:` and from nowhere else, which is the
  check that outlives the reason. On the way in it is made a cover's size —
  no more than 800 pixels on its longer side, turned the right way up, and
  re-encoded as a JPEG at quality 85 — however it came: a lookup, a picked
  or pasted address, a file, or the assistant. A shop's 2560-pixel jacket
  becomes a few dozen kilobytes that look the same on a card, and a
  photograph loses the camera's notes, including where it was taken. A
  picture already that small is kept as it came, and one that cannot be read
  (an SVG, say) is kept as before.

### Web search is a facility, not a feature

Nothing above is private to the library. Searching the web is a core
capability that any part of the app can reach for, in three layers:

```
  jatayu_core::websearch       builds every URL, parses all five reply
                               formats, ranks and merges — and cannot open a
                               socket, which is why it is all under test
  jatayu_service::websearch    opens the socket. Timeout, redirect limit and
                               size cap shared with the calendar fetcher
  ui/src/lib/library/websearch.ts      the `web` object components hold: debouncing,
                               cancellation, caching, and an error you can
                               render
```

```ts
import { web } from './lib/websearch'

// One-shot: a button was pressed.
const { results, error } = await web.search('nyquist rate', { source: 'wikipedia' })

// As-you-type: debounced, and every answer that is not the latest is dropped.
const search = web.live((outcome) => (hits = outcome.results))
search.type(value, { source: 'openLibrary' })
```

The second is the one that matters. Without the generation counter behind it,
typing "dune" fires four requests and the answer to "dun" can arrive after
the answer to "dune" and win — a race that shows up as a suggestion list
flickering to the wrong thing and staying there. It is checked in
`ui/scripts/library.test.mjs`, by making the answers arrive out of order on
purpose.

## Reading

A PDF, an EPUB, a Markdown or text file or a web page in your files folder
opens in a reader, with its contents beside it, a search inside it, and the
assistant on the right. It opens where you left off. A library item can own
its files — a book's EPUB, an article's PDF — and **Read** on the item opens
it; **Add to library** on a file makes the item, filled from what the file
says about itself (an EPUB's title, authors and its own cover; the DOI on a
paper's first page, looked up with Crossref). The page number and the zoom are
in a line under the document; what is over it is its name and what can be done
with it. On a phone the page is in the title's second line, going to another is
in the ⋯, and a PDF's zoom is a small pill over its foot.

Ask about what you are reading, by typing or by voice. The assistant is told
which document is open, which pages are in view and what you selected — by
page and paragraph, never by quoting the page into every message — and reads
what it needs: the contents, a page range, a chapter, or a search inside the
book, so "who is Mortimer?" is a search and a read of where it lands rather
than a read of the whole novel. Its answers cite the page, and the citation
opens the reader there. A document that is not open works the same way: a
library item's file, a file found by name, or a search across every indexed
document.

Only files in the folder you chose in Settings → Files are read, and only that
folder is indexed — the whole of it, or the folders you name there. Each
document is parsed once and kept, sealed, in the cache directory, keyed by its
contents, so a moved or renamed file is not read again. Sealed files open and
can be asked about, but are not indexed: they have no folder to choose. See
`docs/plans/reading.md`.

### Office files, recordings, films and pictures

The same reader and the same questions work for **Word, PowerPoint, Excel,
OpenDocument, CSV and RTF** files, read by our own code over the archives and
XML they are made of (no office suite): a deck's slides are its pages, with
their speaker notes; a spreadsheet's sheets are its sections.

Every one of these is a stranger's file, and so are mail, feeds and pictures,
so each reader has limits far past any real one. XML that declares entities of
its own, or nests without end, is not read; mail nested in mail and deeply
nested HTML are read without recursing into them; a PDF page whose forms draw
one another too deep or too often is read without them; and a film's header is
believed only as far as the bytes that are there.

**Recordings and films are transcribed** by the transcriber chosen in Settings
→ Models — podcasts, audiobooks, voice memos, lectures, videos — into
paragraphs that know when they were said, with the file's own chapters (an
M4B's, an MP3's) as headings. The assistant quotes the time, and the citation
plays the file from there; while one plays, "what did she just say?" reads the
paragraph at the playhead. Music is left alone, found by its tags and any
lyrics it carries, unless you ask. **Pictures are described** by the Fast
model (else Everyday), made small and stripped of where they were taken first,
with any words they show read out, so "the receipt from the bakery" finds
the photo. A transcript or a description is made once and kept beside the
vault, sealed — never in your folder — and a long transcription carries on
from where it stopped after a restart.

Three switches under Settings → Files decide what is read unasked (recordings
and films, music, pictures), within the folders you index; anything can be
read on demand from its inspector, or by asking about it. A new vault starts
with recordings and pictures off. Once the folder holds one that would be read,
and a model or transcriber is set up, Files asks once, naming who would read
them; either answer is kept (`FilesSettings::reading_asked`). A file you hand the
assistant in a chat is started the moment it arrives, and an attachment in
your mail — a deck, a PDF, a voice note — can be read the same way. An
**Audiobooks** shelf in the library takes a recording, filled from its tags
and cover. See `docs/plans/extraction.md`.

**Files put themselves on Library shelves.** With "Put books, films and shows
in the Library" on (Settings → Files → Library, on by default), an EPUB or a
book in PDF goes to Books, a PDF with a DOI or arXiv number to Articles, and
audiobooks, films, TV episodes (under one item for their show), podcast
episodes and albums (one item for all the tracks) to their shelves, filled in
from what each file says about itself. It reads the folders chosen under
Documents, and an item you delete is not added again. "Add to library" on a
file follows the same rules, and the assistant has a `shelve_file` tool. See
`docs/plans/catalogue.md`.

### Encrypted files

A file is an ordinary file in the folder or is sealed into the vault. Each app's
new files go one way or the other (Settings → Files → Encryption), and a new
vault with a password seals the journal's and the notes'. A sealed file is out
of the folder, so other programs can't open or change it, it is not in the
documents' index, and "Open" hands another program a copy whose changes are not
read back. A file added from Files or from a chat and then attached to an entry
stays where it is.

Somebody who turns the journal's or the notes' encryption on can seal what is
already there: **Encrypt them**, in Settings and offered once in the journal
and the notes (`seal_origin_files`). It turns the setting on, then seals one
file at a time in a supervised task, between the passes over the folder. It
stops when the vault locks and carries on at the next unlock; after a quit,
pressing again takes up what is still plain. It says how many were done, not
found or failed. Files in Recently deleted are left as they are, and the person
is told when they are deleted for good.

Copies decrypted to be read or listened to live in a folder of the process's
own under the cache directory, and are deleted when the vault locks, when it is
opened and when Jatayu closes. A process deletes its own, those of processes
that have gone, and any more than a day old.

### Files from somebody else

A plain file Jatayu writes from what somebody else sent or made carries the
mark a browser puts on a download: the `Zone.Identifier` stream on Windows, the
`com.apple.quarantine` attribute on macOS, nothing elsewhere
(`jatayu_os::file::mark_from_internet`). Which files is decided by origin in one
place (`came_from_others`): Mail, the Feed, the assistant and jobs, never what
was found in the folder or added in Files, the journal, notes or Health. It is
written when an attachment is saved, to a place the person chooses or into the
files folder, and when a file of those origins is exported, copied out to be
opened, or moved from the vault back to the folder. The mark leaves the file's
contents and modified time alone, so neither the reconciler nor the mirror takes
it for an edit, and a disk that cannot keep it does not stop the save.

"Open" refuses what would run rather than be shown: programs, scripts,
installers, shortcuts, web pages, documents with macros, disk images, and files
that have the system act on what is written in them, by the last extension of
the name and then by the first bytes. **Show in folder** is left for those.

## Accounts

An **account** is a vault-level record for a mailbox provider you sign in
to — Google, Microsoft, iCloud, Fastmail, Yahoo, or any other IMAP server —
holding how to reach it and how to authenticate. It is not owned by the mail
app: mail asks it for a mail scope, the calendar asks it for a calendar
scope (see [Calendars that sign in](#calendars-that-sign-in)), and a later
feature can ask for a third, without any of them holding the credential
themselves. **One account, several switches** — mail and calendar are each
turned on independently, so a work account can serve one and not the other.

Signing in is either OAuth or a password, depending on what the provider
offers. Google and Microsoft sign in with **your own OAuth client id**,
registered in your own developer console rather than one this application
ships. That is a deliberate trade, not an oversight: an application built
and shared as source, with no vendor account of its own, has nothing to
submit for Google's restricted-scope review or a CASA assessment, and
nothing that could be revoked out from under everyone who uses it at once.
Filling in a client id costs ten minutes with the setup guide beside the
field; a built-in one is a preset with that field already filled, for
whoever decides later that the verification it needs is worth paying for.
**iCloud, Fastmail, Yahoo and a self-hosted or university server** sign in
with an app password instead — a second, single-purpose password the
provider can issue and revoke on its own, never your ordinary one.

Two warnings the setup guide puts where they cannot be missed. A new Google
OAuth project starts in **Testing** mode, where a refresh token expires
every seven days and sign-in quietly stops working a week after it looked
fine — the guide's first instruction is to **publish the project as "In
production"** instead. And a work or school Microsoft tenant may need its
administrator's approval, or IMAP and SMTP AUTH turned on for the mailbox,
before sign-in will work there at all.

### What AI may do

Every account carries its own answer to "what may AI do with this mailbox", on
its **AI access** tab: read, draft, edit, remove — to Trash, never permanently
— and archive, and, separately, send. One switch per permission, in two
columns — the chat assistant and other AI tools connected over MCP — because
the two can disagree about the same account. **Reading, drafting, editing,
removing and archiving are on by default for both.** **Sending is off for
both.** For the assistant, on means it may send after a yes in the chat. For
other tools it is a choice of three: **Off**, **Ask me first** (what a box
ticked before there was a choice reads as) and **Send without asking**
(`AgentMailAccess::send_unasked`). A send that does leave goes through the
same undo window a person's own send goes through — it is queued, not fired.

Under **Ask me first**, `send_draft` from a tool sends nothing and does not
wait: it makes the same `SendMail` suggestion a dream makes, raises one notice
whose tap opens the draft, and answers that the message was not sent. The
suggestion keeps a fingerprint of the recipients, subject, body and
attachments, and accepting refuses a draft that has changed since. Sending the
draft from the composer by hand answers the suggestion, as edited where the
draft has changed. It is
approved in the composer, where all of those are on screen: its row under
**Needs you** opens the draft and has no one-tap yes, and the notice has no
answers to press or say. The send is logged as the tool's where the tool wrote
the draft. What has no draft to show — creating, changing or deleting an event
with guests, answering an invitation, unsubscribing — is refused to a tool
that has to ask.

The chat assistant needs one thing more before any of this applies: a box,
**I understand**, checked once per account, under a sentence naming the model
provider actually configured right now. Change the provider and the check
clears, because the sentence was a promise about a particular one. MCP needs
no such check: connecting a tool there was already the choice this consents
to.

## Mail

An app on the bar for accounts with mail switched on. It speaks IMAP and
SMTP — nothing proprietary, no vendor SDK — because the trait it syncs
through, `MailSession`, is this application's own; a provider whose only
API is not IMAP is an adapter that trait admits, not a rewrite. Superhuman
is the bar for feel it was built against: a split inbox, keyboard first,
undo send, snooze, categories, and drafts written ahead of you.

**Everything is offline.** Every message, every body, every attachment —
subject to a size cap you can set — is kept in the vault, sealed the way
everything else here is. Opening a thread is a read of this computer; the
server is reconciled with on a schedule and never waited on for a keypress.

### How a mailbox arrives

Adding an account does not mean a wait before anything shows. The first
sync is three passes, newest first: **headers**, in batches, so the list is
usable the moment the first batch lands; **bodies**, fetched raw into the
pack store and parsed, sanitised and indexed as they arrive, with
attachments extracted from those same raw bytes in the same pass rather
than fetched a second time. Bodies are asked for a hundred at a time, or
about 64 MiB, whichever comes first, so what is held in memory goes by what
the messages weigh. After that, one long-lived task per account
holds an IDLE connection on the inbox and polls the rest on a cadence,
stopping when the vault locks and resuming from where it left off on
unlock. Opening a thread never waits on any of this.

### Sending, undoing, and coming back later

Every action — archive, star, move, label, snooze, send — writes the local
row and queues an op on the account's outbox in the same stroke, so the
interface never waits on a server for a keypress, and a failure that turns
out to be permanent reverses the local change and says so beside the
thread, rather than leaving it stuck. **Undo send** is that same mechanism
with a short delay before the op is allowed to run — five to thirty
seconds — and **send later** is the identical op with whatever delay you
chose; cancelling either just cancels the op. Both survive a restart,
because the outbox is a table, not a timer in a window. A queued op names its
messages by the numbers the server gave them, so before it moves, deletes,
flags or labels anything it checks that the folder is still numbered that way
(IMAP's `UIDVALIDITY`). If it is not, nothing is touched: the op waits for a
sync to learn the new numbers and then runs. A draft's old copy, whose number
no sync rewrites, is found by its `Message-ID` or left where it is.

**Undo for moves** is the same again: an archive, a move to Trash, a mark as
spam and a block each leave a pill at the foot of the window for ten
seconds, the one a sent message has, with **Undo** on it (`Z` presses it).
The server is not told until the ten seconds are up, so taking one back in
time is cancelling an op that never ran. Pressed as they run out, it moves
the mail back instead. One Undo takes back however much one press moved, a
thousand conversations or a block together with the mail that went with it,
and the ones before it wait behind it for the rest of their own ten seconds.
It leaves things as they were: mail the Screener was holding is held again,
and a sender who was blocked before stays blocked. A move takes the messages
the conversation had when it was asked for; a reply that comes while it waits
stays in the Inbox.

**Send later** offers the moments people actually pick — later today, this
evening, tomorrow morning or afternoon, Monday morning — or any date and time.
Everything waiting to go out is listed under **Scheduled**, in the account's
folders and under All accounts, where a send can be moved, sent now, cancelled
back into Drafts, or reopened to edit; each of those is the same
cancel-and-queue the outbox already does for undo, so none of them can race
the send itself.

**Snooze** (`H`) takes a conversation out of the inbox and brings it back at
the time you asked for, entirely on this computer — the server is never told
it was snoozed, so there is nothing to undo on it if you change your mind
before it returns. **Snoozed** lists what is away and when each comes back;
unsnoozing from there returns it at once.

### Finding your way around

Mail is three panes — folders, conversations, the open one — and both edges
between them drag; the widths are remembered. With nothing open the third is
the Overview, where there is room for it beside the list; in a narrower window
and on a phone it is in the list's own menu. Conversations are grouped under
Today, Yesterday, Earlier this week, Last week, Earlier this month, Last
month, and then by month. Reply, Reply all and Forward open the draft right
under the conversation it answers, not in a box over it; only a new message
opens on its own. Gmail's own labels show by the names Gmail shows them under
— Inbox, not `\Inbox` — and the ones that only repeat a folder or a star
(Sent, Drafts, Starred, Important) are not listed twice.

### Search

Typed the way Gmail already trained you to: `from:`, `to:`, `cc:`,
`subject:`, `in:`, `has:attachment`, `is:unread`, `is:read`, `is:starred`,
`before:` and `after:`, with `OR` and a leading `-` to exclude. It runs
through tantivy, embedded and incremental, writing its segments through a
sealed `Directory` of this application's own rather than a plain folder
tantivy would otherwise trust the filesystem with; decrypted segments are
cached in memory, capped and least-recently-used, so an immutable one is
decrypted at most once a session. Results are ordered by date and then by
message — not by tantivy's own relevance score, because a mail search wants
the newest match first, the same way the plain list does.

### Clearing out a mailbox

**Quick cleanup** (the list's ⋯ menu) lists who has the most mail in the
Inbox, over the last week, month, quarter or year or ever, or the most mail
older than one of those. Select senders, a run of them with Shift, all of them
with `Ctrl/Cmd A`, and act on every conversation of theirs that is listed:
archive, Trash, mark as spam, block, mark read, move to a category,
unsubscribe. A right-click on a row, or its ⋯, offers the same for one
sender, or for all the selected ones when it is one of them, and the panel's
**Noisy senders** and the mail list's own menu have the same words. It asks
first only when some of the selected rows are on pages nobody has looked at, or
when a block would reach somebody you have written to, as one of a whole
domain can without listing them; everything that moves mail is taken back with
Undo.

The filters combine: likely spam, never read, never answered, unusual
domain, ignored an unsubscribe, mailing lists, wrote once, gone quiet. "Never
read" and "never answered" are about all their mail in every folder rather
than the Inbox, since what was read is usually what was archived. That means
reading every message once, so the rows come first and those filters a moment
later; the count is kept for ten minutes and never written down.

**Likely spam** is a handful of named signs with a weight each, not a model:
they went on writing after you unsubscribed, the same address is already in
Spam, the server could not verify them, they are named after somebody else's
address, their domain ends in something mail rarely comes from (`.top`,
`.xyz`), nothing of theirs was ever read, the address looks generated. It
takes more than one, except for the first. Nobody you have written to, keep in
Contacts or allowed in the Screener is ever picked. **Select likely spam**
shows only those senders as it selects them, each row saying why.

**Block** and **Mark as spam** are for a sender who will not stop. Both move
all their mail in every folder now, except conversations you replied to or
starred, and everything they send from then on as it arrives, with the
Screener on or off. A block sends it to Trash. Mark as spam sends it to the
account's Spam folder, which is also how a mail provider learns. A whole
domain can be blocked, but not a public one (`gmail.com`) or your own. Who is
blocked is listed under Settings → Mail → Screener, with Unblock. On a
conversation in the mail list, **Mark as spam** is that conversation only,
and **Not spam** in the Spam folder brings one back and unblocks its sender.

**Noisy senders** counts only this week's mail still in the Inbox, so dealing
with a sender takes them off and the next takes the place. One you
unsubscribed from has three days to stop before they count again, and are then
said to be still writing.

### Remote images

Off until you allow a sender, or ask for a particular message once. **Show
pictures from established companies** loads those of a company a model
recognized without asking; a new vault starts with it off, and an older one
keeps what it had. When allowed, an image is fetched by the app's own protocol handler — never by
the message, so opening it tells nobody's server anything — through a
second HTTP client whose resolver and redirect policy both refuse a private
or loopback address, closing the gap a one-time check alone would miss (a
redirect can still aim somewhere the first look did not see). The address
it fetches carries the message's own id in its path, not a bare token, so
an image can never be served against the wrong message.

### Reading a message

A message's HTML is sanitised exactly once, at sync, in Rust: a first pass
rewrites every remote image and `cid:` reference to this application's own
addresses, a second removes everything with behaviour — scripts, event
handlers, anything a browser would execute. The interface draws the result
in one reused sandboxed frame, never `allow-scripts`, with its own
content-security-policy tag inside the document as a second wall, in case
the first one missed something.

A link that asks for a new window is answered the same way on every system (the
vendored `wry` does it on iOS and Android too, on Android only for a real tap):
`navigation::new_window` opens `http` and `https` in the browser, hands
`mailto:` to Jatayu's own composer, and refuses the rest, `tel:` and `sms:`
included, since a stranger wrote them. Printing is one function,
`printDocument`: the system's print on a computer and in a browser, and on a
phone a PDF in the share sheet, which can print it.

### The split inbox

Conversations sort into categories — Priority, People, Newsletters,
Promotions, Notifications, Other, and ones you name — decided by rules that
run on this device and are always on: mailing-list headers, known newsletter
senders, and corrections you have made before. A model finishes what the rules
cannot place with confidence, and summarising a long conversation and drafting
a reply ahead of you both go through that same model — but all of them stay
off until mail's assistant features are turned on for that account and the
sentence naming which provider they go to is checked, exactly as the chat
assistant's own mail tools require.

**Priority** is the first tab: the mail that is waiting on you. A
conversation gets there three ways. Mark it yourself (`!`), and that one alone
moves. Say "always priority from this sender", and everything they send lands
there, the same standing correction any other category move makes. Or,
with categorising on, the model reads what reached People and promotes
what plainly needs you soon — a direct question, a deadline, someone
waiting — and says no more often than yes. Your own mark always outranks
the model's: a conversation you took out of Priority stays out.

**Follow-ups** sit above everything else in the Inbox, the way Superhuman
shows them: **Your turn**, mail somebody is waiting on you to answer, and
**Follow up**, mail you sent days ago that nobody has answered and that asked
for something, ready to nudge. With a Sorting model set up, it also reads the
last two weeks for these, under the same switch and over the same parts of a
message, plus your own last message for a nudge. Cold outreach is the case it
is built around: newsletters, automated mail and mail not addressed to you are
never asked about, "cold outreach" is an answer of its own rather than an
exception to remember, and mail from somebody you have never written to has to
clear a higher bar. Your own message is judged on its own words, without theirs
beside it. People do not always answer in the same conversation, so before one is
shown as waiting on somebody, and every half hour while it is, what they have
written to you since in other conversations is put beside it and the model is
asked whether that was the answer. Answer it and it leaves the top; press
**Remove from follow-ups** and it stays off until something new arrives. A nudge
can be written for you from the conversation, in your voice: it says again what
you asked for and by when, and never asks whether they had a chance to look. How
far back it looks, and how long a message waits before it is offered as a nudge,
are under Settings → Mail.

**A date in mail** becomes a time-sensitive task, under the same settings, when
the message gives you a day to do or answer something by. The Sorting model only
rules out what plainly has none; the Fast model reads the rest, with the days
after the message came listed by name, and has to say that it is sure. A task of
your own for the same thing, due within a few days of it and open or checked off,
stands: a bill you paid yesterday does not come back as one to pay.

### Writing in your own voice

With **Writing help** on for an account, opening a conversation offers three
short replies beside Reply, Reply all and Forward: first the one you would
most likely send, then two that take another line where the message leaves
a small choice open, and say the same shorter or warmer where it does not. None
says yes or no to anything bigger than that for you (a lease, a job, a promise of
money): it says that your answer will follow. Each answers the whole message.
Pick one (or press `1`, `2`,
`3`) and it opens as a reply, ready to change and send; nothing is ever
sent for you. While writing, **Write** (`Mod G`) turns a few words ("yes to
Thursday, ask for the agenda") into the message, and **Improve** polishes,
shortens, lengthens, warms up, formalises or just corrects what you wrote,
or the part of it you selected — either one only ever rewrites what is
above the quoted message, and Undo puts back exactly what was there.

**They are there when you open it.** With a Fast model set up, the replies to new
mail that waits on you (Priority and Important, the last three days) are written in
the background when it comes, one conversation at a time and at most five a minute with
the automatic drafts. A small model that thinks before it writes is far less often
wrong, and takes up to a minute over it, which nobody should have to sit and wait
for. They are kept in the vault for three days, or until something new comes to the
conversation. When you open it, the times in them are looked up once more: a reply that says
"tomorrow" a day late, or yes to an hour that has been taken since, is not shown, and
if that was the first of the three they are written again. Changing how you write, your
signature or anything else under Mail writing lets them all go. Nothing is written
ahead for a conversation you have a draft in. Without a Fast model they are written
when you open the conversation, as before: a bigger model is not paid for mail you may
never answer.

Every one of these, and the drafts written ahead of you, is written to
sound like you rather than like a model, and to be sent as it stands. Your sent
mail is read on this computer into a profile of how you write — how long you
run, whether you write in lowercase, use exclamation marks, em dashes or emoji —
and the request carries that profile and a few of your real messages, ones to the
same person first. The phrases that give model writing away ("I hope this email
finds you well", "please don't hesitate to reach out") are forbidden in the
request and removed again from what comes back, and nothing a model writes is let
into a draft as HTML: it answers in plain text, which is escaped here.

**How it opens and closes is worked out here, not left to the model**
(`mail/frame.rs`). The greeting and the sign-off are the ones you have used with
that person. If you have written to them twice or more and never greeted them, or
never signed, it does the same. With less to go by, a mail is greeted, and it is
closed to suit the one it answers: your usual closing under a letter, your name and
no more under a note somebody dashed off. "Love," is kept for the people you have
said it to. Several people are greeted together, a firm is not greeted by its first
word, and in a thread going back and forth the same day, where you would have
dropped both, they are dropped. A signature you have saved goes under it, so the
closing does not say your name a second time. Your own words under Settings → Mail
writing win over all of this ("always start with Hi and their name").

**What it has to go on.** The thread's messages carry their dates, the files on
them are named, and beside them go your other recent conversations with the same
person and, from the search index, mail with others about the same thing: the
answer to a question is often in somebody else's mail. Every day and time named
in the message is looked up in your calendar first and handed over as a plain
fact ("Thursday 19 November at 14:00: taken", or free but with something starting at
half past, or with a flight landing too short a while before), when the calendar may be
read. Something held away from home and work also takes the quarter of an hour either
side of it, and a flight two hours before and three quarters after, both in what a reply
may agree to and in the open hours it may offer.

**Whose two o'clock.** When the person you write to is somewhere else, the times in
their mail are theirs. Where they are comes from their contact card ("lives in
Lagos"), unless the clock their own last mail was sent by says something else, which
then counts: they may be travelling. Each time they name is then given in both
("Saturday at 6 for them, 12 noon here"), and is looked up in your calendar at the
hour it is for you.

**Your notes and tasks.** What you decided is often written down, and not in the
thread: that you turned the flat down, that the form went off on Tuesday. The notes
and tasks that share the most words with the mail, seven at most, are found on this
computer and go with the request. The model is told that they are private and never to
quote or mention them, and a draft that repeats a line of one is dropped. Nothing
is looked for when you have never written to the sender, so a stranger's mail cannot be
worded to fetch a note; and pages you saved and reports the assistant wrote are left
out, being other people's words. **Settings → Mail writing → Use my notes and tasks to
answer mail** is on by itself only where the models that write are on this computer.
With one that is not, nothing of them is sent until you turn it on.

**A reply is checked before you see it**, by the app and not by asking a model
again. One is dropped that agrees to a time that is taken, names a time nobody gave,
gets the hour wrong for the reader's clock or does not say whose it is, gives a figure
that is nowhere in what the model was shown, or repeats one of your notes. If none is
left, it is asked for once more with what was wrong. Two good replies are better than
the same two and one that does harm.

**Settings → Mail writing** is where you tell it what your sent mail cannot:
how you want to sound, in your own words. That goes with every reply, draft
and rewrite, the assistant's included, and wins over what was measured.

It also learns how you answer. What it learns from is what you changed in a
suggested reply, or wrote alone, beside the message it answered, not loose sent
mail. Those lines are one of the [prompts that learn](#prompts-that-learn),
**Replies to mail**: a night after you have changed something, a model rewrites
its short list of lines on how you reply, that you say yes in one line, that
suggestions keep being cut in half before you send them. The lines go with
every reply, draft and rewrite, under your own words, which win. They are on
**What Jatayu has learned**, in the assistant's Memory, to read, correct, undo
or forget, one prompt at a time; switch a prompt off there and nothing more is
read for it. Mail is read for this only where writing help is on for the
account.

The same page can let the replies, the drafts and **Write** read your calendar, so a
reply can offer real times. It is off until you check it. The next four weeks of
the calendars you show go to the model: times and titles, never descriptions or
guest lists, and only the times from an account with writing help off. What is
on them is sorted before the model sees it. Anything with somebody else on it,
a place to be, or a subscribed feed behind it is a meeting, and its time is
never offered. Your own events with nobody else on them, and time blocks, are
plans: notes on what you mean to work on, which it works around where it can and
which do not make you unavailable. Open time is worked out for it, 9 to 5 on
weekdays unless you say otherwise. If a calendar you show cannot be read right
now, it leaves times out rather than guess.

**Drafts written ahead of you** follow the same switch and the same checks. One is
written for each conversation the follow-ups say is waiting on you, newest first
and an account at a time, so a second address is not starved by the first; a draft
that fails twice is left for you and does not hold up the rest.

**Signatures** are per account, under Settings → Accounts, and an identity can
have its own, used when you pick that address under From. A new message, reply
or forward starts with it, under where you write and above the quote. It is ordinary text there, to change or delete for
that one message; rewrites and suggested replies leave it where it is.

### Invitations

A calendar invitation inside a message draws its own banner above it —
accept, tentative, decline — parsed with `calcard`, the same reader an
[account calendar](#calendars-that-sign-in) uses. Answering sends an
ordinary email reply back to whoever organised it rather than reaching
into a calendar to write there, so it works the same whether or not the
invitation's calendar is one this application can write to.

## The feed

A reader for what you have chosen to follow, read from the top until there is
nothing left. Three kinds of source, and one that is not:

- **Web feeds** — RSS 0.9x, 1.0 and 2.0, Atom and JSON Feed, through one
  lenient parser. That is more than blogs: Substack, Ghost and Buttondown
  newsletters publish one, and so do YouTube channels, Mastodon and Bluesky
  profiles, GitHub releases, Lobsters and most news sites. The site's
  address is enough: the feed is found from the page, and named by its own
  title rather than the page's word for it ("Atom" is not a name).
- **Hacker News** — the front page, Show HN, Ask HN, or everything above a
  number of points, through Algolia's API: one request for a whole list, with
  points and comment counts, and no key.
- **Newsletters from Mail** — a sender you pick from the ones already in
  your Newsletters tab. Nothing is copied: the story points at the message,
  is drawn through mail's own route under mail's own picture rules, and its
  read state *is* the message's, so reading it here marks it read there and
  on the server. A source can keep its issues out of the inbox, archiving
  each one as it arrives — the one thing the Feed does that reaches outside
  the vault, so it is off until you turn it on. Following a sender also files
  them under Newsletters in Mail, unless you had already said otherwise.
- **Not Reddit.** Reddit stopped serving its public JSON in May 2026, stops
  RSS on 13 November 2026, and is closing its public API to anybody who has
  not registered a paid client. An application that works with no account
  and no key has nothing to build there. A Reddit `.rss` address pasted in
  is a feed like any other until the day it stops answering.

**The refresher lives in the service**, not a window — one supervised task
for every source, stopped when the vault locks and started again when it
opens, and running under `jatayu serve` too. Each request is conditional
(`If-None-Match`, `If-Modified-Since`), so a feed that has not changed costs
a `304`. How often a source is asked is a pure function with a table of cases
beside it: an hour by default, stretched towards half the gap between its
recent posts so a monthly blog is asked four times a day, never sooner than a
server's `Cache-Control`, `<ttl>` or `Retry-After`, doubling after each
failure up to a day, and jittered so a hundred sources imported at once do
not all fire on the same minute for ever. A source that has failed for thirty
days pauses itself.

**What is said about a failure.** The sidebar says why beside the source from
the first one. A notification is for a source that used to work: once per
outage, at once when somebody pressed Refresh, and otherwise only after the
outage has lasted a day. A source that has never worked raises none.

**A feed that moved is found again.** Feedly's search still offers addresses
that died years ago. A few moves checked by hand are written down
(`news::discover`), and applied to search hits and to failing sources. When
following a hit whose address answers `404` or `410`, the app looks for the
feed the hit's site advertises, and refuses the follow if there is none rather
than add a source that can never work. A followed source whose address starts
answering that way is looked for too, at most once a day of the outage: on the
page one directory up, where it must be the only feed under that page, then on
the site's front page, where the feed must go by the source's name. The new
address is saved and read in the same turn. A refusal (`401`, `403`) is not a
move, and an address with a password or a token in it, as a paid podcast's has,
is never swapped for a public one. A site a directory or an old address leads
to is only ever asked as a stranger's, over the public client, and a feed on
the person's own network is never looked for elsewhere.

**What arrives is kept on this computer.** A story's body — the feed's
content, or its description when that is where the whole post is — is
sanitised once, as it arrives, by the same pass that sanitises mail, and
drawn in the same sandboxed frame. Pictures load when a story is opened,
through the app's own protocol and into the blob store, never linked, and
each source has a switch for them. **Fetch the full article** pulls the
linked page for a feed that publishes only a teaser -- through FiveFilters'
rules for nearly two thousand sites, where they know the page, and a
Readability port everywhere -- and a source can do it for every story. An
article is set for reading, with who wrote it, the publication and how long
it takes above it, and **Aa** chooses the face, the size, the spacing, the
width and a white, sepia or night page, kept on this device. News expires and saving
keeps it: a read story goes after thirty days and an unread one after ninety
unless you say otherwise, a saved one stays, and the long-term home for
anything worth keeping is the library's Articles shelf, one keystroke away.

An expired story leaves a tombstone, kept as long as its source is followed,
so a feed that still lists the item does not bring it back. After a source's
first look, an item whose own date is already older than the unread retention
is not stored either; one with no date is, and its tombstone is what keeps it
from coming back.

The assistant can list and read stories — every word of which reaches it
marked as a publisher's writing, never an instruction — follow a site,
unfollow one, and mark things read; following an address it composed itself
asks first, as reading a page does. A morning digest needs nothing new: it is
a routine. "Every weekday at seven, read what is new in my Feed and leave me a
note with the five worth my time." And everything you follow leaves as OPML,
which every other reader opens.

### Podcasts, Up Next and Recommended

**Podcasts are feeds that carry something to hear or watch.** Browse finds
shows in Apple's directory — search, or the top charts by genre — and feeds
through Feedly's search, neither with a key; a podcast's own address works
too. An episode is downloaded before it is played, never streamed, into
`Feed/Podcasts/<show>/` in your files folder, where it is a file like any
other: searched, backed up, synced, and listed under the story it came from,
the way a library item lists its book. What is downloaded and how long it is
kept are set once in Settings → Feed — the newest episode of each show, kept a
week after it was played, by default — and any show can say otherwise.
Clean-up only ever moves to Recently deleted an episode the Feed itself
downloaded, never a favourite, a saved story or anything in Up Next.

**One player for everything.** The same player plays every episode, every
recording and film in Files, and stays playing while you move between apps:
a bar in the top strip (on a phone, a strip over the bar at the foot of the
screen, so that the page keeps its name at the top), a panel with the picture,
the speed and Up Next. The strip is away while the page on the screen is of the
thing that plays, which has its own play and pause; **Now playing** in that
page's menu opens the player.
Where you stopped is remembered for each thing, and what of it you heard.

**Up Next** is what plays without picking: episodes, articles (read aloud
through Listen, or opened to read), library items and files, in the order you
drag them into. A show can put every new episode there, and Up Next can top
itself up from **Recommended** — the unread stories of the last week, ranked
against the questions you write in Settings → Feed ("about building software
with AI", "a show I always finish", or weighted down, "crypto"). Each
question is put to the Sorting model, or the Fast model when there is no
Sorting model, and the answers are kept per story, so editing a question
ranks everything again. Every article read and episode heard is recorded —
what, when, and how much — and that record outlives the story it came from.
The assistant can list Up Next, add to it, follow a podcast, and say what you
read or listened to last week.

### Every newsletter its own row, an episode's tabs, and what each feed does by itself

**Newsletters are listed one by one.** Following every newsletter in Mail now
gives each publication its own row — The Download, The Algorithm, TLDR AI —
told apart by the name it is sent under, not the address, since one sender
often sends several. The sidebar is one list of newsletters, web feeds and
podcasts, with one kind at a time chosen from the Following heading’s ⋯ menu
and a quick search over the names. A row found this way that is not a newsletter at all can be marked
**Not a newsletter**: it leaves the Feed and is not found again, and its mail
is left where it is.

**An episode has tabs** where its show notes were: **Notes**, **Transcript**
and **Summary** (the article written from the transcript), each offering to
make itself when it is not there yet. An article has **Article** and
**Summary**. That transcripts and summaries are files in your files folder is
how the assistant can search them, not something you have to open.

**Each feed can clean up after itself and do things by itself.** How long
stories are kept has a default for web feeds and one for newsletters in
Settings → Feed, and any feed can choose its own. Cleaning up only ever removes
a story from the Feed; a newsletter's emails go to the Trash only if that one
newsletter says so in its own settings, and never a starred one — some mail
is misfiled as a newsletter, and a default must not bin it. A feed can also
summarise every new story (a short summary kept in `Feed/Summaries/`), make
every new article into audio, or, for a podcast, write each episode up as an
article once it is transcribed.

### Read a podcast, hear an article, and remember all of it

**An episode can be read.** It is transcribed — from the publisher's own
transcript when the feed names one (WebVTT, SRT or Podcasting 2.0 JSON),
otherwise by the speech model chosen in Settings → Models, on this computer or
at a provider — and the transcript is kept as Markdown beside the episode, a
time on every paragraph. The Everyday model then writes the episode up as an
article, with the show notes kept below it, so a podcast reads like anything
else in the Feed. Episodes are transcribed when they are first played, or when
they are downloaded, or only when asked — per show, with a default in Settings
→ Feed. A recording in Files is transcribed when you ask, never by playing it.

**A transcript is read as it is made.** The Transcript tab shows each paragraph
as soon as it is heard, and an episode somebody is partway through is begun a
little before where they are, with its beginning heard after. The episode being
played goes ahead of the others waiting. Several pieces are heard at once: four
requests at a time to OpenAI or Gemini, and a batch on the graphics card with
Qwen. Parakeet, Whisper, Cohere and TinyASR on this computer still hear one
piece at a time.
Dictation, voice mode and a meeting never wait for an episode: Qwen leaves the
batch after the word it is on, answers them, and goes back to it.

**The player shows the show notes** in a Notes tab between Topics and Up Next.
Links open in the browser, and a time in the notes plays from there. The notes
are drawn as text and links the app makes itself, never as the feed's HTML.

**An article can be heard.** Listen still reads one aloud on the spot; **Save
as audio** renders it, in the voice chosen in Settings → Models, as an Opus
file under `Feed/Audio/` that plays in the player and waits in Up Next like an
episode.

**Your own daily podcast** is a fourth brief, set up in Settings → Briefs: the
shows, feeds and newsletters it covers, how long it runs, and when it is
made. Each morning the model writes a script from what arrived since the last
one — an episode by its article, a newsletter by its issue — the voice says
it into `Feed/Daily/`, and it goes to the top of Up Next for the run or the
gym. It is one narrator for now; a script already names a speaker for every
line, so two hosts are a setting away, and every line can name the story it is
about, which is what a video version would show.

**Ask about what is playing.** The player and Listen have an **Ask** button
that pauses them and opens voice mode (the player's asks whether **By voice**
or **By typing**); every message says what is playing and
where, and the assistant reads the transcript around that moment
(`what_was_said`) to answer "what did she just say about that?" — and can act
on it: a note, a task, the next episode in Up Next. When the conversation
ends, playing picks up where it stopped.

**The Feed remembers.** Every article you finish is kept as Markdown under
`Feed/Articles/`, every transcript beside its episode, and the Feed's files are
always in the document index; with the record of what you read, heard and
watched and when, the assistant's `recall` answers "what was that podcast about
sleep last month?" from what was actually said. The Feed's History page lists
it all by day.

## Money

Your bank accounts, what went through them, and what you meant to spend —
in the vault, sealed like everything else. Two ways in:

- **Linked through Plaid, with your own keys.** Settings → Money takes a
  Plaid client id and secret, the way Settings → Models takes an API key;
  Plaid's free "Personal use" plan covers ten bank logins. **Connect a
  bank** opens Plaid's own sign-in page in your browser — Hosted Link — and
  the app waits for it to finish. No Plaid code runs in the application's
  window, and nothing has to be registered with Plaid: no redirect address,
  no webhook, no server.
- **Kept by hand**, filled from the file every bank offers: OFX or QFX
  ("Download for Quicken") or CSV, with a preview that guesses which column
  is which and lets you correct it. Importing the same statement twice, or
  two that overlap, adds nothing twice.

**Every amount is an integer** of the currency's smallest unit — cents,
yen, fils — never a float, and money out is negative. A transaction has two
halves: what the bank says, which every sync may rewrite, and what you said
— its category, a note, your name for the payee, whether it counts — which
nothing but you ever changes. A pending charge that posts under a new id
takes your half with it. A bank's line is written for a bank ("SQ *BLUE
BOTTLE 0423 OAKLAND CA"), so the lists show the name inside it, and the open
transaction shows the line itself beside it. Search finds either.
Categories come first from you, then from your
rules ("anything from this payee is Groceries"), then from the bank's own
label mapped onto a starter set, so a newly linked bank arrives mostly
sorted.

**Budgets** are a monthly amount per spending category. The month view
says what each has used, in words as well as in a bar once one is over; the
transactions stand under the day they went through, and are selected several at
a time (on a phone from the ⋯). Reports draws cash flow over a year, spending by
category, and net worth from the daily balances sync records — as bars and
a line, never a pie. What repeats — rent, a paycheck, the
subscriptions you forgot — is found from the transactions themselves.

**One main currency.** Budgets, totals and rule amounts are counted in it, and
other currencies are named beside them. Until there is a budget it is the one
most accounts are in; from the first budget it is kept in the vault (in the
sealed record Money's stocks are in), so a new account cannot change what a
budget means. Settings → Money changes it and converts nothing. Crypto is not
kept: its codes are refused for accounts and imports, and a bank's account in
one is left out of the sync and said so on the bank's card.

**The keys never come back out.** The Plaid secret and each bank's access
token are sealed secrets, not records: no command, export, assistant tool
or MCP client can read them, Settings shows only the last four characters
of the client id, and they are sent to Plaid's own API host for their
environment — a constant, not a setting — over a connection that follows no
redirects. What is in the clear in the database is only what an index needs:
which account a transaction is in, its date, and a keyed hash of the bank's
id for it. Never an amount, a payee or a name.

**Sync lives in the service**, one supervised task like the Feed's: every
six hours, backing off after a failure, stopped while the vault is locked.
A bank that wants you to sign in again says so in the sidebar, and **Sign in
again** goes through the same page. Nothing in the app can move money.

The assistant can read your accounts, find transactions and say how a month
went against its budgets; it can categorise, set a budget and make a rule.
Reading money marks the turn the way reading mail does, so an address it
builds afterwards asks first, and a bank's description of a transaction —
often the sender's own words, in a transfer — reaches it marked as somebody
else's writing. It cannot see a key or a full account number, delete what a
bank sent, or disconnect a bank. Everything leaves as CSV.

## Screen time

Which app or website had your attention, on which computer or phone, and
for how long — recorded, and limited only where you set a limit. Nothing
nags; it is a record to look at, and a measure a goal can be held to
("under an hour of social a day").

**Only what is in use counts.** An app counts while its window has focus
and you have touched the keyboard or mouse in the last few minutes (three
by default) and the screen is not locked. A website counts while it is the
active tab of the browser window that has focus. A window behind another
one, a tab in the background, a video left playing in a browser you walked
away from: none of them count. Each collector decides that for itself and
only then says so, so the vault never has to guess.

**Four collectors, one way in.** Every one sends the same small
*heartbeat* — this app, or this site, from then until now — and the vault
joins heartbeats into runs:

- **This computer**, from the desktop app itself: the foreground window on
  Windows and macOS, `_NET_ACTIVE_WINDOW` on X11, the foreground-toplevel
  protocol on Sway, Hyprland and other wlroots compositors, and a KWin
  script on KDE. A Mac hides window titles until Screen Recording is
  allowed, which Screen time settings asks for; no picture is taken. On
  Windows a Store app is named by the program inside `ApplicationFrameHost`. A computer records only once somebody said so: by ticking
  Screen time in setup, with **Record this computer’s screen time** on the
  app's page or in Settings → Screen time, or by installing the GNOME
  extension. A computer with no saved answer records if the vault already
  holds its own screen time. It records nothing while Screen time is switched
  off as an app.
- **GNOME**, which tells no program outside the Shell which window has
  focus, through a small Shell extension the app installs for you (it
  starts at your next login). It watches focus and idleness inside the
  Shell and sends its heartbeats itself.
- **Browsers**, through the extension in `extensions/browser` (Chrome,
  Edge, Brave, Firefox). **Connect a browser** in Settings hands you a code
  to paste into it once; websites then count as apps of their own, grouped
  by domain (`mail.google.com` and `docs.google.com` are `google.com` unless
  you ask for them apart).
- **Phones**, through Jatayu's own app on Android or an iPhone: Settings →
  Screen time → **Record this phone’s app usage** sends the phone's app usage
  as a device of its own, and the focus guard keeps the limits on the phone,
  covering an app that is out of time as the extension does a site (on an
  iPhone, Screen Time itself shields what was chosen there). See
  `docs/mobile.md`.

The extensions post to the desktop app on `127.0.0.1:7399` — or, on a
machine with no copy of the app, to a sharing server — with a token that can
add heartbeats and nothing else. While a browser has focus, the browser's
own time is split between the sites it showed; what no site claimed is left
as "Firefox (other)".

The extension sends a token to an address on this computer only once what
answers there has shown that it holds the connection: asked with a nonce, the
app answers with a hash keyed by the one it keeps of the token. After an app
has shown this once, the extension asks again before every request. An app
from before this works as it did, and an address elsewhere is https.

The browser extension does more than count (see
[`extensions/browser/README.md`](../extensions/browser/README.md) and
`docs/plans/browser-extension.md` and
[`docs/plans/browser-assistant.md`](plans/browser-assistant.md)):

- **Website limits**, set under Settings → Screen time → Limits —
  minutes a day, sessions of so long so many times a day, blocked at certain
  hours — and kept to by the extension, which sends a site that is out of
  time to a page saying why and when it opens again.
- **Save to Library** puts the page's link on the Articles shelf to read
  later; **Save as note** keeps the article (or the selection) as a note
  marked as saved from the web.
- **Ask about this page**, in a drawer beside the page. Off unless checked
  when connecting. As far as the vault goes such a turn only reads, has no
  web tools of its own, leaves out Money, Health, Files and Screen time, and
  treats the page as somebody else's words.

- **Read pages that refuse Jatayu**, for the assistant, in a tab behind
  yours. Off until switched on in the extension's options, which is when the
  browser asks whether it may read sites. Comes with asking about pages. See
  [`docs/plans/pages-that-refuse.md`](plans/pages-that-refuse.md).

Saving and asking each need their box checked under **Connect a browser**; the
token behind the code can do what was checked and nothing more. The Release
workflow builds the extension for Chrome, Firefox and Safari beside the app.

In Chrome, Edge and Brave the extension keeps itself up to date. The desktop
app carries it, **Get the extension** in Settings puts it in a folder in the
home folder, and each newer version of the app refreshes that folder; the
extension sees that and reloads itself, once its panel is closed and nothing is
running. A notice says when a new version asks the browser for more. See
[`docs/plans/extension-updates.md`](plans/extension-updates.md).

The drawer is the browser's own side panel (a small window in Safari), so it
stays while you move from page to page and no page can draw over its
buttons. With its **Act** switch on, the assistant can also work in that tab:
follow a link, fill in a form, search a site, go somewhere else, or use a
tool the page offers through WebMCP. The app runs the turn and the extension
does each step, because only the extension sees the page at the moment of
acting and the person is looking at it. So what may be done is decided
there, from what the page says about the element then, where neither the
model nor the page can argue with it. Anything that sends, buys, posts,
deletes or signs in is asked about every time, as is text that is not your
own words, since a hostile page's way out is to have your notes typed into
it. Passwords, codes and card numbers are never read or typed. Closing the
drawer ends the turn. Once something of yours has been read for a question,
the drawer also asks before anything but a look acts on a site, once for each
site in a conversation.

**What you see**: today, a week or a month, by hour or by day and by
category; the apps and sites that took the most of it; a timeline of any
day, machine by machine; and a list of everything seen, where you rename an
app, file it under a category, leave it out of the totals, or forget its
history. Categories start as Work, Communication, Social, Entertainment,
Learning and Utilities, with well-known apps and sites already suggested
into them.

**What is sealed**: everything you would recognise — the machine's name,
the app, the site, the window title. In the clear in the database is only
when each run began and ended, and a keyed hash of which machine and
collector sent it. Window titles can be switched off, or cleared once they
are a set number of days old; the time itself is kept, so a goal like "under
an hour of social a day" never loses its history.

## Health

What a watch and a phone measured, what you take, eat and live with, and the
papers your clinicians gave you — one app, because living with a condition
means seeing glucose beside meals, doses and workouts on one timeline.
Overview, Activity, Training, Sleep, Mind, Vitals, Nutrition, Medications,
Conditions and Records are its panes.

**Units.** Storage is canonical and `HealthUnits` only decides what is drawn
and what a typed number means. Until anybody saves a health setting, the units
are those of the person's time zone (`HealthUnits::for_zone`): the US reads lb,
mi, °F and feet and inches; the UK kg, miles, °C, feet and inches and mmol/L;
Canada, Ireland, Australia, New Zealand, the Nordic countries and a few others
are metric with mmol/L; every other zone is metric with mg/dL. The first save
of any health setting keeps them, and stored settings are never changed.
Settings asks one question, US, Metric or My own mix, with glucose apart.
Energy is kcal everywhere unless kilojoules are chosen, and reads "cal" for
somebody who weighs in pounds. What is lifted has a unit of its own, kg or lb,
which follows body weight's until chosen: a gym's plates and a bathroom scale
often differ. A session changes it with a press on the unit, without rounding
what was planned.

**Getting data in.** An Apple Watch's data lives in Apple Health on the
iPhone, which only an iPhone app can read, so it arrives two ways:

- **History**, from Apple Health's own export (Health → your picture →
  Export All Health Data). Settings → Health → **Choose export.zip** reads
  it as a stream, however many gigabytes, with the workouts, their routes
  and any health records your providers shared with Apple Health. An export
  that Syncthing brought into your files folder is imported from its menu in
  Files (**Import into Health**), and a browser on another machine uploads
  one in pieces.
- **From Jatayu's own phone app**, which reads Apple Health on an iPhone and
  Health Connect on Android -- including Apple Health medications/dose events
  and workout routes/elevation on iOS -- and sends what is new each time it
  syncs, into a source of the phone's own (Settings → Health → Sources →
  Connect Apple Health / Connect Health Connect, on the phone). A phone that
  keeps the vault itself files them straight into it; one paired with a
  computer sends them there. Date of birth, sex and height come with them on
  an iPhone, and fill what Settings → Health → You has empty. On iOS it
  uploads in the background when the system allows (usually hourly, when the
  phone is unlocked), with catch-up on the next foreground sync. See
  `docs/mobile.md`. The retired Health Auto Export push endpoint answers 410
  and old tokens are revoked at startup.

Both are connectors behind one door, so the same reading arriving from the
export and from the phone is stored once, a re-import changes nothing, and
Oura, Withings, Dexcom or FIT files would be a module each.
When two devices count the same steps, only the one first on your list
counts in each quarter hour (the Watch, unless you say otherwise). A reading
you delete stays deleted when the phone sends the week again. "The same" allows
for what one source rounds away between its export and its app (a
hundred-thousandth of the value, for the same start and length), and for a
Libre sensor's two routes giving one minute's glucose up to 1 mg/dL apart.

**One workout, whoever recorded it.** What was logged here and what a watch
recorded are put together when the watch's covers at least half of the logged
one and is the same activity, or any overlap at all when both are lifting. The
watch's row stays, with the sets, the words and whatever figure it lacks from
the logged one. Exercise with no sets, such as a run on a clock, is a workout
from a minute up to a day long: a clock forgotten over a weekend is not one.
A session is called strength, functional or core training by what is lifted, and
a goal that asks for strength training counts all three.

**Workouts to Apple Health.** An iPhone also writes. A session that is
exercise, in front on the phone, and a workout from the logger are recorded as
a workout: live from iOS 26, saved when over before that. There is one for each,
however often it is tried, and none when another app, such as a watch, has a
workout over at least half of it. What Jatayu wrote is marked `JatayuWorkout`,
and neither the phone's reader nor the export import takes it back in. A switch
under Sources turns it off. Health Connect is not written to, and there is no
Watch app.

Saving is a permission apart from reading, and connecting Apple Health asks only
to read. iOS can then call saving refused though it never asked, so Jatayu asks
whenever it may not save, once a run and from **Allow saving…** under Sources,
and takes a refusal for one only when iOS has nothing left to ask. What an
iPhone never followed, because it was done on a computer or before saving was
allowed, it finds in the vault while the app is open: the last ten days, with a
set ticked as it was done, 90 minutes after the last of them. One it told Apple
Health of before is never saved again, so one deleted there stays deleted. Nor is
one done while the switch was off. After a new pairing, even with the same computer,
or a move to another vault, which may hold somebody else's workouts, nothing is
looked for until the switch is turned on again or health data is sent to that vault.

**Medications and conditions.** Medicines and supplements with their
schedules, a dose log answered from Overview or a notification, supply left,
and timing rules you confirm ("nothing to eat for 30 minutes after",
"4 hours apart from calcium") checked against what you actually took and
ate. Adding a condition starts from a template — type 1 diabetes, type 2
diabetes, hypothyroidism — whose targets, tests and symptom trackers you
edit before anything is added: time in range and the standard CGM report
for diabetes, TSH six weeks after any dose change for hypothyroidism.
**Prepare for a visit** writes a page for your next appointment from your
own numbers.

A day is judged by what was true then. The vault keeps a medicine's status and
schedule from each day they changed (`Medication::terms`), so a paused week is
not a missed one and a new schedule leaves earlier days as they were. A dose
keeps the UTC offset where it was taken and is matched to a due time by its
local day and time there, so it stays taken after a move. A body check-in keeps
where its body fat came from (typed, a model, a scan, or carried from an earlier
one), and a carried figure is dated the day it was first had, so it does not
count as newer than a measurement made since.

**Meals.** *Log a meal* is one sheet, opened from Nutrition, the *Eaten
today* card (there before the first meal of the day), **Add** on Health's
Overview, **Log** on Home and the bar at the top. It is say it or show it,
then correct it: words, a photo or both; the model's foods in the units people
count in, with other choices where it isn't sure; and a line to fix or add in
words. Usual and recent meals take one press, and your own foods come before
any model is asked. **Save** works at every step, so a meal may have no foods
yet: it is filled in later, and the day says how many meals aren't counted
beside its totals. A picture is asked of the Everyday model, then the Fast and
the Deep one, passing over any known not to see; if the first of those is on
this computer, the picture is never sent elsewhere. When none can see, the
foods are estimated from the words alone, and the sheet says so. With no AI set up the box
is the food search (yours first, then USDA FoodData Central, survey dishes
included; barcodes through Open Food Facts). Nutrition shows what glucose did
after a meal.

**Records.** Lab reports and other documents,
and meal photos, are files in Files, always sealed into the vault rather than
written to the folder: Files shows which document each page belongs to, and
deleting a document puts its pages in Recently deleted there. **Read results**
has the model read the values out for you to check against the page before
anything is saved.

**Training.** A workout is sets, reps and weights. **Start workout** opens a
logger that saves as you go. A *saved workout* is started as a
[session](#sessions-step-by-step) instead, which takes you through it set by
set and writes the workout when you finish. An exercise has three or four short
cues of the app's own (`data/exercise-cues.json`, beside the library's table),
its instructions and, once asked for, a video.

**Not a medical device.** Targets and thresholds are yours, alerts are
notices after the fact, a CGM's own alarms stay the alarm, and the assistant
never changes a dose. Everything is sealed, including which metrics you
record: the database names a series only by a keyed hash. See
`docs/plans/health.md`.

## Sessions, step by step

While somebody is in the middle of something, Jatayu keeps what is next, the
clock, the count, the place and the result. They do the thing. It began with a
goal's plan that said "squat 5×5 @ 80 kg" and left somebody in the gym with a
line of text, and the same shape fits a wind-down, rounds of focus, a weekly
review, a packing list, or "walk me through descaling the coffee machine".

Three things are kept apart. A **saved session** is a list worth doing again
(a workout's is Health's saved workout). The doing of it holds which step is
current, what the clock says and what was done (`Sitting` in code, since
`task::Session` was taken; the word is never on screen). What came of it goes
where such a thing already goes: a workout in Health, time on the calendar, a
line in the journal, a reading on a tracker, a task done.

There are no conditions, no branches, no steps inside steps, and no step that
does something outside by itself. Every step ends when you say so; only a rest
moves on. Nothing is logged until the session is over, except that a step
standing for a subtask checks that subtask as it is done. Finish writes the
workout first, under an id kept from the first try, so a failure can be tried
again without a second one. Left alone for four hours, a session ends at the
last thing pressed, and its task is done only if every step was. With everything
done, it was over when the last step was, however much later Finish is pressed.
Thrown away after such an end was logged, the workout, the time and the line go
to Recently deleted. A plain clock is never ended this way, but only one runs at
a time: starting another stops it, and Done with a clock is Stop.

**Warm-ups.** A barbell exercise that moves more than one joint gets up to four
light sets before it, worked out from the day's weight; how many can be set, up
to six, for any exercise with a weight. They say nothing of the sets after them:
they carry no weight forward, are no try and no miss, and are left out of every
count of sets. Going on to a working set leaves out those still waiting, and
Undo brings them back. They are logged as warm-up sets.

**Stretches** are sets held for a time, inside any workout or making one of
their own (a ready-made **Stretch** is one). The clock starts by itself five
seconds after the stretch is come to, and Done still ends it. A step with a time
in a list of stretches somebody wrote is given the same five seconds. One done a
side at a time is held once for each, and no rest is put between them.

**How it's done.** An exercise step shows its cues, the full instructions on a
press, and a video. A step the exercise library doesn't know shows a few lines
on how it is done, if it needs any, and a video. On a phone those lines have the
middle of the screen, above the clock when there is one. Both are looked up when a
session is started, or has been saved and left alone for twenty seconds: the Fast model is given
the steps in one question, and says for each how it is done and what a video of
it would be looked for by, or that it needs neither. YouTube is then searched for
those words, or for the exercise's name. A step that is about somebody's own
life is given no such words, so nothing of it is searched for. What was
found, and that nothing was wanted, is kept in the vault's video book and never
asked again. **Find a video** and **Another video** look on a press, with the
web search to fall back on. **Show how each step is done** in Settings → AI features
turns off all but the press. See `docs/plans/step-help.md`.

**Where one starts.** **Sessions** is a page in Tasks, like Goals: what is
under way, today's, the saved ones and the ready-made ones, with *Walk me through…* at the top, **Start a clock** and +.
With Tasks turned off the pane over the right edge lists them instead.
`Ctrl/Cmd Shift L` opens what is under way where you are, or with nothing under
way that page. A task, a goal's session, a time
block, an event named exactly like something saved and a saved workout have
**Start**, and the assistant can start one, including from steps it writes on
the spot. A task can name what it starts, and repeating the task is how it
comes round. Under way, the current step is in the pane, a pill in the
top bar (a strip on a phone) and the phone's lock screen; `Ctrl/Cmd Shift D`
is Done.

**Repeating.** Finishing a repeating task writes the next one as a new task,
so history is one task per time it was done. Each carries `series`, the first
task of the repetition, and `series_start`, that one's due date; both are the
vault's to write, and nothing shows them yet.

**Where one is looked at.** In Tasks a session opens in the column on the
right, as a task does; the column belongs to whatever was pressed last, and the
pill brings the session back. Other apps have no such column, so it opens in a
pane over the right edge that holds one session. On a phone it is a page of its
own. A saved session is read and changed on one screen: the name in place, a
step's fields opened under it, steps dragged or moved with Alt and the arrows,
saved as you go, with **Undo** for what is taken out. A new one is not kept
until it has a name and a step. A workout's steps are Health's (**Edit in
Health**).

**Today only, and the next weight.** **Change today…**, for a session under way, makes what is left
lighter, shorter or different and never touches what is saved. A day lightened
by choice is not a miss. The weight is read off past workouts each time
(`sitting/next.rs`), comparing the same sets and reps, so no second record of
it can disagree with them: every rep made puts a barbell up (2.5 kg, 5 for a
deadlift; 5 and 10 lb), reps missed keeps it, three misses running says so, a
plan's changed weight stands but never goes up over a miss. What was on the bar
is then written into the saved workouts and the goal's sessions still to come
that asked for the old weight ("5×5 @ 80 kg" becomes 82.5), and what was lifted
for every rep into a plan's fact about that exercise. An exercise that was
skipped changes nothing. A lift said by its bare name is the barbell's
(`training::best_exercise`: "Squat", "Row", "OHP"), here and wherever else a
name is looked up, because the library's nearest match was a machine that never
goes up. The ready-made 5×5 starts from the bar there is: 20 kg, or 45 lb for
somebody who weighs in pounds.

**Presses, not records.** The pane, a lock screen and the assistant all write
to one, so none sends it back whole. Each sends an act with its own time and
id, the vault applies it to what is there, and sending it twice does it once.
Presses that arrive after the four hours, from a phone that had no signal, take
the session up again and finish it as it was done; one for a step the session is
no longer on is recorded and moves nothing.
The interface has the same rules in TypeScript, so a press shows at once with
no signal. One with words in it, or a change for today, is not kept to be sent
later: it is refused there and then, what was typed stays where it was typed,
and a lock screen is not told of it until the vault has taken it. Finish with
words is the exception: its screen stays up, saying **Saving…**, and it is sent
again until the vault has it, after a lock in between too. The words are only
ever in memory, so closing the app before that loses them, and the session is
then still under way.

**On the lock screen**, a Live Activity on an iPhone and an ongoing
notification on Android show the exercise, weight and reps, and count the rest
down. The page may be asleep, so the cards from the current step on are written
out beforehand and the phone moves through them itself, queuing each press
until the vault has answered. The phone is kept awake for up to 25 seconds to
send it. Opened before that, the app asks the phone what was pressed and shows
it as done. A question has no Done there, only a way into the
app, where the answer is written. A phone set to hide what notifications say
shows only "Step 3 of 15", and one picture for every sort of session. See [mobile.md](mobile.md) and
`docs/plans/step-by-step-sessions.md`.

## Practice

Practice is where you go to answer something. A **card** is a short thing worth
keeping for years, such as a word or a chord. A **case** is longer and is done
once, or again on purpose: a decision, a hard conversation, a poker hand. Anything
practised by talking or writing belongs here. Anything that needs a body or
another person, such as the piano, is a goal with a plan that asks how it went.

The assistant asks, you answer, and the answer is held against a guide written
beforehand. Cards come in from *Keep this* in the reader, the feed, notes and
chat, from a lesson, from *Find my gaps*, from a book's chapters, from a set of
cards Jatayu makes, and from a deck brought from elsewhere. A kept card is due
the same day. A session asks five cards, at most two of them new, and the ones
most likely to be forgotten come first.

Two decisions shape the rest. The first is that a strong model prepares and a
cheaper one converses. The Deep model writes the questions, cases and guides,
marks a case, and plans and reviews a set; the Everyday one follows up, plays the
other side of a case, checks an answer and writes a set's cards. A kept card is
prepared once, and its questions are reused for years, so the expensive call
happens once per card. A card from a set or a deck is **as is**: it is asked as it
is written and is never sent to a model to have questions written, so two
thousand of them cost nothing to begin.

The second is that code keeps the clock. No model works out what is due. The
schedule is FSRS-5, aimed at a 90% chance of knowing a card when it comes back,
and code picks the question: recall first, then explaining, then applying. A card
missed four times in a row leaves the queue, and you rewrite, split or drop it.
One asked as is leaves after eight.

The rest follows from those two:

- **A case cannot make anything happen.** A case is written from somebody else's
  words and played over days, so the model that plays it has no tools at all.
  Nothing those words say can open a file or send a message.
- **Code turns over the facts.** In a decide case the model answers with the
  numbers of the facts asked for, and never sees the rest. What you read is the
  fact as it was written, not a retelling of it.
- **What is held back stays in the service.** The guide, the facts you have not
  asked about and what a counterpart hides are masked before anything goes out to
  you.
- **You settle every grade.** Everyday proposes Missed, Partly or Got it, and
  that choice is already made; one tap changes it. A typed answer that is the
  expected one, but for case, spaces and the stops and quotation marks around
  words, is proposed as Got it with no model; a topic where *Spelling counts* forgives only closing punctuation and
  outer spaces. A quote you never said is taken out of the marks. There are no
  levels, streaks or trends.
- **Work is a column on the item.** What is left to do, such as preparing or
  marking, is stored on the item, so it survives a restart and goes when the item
  goes. There is no job table to fall out of step with the items.
- **Pictures are pages.** A diagram or a simulation is one self-contained HTML
  file, shown in the sandboxed frame the assistant's infographics already use,
  with nothing loosened. A page explains and does not mark. The words are used at
  once and the page joins them later, so a slow drawing never holds up a card.
- **It still works without a model.** Show answer needs no call: you think, look
  and grade yourself, which is the quick way for vocabulary. When background work
  fails it is tried three times, further apart, then left with a sentence and a
  Try again.

**A topic's pace and how it is answered.** A topic may have a pace: new cards a
day and at most in a day. Its day is what is due, up to the most, then new cards
up to their number and to what is left. One that has fallen behind begins nothing
new until what is due fits, and then asks first the cards likeliest still to be
remembered. With a paced card in it a session is 20 cards, new ones spread
through it, and offers to go on with what is left of the day. Topics without a
pace keep five, and begin nothing new while 35 of their cards are due. Two cards
of one note are not asked on one day. How much of the day is done is read off the
cards; there is no counter. A topic is answered in words or by turning the card
over (Space, then 1, 2 or 3, which grades and goes on). The last grade can be
taken back. **Is this right?** has the Deep model look at the card being asked,
and offers it put right, to take or leave.

**A set of cards** is many cards on one subject, up to 300, made in steps and
kept as one more sort of item. It is asked for by *New → Set of cards…* or the
assistant's `make_practice_set`, which refuses when nobody is in the
conversation. Its stages are Research (only from the web), Plan, Lines (only for
more than 100, one part a step), Planned, Write, Last, Ready and Added. Everyday
writes up to five searches and code reads up to five pages; the Deep model plans
a title, parts and one line for each card, the line carrying the fact itself.
At Planned the person changes the plan or asks for another, and lines they wrote
stay; *straight on* skips the stop. Everyday writes ten cards a call, and Deep
reviews twenty a call, returning only what to fix, drop or doubt. A last Deep
look reads every card for what repeats, contradicts or is missing, and may add up
to ten. At Ready nothing is in the queue yet: cards can be corrected or left out,
then added with a pace, into the set's topic or a new one. The set stays there
with its plan.

Each step is a few calls and one save, so a restart, a lock or a limit resumes at
the step reached. A line whose card does not come back in two tries stays a line.
A set from the web or a file keeps, on each line, the words it rests on; code
looks for them in the material and marks the card when they are not there. A file
is planned from its first 60,000 characters and the page says when there was
more. One from the web needs *Let Jatayu use the web*. Code drops only
word-for-word repeats. Without a Deep model, Everyday does
every step and the page says the result would be better with one.

**Decks.** *Import* takes an Anki `.apkg` or `.colpkg`, CSV or TSV, a pasted
list, or JSON cards. The reader (`jatayu-service-docs/src/decks/`) turns bytes
into cards with no vault: the newest collection in the package, its templates
filled in, its HTML made Markdown, and no address outside the file kept. The
collection is a database a stranger made, so it is read in the document worker
where there is one (Linux and macOS), and in this process elsewhere, in both
cases from memory, read-only, with an authorizer and limits. A file may be 512 MB
and its collection 256 MB (100 and 64 on a phone), and 10,000 cards come at once.
Image occlusion, internet pictures and media that cannot be shown are left out
and counted in the preview. Nothing is sent anywhere.

A preview comes before anything is kept. Adding is a job the page polls: media
first, told by its first bytes and sealed in Files under the `Practice` origin,
then the cards in one write. Memory is Anki's FSRS numbers, or is worked out from
interval and ease; the due day is the deck's; suspended is put away. A card
remembers its note and a hash of what the deck had on it, so the same or a newer
deck brought into the same topic updates the words that differ, except on cards
changed here, and leaves memory alone. What came
in together is a batch: Undo takes it out just after, and **Remove** on the
topic's cards sends those of it that are in the topic to Recently deleted as one
thing. The next unlock clears
media a cut-short job left behind.

The commands for all of this are `new_practice_set`, `save_practice_plan`,
`replan_practice_set`, `write_practice_set`, `save_practice_set_card`,
`add_practice_set`, `preview_practice_deck`, `add_practice_deck`,
`practice_deck_progress`, `remove_practice_batch`, `undo_practice_answer` and
`recheck_practice_card`.

Practice does not make sound or video (it plays what a deck brought), and the
assistant cannot mark a case or open one, because a case asks its questions of
the person.

## Notifications

One service, one call, from anywhere in the interface:

```ts
import { notify } from './lib/notify.svelte'

notify.success('Calendar refreshed')
notify.error('Your journal is not being saved', {
  body: 'Every attempt for the last minute has failed.',
  reach: 'user',
})
```

The caller says **what happened** and **how far it needs to reach**. It does
not say where the message is drawn, because that answer depends on things no
call site can know — whether the window is in front of the user, and whether
this machine will let the app post to its notification centre.

`reach` is the whole design and there are two values. `app`, the default,
means the message is about something the user is looking at; it never leaves
the window. `user` means it has to reach a person who may not have this app
open at all — their writing is not on disk, a subscription they rely on has
stopped answering — and it is the only reach allowed out to the operating
system. Defaulting to `app` is what stops a chatty background task becoming a
chatty notification centre.

From there the routing (`ui/src/lib/ui/notify-policy.ts`) is four rules:

| | window focused | window not focused |
|---|---|---|
| `reach: 'app'` | toast | toast |
| `reach: 'user'` | toast | OS notification |

with two refinements. A `reach: 'user'` notification carrying a **button**, or
one meant to **stay until dismissed**, goes to *both*: the OS banner has
nowhere to put a button and a notification centre retires banners on its own
schedule, so the banner is the summons and the toast is the thing itself. And
when the OS channel is unavailable — permission refused, no notification
daemon, an old webview — everything falls back to a toast, which is waiting in
the window when the user returns. Degrading is the normal case, not the error
case.

**Every platform the app runs on.** The packaged app posts through
[`tauri-plugin-notification`](https://v2.tauri.app/plugin/notification/), which
is one API over UserNotifications on macOS, the XDG notification service on
Linux, WinRT toasts on Windows, and the phones'. The interface running in a browser on its mock backend (`make ui`) posts
through the web Notification API, so the routing above can be exercised while
the interface is being designed. Where the plugin cannot say that a
notification was clicked, the shell posts it itself (`jatayu-app/src/notice/`):
on Linux and Windows a click opens what it is about while Jatayu is running,
falling back to the plugin if the Windows toast cannot be raised. It goes to
the window of the app it is about, if that is open. On a Mac a click brings
Jatayu forward.

**A timed reminder is told ahead of time.** It is a `Notification` that carries
its moment (`at`), built by the same function when the moment comes and for the
list a phone schedules for the next three days: tasks, deadlines, events and
medication doses. A phone recognises one by its key and moment, so it is shown
once. An iPhone tells the computer what it holds and is not pushed it; an
Android phone schedules as well, the computer goes on pushing, and whichever
arrives second is dropped. The Android phone says what it
scheduled too, and when a task is finished, moved or deleted on the computer
with the app closed, a silent push has it cancel that alarm. A dose held by a paired phone begins "If you haven’t
taken it yet.", since it may have been logged elsewhere. On a phone that keeps
its own vault, "this computer" means the phone too; no stored setting changes.
Times in these follow a 12- or 24-hour clock kept in the vault.

**Every notification opens what it is about.** A tap goes to the first of these
that there is: the question it asks, ready to answer; the place it names itself
(`Notice::opens`); its chat, read again; the record its key names, such as the
task or the event; or else itself in [Activity](#activity), with all its words.
One table decides (`jatayu_core::notice::address_for_key`), the page has a twin
for what it posts itself, and one fixture tests both. No notification opens `/`,
which shows nothing, and one with no address at all opens Activity →
Recent. A row there has **Open** for the same reason. The titles say what a
notification is — "Delete this?", "Message from Jatayu", "Rescheduled for you" —
and never only "Jatayu". See `docs/plans/notifications-that-open.md`.

**A tap says why.** A push and a desktop notification end their address with
`&from=<notice id>`, unless it opens Activity or the notice already or would
pass 500 characters. An older build ignores it. The thing opens as before, and a
toast gives the notice's title, its words and what is expected: "Needs your
answer." or "Nothing for you to do.", the latter not said of what failed or is
urgent. **Show in Activity** opens it there. It stays eight seconds, or twenty
when an answer is wanted. Mail and events that open their own message or
event get none, since they explain themselves; a notice no longer kept gets
none; macOS cannot say which of its notifications was clicked. The words wait
for the vault to be open.

**No notification has an empty body.** Where a lock screen may not show a
notice's words, or there are none, it says a phrase of Jatayu's own, never the
content's: "Needs your answer." when it asks, "New message." for mail,
"Reminder." for a reminder, else "Open Jatayu to read this." A phone set to hide
words says "Something new in Jatayu.", and one that cannot open a push says
"Open Jatayu to see what this is." Each sentence has one cause, listed in
`docs/relay.md`. An empty body could be left showing the relay's own "You have a
new notification.", which says nothing and cannot be diagnosed.

Permission is asked for **lazily**, the first time something genuinely needs to
reach a person who is not looking — never at startup, where a system prompt
over a window nobody has read yet gets a reflex "no" that then sticks.

**The Rust shell can raise one too.** It does work the interface never sees —
refreshing subscribed calendars on a timer — and before this the only thing it
could say about a result was a log line. `jatayu_app::notify` emits a
`jatayu://notify` event; the interface consumes it and applies exactly the
routing above. That is the point of one service rather than two: the rule
about not putting a banner over a focused window is written once.

Distinct from `Notices.svelte`, which stays. A **notice** is a *condition* that
is true right now and is shown for as long as it holds — a conflict awaiting a
decision, a read-only vault — so it takes space in the layout. A **toast** is
an *event* that has happened, so it floats over the layout and leaves. Putting
an event in the banner would make the window jump under someone's cursor;
putting a condition in a toast would let it expire while still being true.

## Activity

One record of what happened and what is expected of you, behind a bell beside
**?** at the top right, with a dot when something needs an answer or is new. On
a phone it is the first row of **More**, with the count, and More carries the
dot. `G` then `V`. It is a full view like Settings, not an app: nothing to
create, pin or switch off. It replaces the Activity page of Settings, the
Assistant's dot, and **Needs you** and **What Jatayu did** in its sidebar.

| View | Is |
|---|---|
| Recent | Needs you, answered in place; what is being worked on; the record by day |
| Notifications | every notification, one a row |
| Changes | what Jatayu changed, with Undo, and what was done with mail |
| Background work | the next check, watches, research and routines, with Stop and Delete |
| Security | when Jatayu was used, and what decides who can get in |

In Recent, three or more neighbours from one chat, tool or source are drawn as
one row that opens in place, never one that failed, asks, is urgent, deletes or
sends. Folding is drawing only. An opened row, beside the list or over it on a
phone, shows what happened, what is for you to do, each part with **Open** and,
while the change is kept, **Undo**, and where you were told. Search and the
filters (app, Failed) look through 2,000 rows at a time and say how far they
got. Old addresses (`settings=activity&part=…`, `notice=<id>`) still open it.
Opening it marks seen what is drawn, only while somebody is looking, and never a
notice that may still be on its way to a phone or a call.

**The record** is one table, `activity` (schema 21). The time, the kind and
whether it failed are in the clear; the rest is sealed. A row keeps words, not
references: the name a thing had, the device's name then. It keeps the names of
what was deleted and none of the contents. It is written by whoever does the
thing, never fails or delays it, and is not announced as a change. Kinds: a
notification; finished background work, a routine's run or a change Jatayu made;
a chat turn that wrote or sent; another AI tool's call that wrote or sent; a
batch a mail rule moved (senders and counts, never subjects); a stretch of use;
a security event. A notice, run or job lends its row its own id, so saving one
again changes the row. Work is at the moment it ended, use at the moment it
began. On the first unlock after updating, what the vault still
keeps of notices, runs, jobs and changes becomes rows.

**When it was used** is one row a device for each stretch, ended by ten quiet
minutes. Opened, it lists by the minute which apps were on screen, any quiet of
two minutes or more, and what was added, edited, deleted, sent or exported. A
command says what it did on its own row (`records:`), and every destructive one
must, or say why not. A security event (unlock, wrong password, device, sharing,
access for other AI tools, export, backup destination, account, connection, AI
key, Activity cleared or shortened) is written where it is decided, worked or
not. While the vault is locked it waits in `held-events.json` beside
`vault.json`: time, kind and device, at most 64, owner-readable only, never in a
backup. The page says what this cannot show: who was at the keyboard, what was
only read, or a change made to the files by somebody who knows how.

**Keeping it.** Forever by default; **Settings → Security → Activity** shortens
it to a year, 90 or 30 days, or clears it. Clearing keeps the security rows, and
nothing goes to Recently deleted. It is left out of an export. The whole app
reads it, and Jatayu in a chat (`list_activity`); another AI tool never does,
and it is refused to a turn kept from any part of the app.

The commands came with protocol 7. A newer app against an older computer says to
update it, and still shows Changes and Background work. See
`docs/plans/activity.md`.

## Tracking

A journal is prose, and prose does not aggregate. "Slept badly again, took
the ibuprofen around eight" is the sentence you want to write and exactly the
sentence nobody can plot. So a journal can also carry a handful of **trackers**
— the numbers a day produced — and they sit as chips under the entry's
heading, one click each.

Four kinds, chosen to cover what a day actually leaves behind:

```
  Check    a habit          done, or not done yet         Floss
  Dose     medication       how much, one reading each    400 mg, twice
  Scale    a symptom        how bad, out of ten           Headache 6
  Amount   a quantity       minutes, pages, glasses       30 min
```

They look like four different things and are stored as one. A **reading** is
a tracker, an instant and a single `f64`; the kind changes how the interface
*collects* that number and how a chart should *aggregate* it — count, sum or
mean — and changes nothing about how it is written down. One numeric column
and one timestamp is what makes "average pain by weekday", "current streak"
and "minutes exercised per week" ordinary queries rather than four parallel
schemas each needing their own.

A tracker is a **record of its own**, like a library kind — not a field
inside one journal. It was the latter for a while, on the argument that "what
am I tracking" is a setting of the journal, and that was wrong in the one way
that mattered: it made a tracker *belong* to one, so "meditate" had to choose
between the work journal and the personal one, and a habits view had to reach
through every journal to find anything. What stays on a journal is the only
part that really was a per-journal setting — which chips that page offers,
checked in its settings.

Both halves are sealed. A tracker's *name*, its unit and its targets are as
private as the entries beside them; the readings are a table of their own,
because there are thousands of them and their whole purpose is to be scanned.
The database says tracker `7f3a…` was `500` at 08:12 on the 14th and never
what `7f3a…` is.

### A target is a bound and a period

A tracker can carry **targets**, each a minimum, a maximum or both, over a
day, a week, a month, a quarter or a year: *at least 3 days a week*, *at most
1h a day*, *between 1h and 2h a week*, *at least 12 a year*. A target counts
either the tracker's own value over the period — minutes summed, a severity
averaged — or the **days** in it with something recorded, which is what "run
three times a week" means: a short run and a long one are both a run. A check
only ever counts days.

This replaced two fields that could not say most of that: a daily amount that
drove the ring on a chip, and a cadence of times per period. A tracker saved
before targets still has both in its sealed payload, and they are read back
as targets — the cadence first, since it drove the streak — so nothing
recorded against them changes meaning.

Periods follow the calendar rather than rolling: this week starts on the
week's first day and this year on the first of January. The period you are in
the middle of is never counted as a failure, unless it has already passed a
maximum, which cannot be undone. And a limit is honest about missing data: a
closed day with no reading of a hand-recorded tracker is *unrecorded*, not a
day you stayed under an hour of TV, and it neither extends a streak nor
counts against one. The arithmetic lives in `ui/src/lib/trackers/habits.ts` with a
test beside it, because every way it can be wrong is a discouraging number
rather than an error.

A tracker that follows a [measure](#numbers-an-app-measures) is judged over
the period's points and not over its days: the median, the sum or the mean of
its meetings, as the catalogue says. A week's median pace is not the sum of
seven days', nor the median of them. A period with nothing measured is short
and not kept, never a nought that happens to be under a limit. Such a tracker
earns no Karma unless you give it points yourself, on a target. A loudness
cannot have a target at all.

### Recording something there is no chip for

A structured note is only worth making if making it is cheaper than writing
the sentence. "Spent an hour in the pool" takes four seconds; a trip to a
settings dialog to define a Swimming tracker before you can record the hour
takes a minute and does not happen — so the number is never recorded, and
"did my mood improve after pool days" stays unanswerable forever.

So the tracker is created **by** the act of recording. A plus at the end of
the strip, one field, one Enter:

```
  swim 60min          60 minutes, of a thing that did not exist yet
  mood 7/10           a severity out of ten
  floss               done
  ibuprofen 400mg     400 mg
```

The name is matched against what already exists first, case insensitively, so
`swim` on Friday finds the Swimming made on Monday rather than starting a
second history. Only an unmatched name creates, and what it creates is read
off the line — a time unit becomes minutes, any other unit an amount in that
unit, `n/m` a scale out of m, and a bare name a habit.

A **dose is never guessed**. A dose and an amount store the same number and
differ only in how a day adds up, so guessing wrong is invisible until a chart
is drawn; `400mg` is an amount in mg, which is true, where a dose is an
interpretation. Promoting one is a click.

The line above the button is what teaches the grammar. A hint says what is
possible and gets read once; the preview says what *this* line means and gets
read every time — `New tracker "swim" (in min) — 60` is the only moment a
wrong guess can be caught before it is made, and a bare number gets
`No tracker named in that` rather than being logged against nothing. Nothing
typed is ever swallowed, exactly as an unrecognised quick-add token stays in a
task's title. Two lazily made trackers that turn out to be one thing are
**merged** into one, which keeps both histories.

### `at` is optional, and that is the point

A reading always knows its **day**. It only sometimes knows its **minute**.
Checking off "flossed" while writing up yesterday evening records something true
about yesterday and nothing whatever about 23:04, so nothing is invented:
recording on today's page takes the clock, recording on a past page takes the
date and no time at all, and either can be corrected afterwards.

That distinction is worth a nullable column because it is the first
interesting question anyone asks of this data — *when* do the migraines
start — and a defaulted timestamp would quietly poison the answer. An
hour-of-day query says `WHERE at_us IS NOT NULL` and means it.

### On the calendar

A tracker can opt in to being drawn, per tracker rather than per kind, because
the question is whether the *time* on it is real. A migraine at 14:20 belongs
on a grid; "flossed", checked off at bedtime for the whole day, is a pin at an
hour that means nothing.

```
  tracked span     a hairline rail, the tracker's mark    45 min run, 07:00–07:45
  tracked moment   a pip on a rail down the day           400 mg, 08:12
  undated reading  a chip in the all-day band             sometime on Tuesday
```

Only a quantity measured in time has a length — a 500 mg dose is a moment
however it is measured — so those are the only readings drawn as rectangles.
Everything else is a mark, which is also why they do not go through the lane
packer: a dose does not clash with your ten o'clock. Readings are records of
what happened, drawn beside your blocks.

The honest limit: a reading is not a `TimeBlock`. It cannot be dragged, and it
does not count towards "where did my time go" — that is still what booking
time is for. A run that should do both is two records.

### Specifying it

Journal settings (the cog beside a journal, or right-click) is where both
halves live: the journal's name, symbol and colour, and which of the vault's
trackers it draws — the check beside each row. A tracker is a name, one of four
kinds, an icon and a colour, with the fiddly fields — unit, usual amount —
appearing only once a kind that needs them is chosen, and its targets written
as the sentences they read as. There is also a shelf of ready-made ones, because
answering five questions before recording anything is how a good feature gets
abandoned at the form.

The icons are a second set from the one the rest of the interface uses
(`ui/src/lib/trackers/tracker-icons.ts`): solid rather than stroked, in the tracker's
own colour. Chrome icons are drawn to sit quietly beside
text; a tracker's icon is a target you hit twice a day with twenty others
beside it, and line icons lose that fight at 18px.

Tracking needs a backend that can hold readings, so the interface reads
`capabilities.trackers` and hides the whole feature — including the settings
that define it — on a backend that cannot. Both shipped backends can; the
check exists so that the next one need not.

### Numbers an app measures

Some numbers nobody types in: how fast you spoke, how long you slept, how many
tasks you finished. What can be measured is one table in code
(`measure/catalogue.rs`): a key, a name, a unit, how several values become one,
the range a value can be in (one outside is dropped and logged, never moved to
the edge), whose data it is, and whether the assistant may bring it up unasked.
So a unit or a way of adding up is said once.

Whatever reads a tracked number, readings checked off by hand included, can
ask for **points**: a value, its day and, where known, its time, how it was
measured, what was true then, and what it came from. There is one door,
`Vault::measured`, and a day's, a week's or an experiment's number is worked
out from the points when asked. Nothing summarised is stored, so nothing goes
stale when a meeting is left out or a record corrected. Two values had by
different methods never go into one number, and a chart starts a new line
where the method changes.

An app that already keeps its own records, such as Health or the Tasks app, has
its points worked out from them, and nothing is copied. An app with nowhere
else to keep its numbers writes an **observation**: one sealed row for one
event, with all its values and what was true at the time (microphone, call
application, group size, recurring meeting, computer, recogniser, language,
and whether it was a room or a call). One row an event because those numbers
share a time, an origin and conditions, and are written and deleted together.
A condition that is absent is unknown, and two unknowns are never taken for
the same. Meetings is the only app that writes them. Another one needs no table
of its own, and no other code: it adds its rows to the catalogue and hands the
store an `Observation` with the record it was made from. A row says all that
the rest needs to know about its number: that it is observed, what one event
is called, which conditions tell its events apart, the condition it means
something only within (a loudness, one microphone), and whether it is offered
at all. So a number judged on a sensor of its own is kept from being mixed
with another's by its row, wherever it is summed, drawn, judged or compared.

A tracker can **follow a measure**, narrowed by `only`: pace in one-to-ones,
loudness on one microphone. Several can follow one measure and read the same
observations. In the rows the charts are built from, such a day already holds
what it comes to, so nothing adds up words a minute. The Meetings measures the
interface offers are followed with one press, and the **How you speak** card
on Home draws them with no tracker at all: a dot a meeting, which opens it,
and a line through each day's median (each week's over a long stretch),
narrowed to a microphone, to one-to-ones or to one recurring meeting. Loudness
is drawn for one microphone at a time, as the difference from your usual on
it.

A tracker whose source this version cannot read, made by a later one, is kept
word for word. It is listed with a note that the app is out of date, has no
values, cannot be saved over, and earns and costs nothing.

### Who may see a number

A tracker's name says as much as its number, so a caller sees one only with
both Trackers and the domain its measure reads: time spent and tasks finished
read Tasks, things finished read Library, how you spoke reads Meetings,
workouts and Health figures read Health, and screen time reads Screen time. To
a caller without it, the tracker is not there. The same rule is applied by
`tracker_days`, targets, goals, experiments, plans, briefs and the assistant's
tools, from one value (`Access`) made from a connection's scopes, so that no
command has a rule of its own. An assistant speaking first, in a brief, a
digest or a dream, is also never told a score.

## Areas, goals, and where the week went

Four apps record what happened. None of them can say what it amounted to.
The Tasks app knows a project took nine hours and not that the nine hours were
*work*; the journal knows you wrote every evening for a fortnight and not what
you were writing *towards*; the calendar knows Tuesday was full without
knowing which part of you filled it. Answered by project, "where did my week
go" is a list of jobs. It is not a life.

So there are two records above all of that:

```
  Area ──── Goal ──── (anything: a project, a task, an hour, an entry)
 (Family)  (Vera rides without stabilisers)
```

An **area** is a part of your life: family, work, health, yourself. A
handful of them, changing about once a year, and they are the axis every
balance chart is drawn against. A **goal** is an outcome under an area, with a
status and a soft horizon. There are as many as you like and they get done or
dropped. Folding the two together would mean either a permanent goal or an
area that finishes, and neither is a thing. A goal moves to another area from
its menu, from the Area field on its rail, or from the header of its own page.

In the Tasks app, picking a goal lists the **projects filed under it**, the way
picking a project lists its tasks; a project picked from there opens its own.
"What this is all for" is still the page of every goal, grouped by area.

Areas were called **roles** earlier on, and storage still uses the old word:
the `roles` table and `goals.role_id`, the `role` in `purposes.purpose_kind`,
the AEAD label `jatayu.role.v1:<id>`, and `roleId` and `"type": "role"` inside
sealed payloads, which still read. Exports that spell it that way import as
they always did.

**Neither of them is a project.** A project is a body of work with tasks
under it; a goal is the reason work exists. Most goals have no project at all
— "read twelve books this year" is a shelf, "meditate daily" is a tracker,
"write more" is a journal — which is why goals are not a level above projects
in the Tasks app's tree. Three quarters of them would never reach it.

### One pointer, on everything, never required

A **purpose** names a goal, or an area directly. The second is not a degraded
case of the first: a great deal of family life serves no particular outcome
and is still the thing you most want counted. It sits on a project, a
task, a block of time, an entry, a shelf item and a tracker, and it is
optional on all of them — an interface that demanded one on capture is an
interface people stop capturing into, which would cost the vault the very
records the reports are made of.

A subscribed **calendar** takes an area rather than a purpose. A work feed is
work, and the forty meetings on it are not each yours to file; one click there
attributes a year of somebody else's claims on your time, which is the
cheapest large win in the whole report.

Purpose **inherits**: a block's own, else its task's, else that task's
project's. Set it once high up and everything under it is attributed, which is
what keeps the pointer from being a chore. So the highest-value place in the
application to file something is a project's right-click menu, and the todo
app's list can group by goal — which buckets by the *resolved* purpose, so a
task under a filed project appears in that project's section.

### How a goal knows it is happening

A goal measures itself through the trackers filed under it, and a tracker
need not be one anybody records. Its **source** can be *time* — actual minutes
of blocks whose purpose resolves to the tracker's own goal (or, filed under an
area, to that area and all its goals) — or *finished*: things got to the end
of on a shelf, a re-read included. Those readings are worked out by the core
at query time, from the blocks and the library's log, through the same
`tracker_days` every chart already reads; nothing is stored, so nothing goes
stale when a block is moved, and the vault refuses a reading written against
one by hand.

So "an hour or two of piano a week" is a target of *between 1h and 2h a week*
on a derived tracker of time filed under *Learn piano*; "twelve books this
year" is *at least 12 a year* on one counting the Books shelf; and "no more
than an hour of TV a day" is *at most 1h a day* on a TV tracker you record.
A goal's detail rail has a **Targets** section that makes these from the goal
outward, and draws each against its current period — with pace for a month or
longer, since "5 of 12" means nothing without the date. The goal's row in the
Tasks sidebar carries its first target as a small meter.

### Experiments, by meeting

An experiment on a goal compares the trackers that answer it before a change
and during it. For most, workouts among them, that is one value a day. An
observed measure, such as how you spoke in each meeting, is compared event by
event: every meeting is drawn, and before and during are medians over
meetings. **One measure decides**, named when the experiment starts (the first,
if none is named), so that the answer is not whichever number happened to
move. The others are shown as also looked at, and only the deciding one's
shortfall makes the result inconclusive.

Meetings on one day are alike, and three after one bad night are one night's
evidence. So a side needs 10 meetings on 10 different days before anything is
said, and the change is not tested as if each meeting were independent.
Instead it is set against your own past: how far the median moved between
neighbouring stretches of the same length, back over two years, giving "a
change this big came up in 2 of your last 14 such stretches". That takes
seven stretches in a row, each with at least 5 meetings on 3 days: about five
months of meetings for a trial of three weeks. With less, the numbers are
shown and called too few (`measure/compare.rs`). An experiment decided by such
a measure cannot start with fewer than ten days before the change.

Only like is compared: the one method both sides have most of, and for
loudness one microphone heard on both. The same change is also given within a
kind of meeting seen at least three times on each side (the same recurring one,
or the same size). And what else differed is said beside it: the microphone,
the method, how many people, room or call, and morning or afternoon, when the
share of one moved by 20 points or is unknown for that many.

### Home

The first app, and the one that owns no records at all. It spends its whole
life asking the other four domains what happened, on behalf of whatever cards
its owner has put on the page.

It was four fixed panes — Today, This week, Goals, Habits — and each of them
was somebody's guess at what mattered. The guesses were not bad; they were one
guess for everybody. The person keeping a medication log and the person
keeping a reading list were shown the same four screens, and neither could put
the one number they open the application for at the top of it. So the panes
are **cards** now and the page is a grid you fill yourself: **Add a card**
offers a catalogue filed under what each is about, and **Arrange this page**
gives a width per card and drag to reorder. The same actions are on every
card's right-click menu, so none of it is mouse-only.

```
  Today             brief · priorities · today's events · tasks for today
  Your time         where the week went · share of your week · quiet areas
  Goals             goals under way · goal count
  Habits, trackers  streaks · tracker by day · tracker over time
  Tasks             tasks this week · task count
  Each app          meetings, mail, people, health, money and the rest
```

Two rules keep this from becoming a wall of numbers nobody reads. The first
is editorial and was inherited from the four panes: **nothing is on the
catalogue that does not change what somebody does next**, and where a card can
be acted on it is — the habit chips log a reading, the goal meters open the
goal in the Tasks app, the clock stops. The second is mechanical: every widget
declares what it needs from the vault, the needs of whatever is actually on
the page are unioned, and nothing else is fetched. A page of three stat tiles
costs three counts; add a heatmap and it costs four months of readings, and
only then.

Two of the four panes did not become widgets, and both left for a better
address rather than being dropped. **Goals** are edited in the Tasks app,
beside the tasks that make them happen — they had been three panes away from
the work, so filing something under one meant remembering its name in another
app. **Areas** are defined in Settings, under About you, with the rest of what
the vault knows about its owner: an area is not Home's data, it is a
standing fact about the person that four different apps file things under, and
Home was only the app that happened to draw it first.

The layout is kept in the vault, so a page arranged on the laptop is the page
you get on the machine under the desk and on a phone. It is one sealed record
(`jatayu_core::board::Boards`) holding every page of cards that has been
arranged, and the assistant can read and rearrange them. See
[`docs/plans/layouts-in-vault.md`](plans/layouts-in-vault.md).

**Custom cards** are the exception to the editorial rule, on purpose: a quote,
a poem, a picture, whatever somebody wants to look at. One is written in HTML
and CSS, by its owner in an editor with a live preview or by the assistant when
asked ("put a line of Rumi on Home each day"), kept in the vault as a record of
its own (`jatayu_core::board::custom::CustomCard`), and placed on any page of
cards by its id, an app's own pages included. It is drawn in a frame that runs
no script, opens no link and hears no pointer, and loads nothing but pictures
from Files and the app's own typefaces. What the HTML may hold is one allow-list
in Rust (`jatayu_mail::custom_card`), applied each time a card is read to be
drawn; what it leaves out is said, in the editor and in the assistant's answer.
The theme reaches the frame as CSS variables, so a card is right in all twelve.
An element with `data-show="daily"` shows one of its children, the next one each
day. Deleting a card takes it off every page and puts it in Recently deleted.
See [`docs/plans/custom-cards.md`](plans/custom-cards.md).

The week is drawn as **bars from a common baseline, one row per area** —
not a stacked column per day. That is not taste. The question is "how much of
my week went to each of these", which is a magnitude comparison across
categories; a stack answers "what was Tuesday made of", which is a different
and lesser question. It also settles a real accessibility problem: area
colours come from the journal palette, and two of its eight hues separate well
for normal vision and badly for protanopia. In a stack, colour is the only
identity channel and that would matter. Here every row carries its own name and
icon, so the colour reinforces rather than carries.

The bar is what you **recorded**; the hairline beneath it is what you
**planned** — the comparison the whole planned/actual split exists to make.
Meetings from subscribed calendars are a paler segment after a gap, counted
beside your own record and never added to it: an event is somebody's claim on
an hour and a block is your record of one, and summing them double-counts
every meeting you also logged.

Two things are drawn that a tidier report would leave out, and both are the
point. **Time filed against nothing** gets its own row, however large: most of
a life is not booked, and a chart that dropped that share would be flattering
rather than useful. And an **area with nothing recorded** keeps its row at zero,
because its absence is the finding.

Which leads to the one thing this app can say that no other can: *an area with
an open goal and nothing recorded against it for a fortnight.* Working that out
means reading the journal, the Tasks app, the calendar and the shelf, and no
single app sees all four. It is a card of its own — *Quiet areas* — said
plainly, and never as a notification.

### Mail, meetings and people

Eight cards count the inbox and the calendar over a window of 7, 30 or 90
days. **Mail**: who sends you the most, how much arrives a day or a week, and
what kind it is. **Meetings**: what takes your calendar time, ranked by the
hours each event took, and how many hours a day or week are spent in meetings.
**People**: who you meet with most, who you write to most, and the two joined
into one list of who you are most in touch with. A ranked card is a table
with a thin bar in it, because every row is a name worth reading and carries
two or three figures. A sender or a person opens the mail app on a search
for them.

The counting is in Rust (`jatayu_core::insights`) and not a query, because
everything it hangs on is sealed: who a message is from, what a meeting is
called, who was invited. The window's records are decrypted and walked once.
The window keeps that bounded, and each distinct window on the page is one
read. Two mail cards at a month cost one read, not two. A ranked list cannot
be cut out of a longer one the way a day-by-day series can.

The rules are where these cards would otherwise lie:

- **Spam is left out. Trash is not.** Mail deleted unread was still sent to
  you, and the sender who fills the Trash is the one most worth knowing about.
- **Only busy, timed events count.** An all-day event is a label on a day, a
  cancelled one did not happen, and a "free" one was put there so it would
  block nothing. The same meeting on two calendars counts once. Two meetings
  at the same hour are one hour of your day. Hidden calendars are left out,
  as they are in the calendar view.
- **A newsletter is not a person.** A sender whose mail is mostly newsletters
  or notifications is left out of the people lists, unless you wrote back.
- **An all-hands is not time with anybody.** Meetings with more than eight
  other people still count as time on the calendar. They do not count as time
  with each of the forty colleagues in them.
- **You are left out.** "You" means every account's addresses, the names your
  identities send as, and the profile's name. Calendar feeds usually name an
  attendee rather than give an address, so you are matched by name as well.
- **A name joins its address only when there is one.** If "Ana Lima" appears
  beside exactly one address, she is that address. If a name appears beside
  two addresses, it is two people, and no join is guessed.

### What is refused, and what is not

Deleting an **area** is refused while any goal still points at it. That is the
opposite of every other parent in the vault — a shelf takes its items, a
project takes its tasks — and the difference is deliberate. An item is *made
of* its shelf: without the kind it has no fields, no verbs and nowhere to be
drawn. A goal is not made of its area in that way; it is a thing you wanted,
with a year of attributed hours behind it, and one click on a sidebar row is
the wrong distance from losing all of that. The store counts first and says
how many are in the way, so archiving can be offered instead — which is what
somebody reorganising their areas actually meant.

Deleting a **goal** is allowed, and what pointed at it is left alone. An
unresolvable pointer already reads as no purpose at all, so a block whose goal
is gone reports as unattributed; rewriting every task, block, entry and item
that mentioned it would be a great deal of writing to make one report row
shorter.

And there are **no default areas**. The library seeds its shelves on unlock,
because a list of what people read is a guess. A list of what a life is made
of is a claim, and an application that wrote one unasked would be telling
somebody who they are. The empty screen offers a handful behind a button, and
somebody who deletes the lot never sees it again.

### The pointer is a side table

Two columns on `tasks` would obviously be faster to read. They are not
possible. Every step in the schema is additive and idempotent, because the
recorded version only advances once all of them land — so a process that dies
between a step's commit and that final write replays the step on the next
open. `ALTER TABLE … ADD COLUMN` cannot be written idempotently in SQL both
engines accept: Postgres has `IF NOT EXISTS` and SQLite does not, and a step
that differs between the dialects is exactly what the drift guard exists to
prevent.

So the pointer lives in `purposes`, keyed by `(record kind, record id)`,
holding a row only for records that carry one — which, given inheritance, is a
handful of projects and almost nothing else. The sealed payload stays the
source of truth; this table is an *index* over what those payloads say, in the
same sense `entries.local_date` is. Reading one task never touches it. Only
the reports do.

`time_by_purpose` then resolves the whole inheritance chain in one grouped
scan over clear columns, so a year of blocks costs an index scan and opens no
ciphertext at all. What the file can say is that goal `7f3a…` is active under
area `91c0…` and took three hours on Tuesday. It cannot say that `91c0…` is
"family".

## Layout

`jatayu-core` has no UI, no platform and no async runtime. That is what lets
the same logic back a desktop shell today and a mobile one, and it is
why the whole test suite runs on a machine that cannot build a GUI.

`jatayu-assistant` stands on it: the tools, the prompt, what is on screen,
the digest a brief is written from and the dream. The core cannot name it,
so a record never depends on what the assistant does with it, and editing a
tool or a prompt does not rebuild storage.

`jatayu-service` is the middle. Every one of the things a vault
can be asked to do is an entry in one table there, run by name from JSON. That is what
lets the same command bodies back this window, a server answering three
machines, and a mobile shell — and it is why the interface's own client
is *generated* from that table rather than written beside it.

## Talking to it

### One conversation

The Assistant app opens on the last everyday chat rather than a blank one, and
it goes on until you press **New chat**. It used to start a fresh chat every
session, which made it something you asked one question at a time and then
lost — and made "what did we decide yesterday" a trip to a history list.

A chat months long would be a bill months long if the model were sent all of
it, so it is not: each turn sends the recent part of the chat (the last eighty
messages or so, and never more than about sixty thousand characters of them),
and the model is told when the start has been left out. Messages from an
earlier day are dated, on screen by a divider and for the model by a line, so
a week of mornings is not read as this morning's talk. What has to survive
longer than that is what its [memory](#who-it-works-for) is for. The vault
keeps every word either way; this is only what is read back, and the model can
search and read further back in the chat it is in.

A new chat is called by the start of its first question, and a moment after
the first answer the Fast model gives it a short name (`agent/title.rs`). It is
sent what you said, and never the answer, which may quote your journal or your
mail. You can rename a chat from its title, or its menu in the list, and a name
you gave is never written over.

**Delete a chat** from the ⋯ over it, or from its menu in the list. For many,
**Select chats** turns the list into checkboxes; All is every everyday chat, and
leaves out the pinned ones and From Jatayu unless they are picked by hand. They
go at once, into Recently deleted, and one Undo brings them all back; a pinned
chat is asked about first. A chat with a reply still being written, or one being
talked in, from any window or phone, waits until that is over. More in
[deleting-chats](plans/deleting-chats.md).

**Pinned chats** are kept apart from the everyday ones for one subject, such as
Fitness or Health. Pin a chat from the pin button over it, or from its menu in
the list, with a name and an emoji; pins sit in a row of icon buttons over the
Assistant, in the order they were pinned, after **Recent** (the everyday chats)
and **From Jatayu**. On a phone, press the chat's title. Nothing Jatayu says
unasked goes into a pinned chat. The results of research, a watch or a project
started in one do come back to it, and a question from outside the Assistant
(the command bar, Help, a plan, a call that belongs to no chat) goes to the
newest everyday chat. The reasons and the code are in
[pinned-chats](plans/pinned-chats.md).

Jatayu writes to you in one chat a week, titled "Jatayu · week of …", not one a
day: a chat a day left a list of chats with two lines in each. It has its own
button beside the pins, though it is not pinned. Pin it and it is yours, and
Jatayu begins another.

### What it can see

With every message from the rail goes **what is on screen**: which app, what
narrows it (the mailbox, the project, the shelf, the week), what is open (the
email, the draft being written, the task in the detail rail, the selected
event or block of time) and what is typed in the search bar. The line over the
message box says what that is — *Mail › Re: the budget review* — and clicking
it leaves the screen out of the next message.

It travels as **references, not prose**: a kind and an id per record, never
the title. The service looks each one up and writes the paragraph the model
reads, which buys three things the old one-line sentence could not:

- **Ids the model can act on.** "Reply to this" goes straight to the open
  thread's latest message, rather than to a search for its subject that finds
  the wrong one whenever two threads share it. The model is told the ids are
  real, which is the one exception to the house rule that it must look an id
  up before using it.
- **The mail gate holds.** A thread is described only if the assistant's own
  `read_thread` would have been allowed to read it — the same function decides
  both. Open an email in an account the assistant may not read and it is told
  that something is open there and that it may not see it, with no subject,
  sender or id.
- **A stranger's words are labelled.** A subject line and a sender's name are
  written by whoever sent the mail, so they arrive quoted, on one line, and
  marked as theirs — the same rule the mail tools follow — rather than as
  part of the system prompt's own voice. And an open email counts as mail the
  model has read: opening an address it put together later in that turn stops
  to ask first, exactly as it would after `read_thread`, because a model that
  has read a stranger's words can be talked into sending them somewhere.
  **Ask before opening unfamiliar web addresses** (Settings → Web search),
  switched off, drops that card while you are in the conversation.

A reference the service cannot read — a kind of record a newer interface knows
about and an older server does not — costs that reference, never the message.
Each app says what it shows from its own store, through one entry in
`ui/src/lib/apps.ts` that an app cannot be added without.

### While it works

A turn that searches twice, reads a page and checks a forecast takes the
better part of a minute, and the rail used to show three dots until the first
tool card appeared and then nothing at all — so a turn that was working and a
turn that had wedged looked exactly alike. Now a running turn always ends in
one line saying what it is doing and for how long: *Thinking*, *Searching the
web for "…"*, *Reading bbc.co.uk*, *Waiting for your answer*, with the seconds
beside it. The words come from the tool's name — `list_tasks` is "Listing
tasks" while it runs and "Listed tasks" once it has — rather than from a table
that would go stale the first time the catalogue changed; the few tools that
reach outside the vault say what they reached for.

For anything that takes more than a couple of steps it lays out a **plan** —
a short checklist that checks itself off as it goes — and once the turn is
over, a long list of steps folds under one line ("Worked for 18s · 5 steps")
so the answer is what is left to read. A model that streams its reasoning
(most local ones do) shows it folded under the turn; it is not kept.

**Stop** is where Send was, and Escape does the same. What it had said and
done is kept, a question it was waiting on is withdrawn as though declined,
and the box stays writable throughout, so the next question can be typed
while this one is answered.

### Answering aloud without keeping you waiting

A turn is over after 0.6 s of quiet if what you said sounds finished, and 1.2 s
if it does not. The words are recognised at the first pause, inside that wait,
and if you go on they are heard again with the rest. A cough, an "um" or the
room's own echo over a reply holds it up only until the first pause.

Tools that only look something up run together when the model asks for several
in one step, up to six; a change, or anything that asks you first, still runs
alone and in its place. The few words said while it works ("Let me check your
calendar.") are made while it is only listening, and left out if they are not
ready. The first words of a reply are said from its first comma, and
Zonos3-mini is heard while it is still speaking the rest (not yet from a model
server, which sends a clip whole).

What you say as soon as you press the key is kept. The noise filter and the
speech detector hear a moment of quiet before the microphone, so that neither
takes your first words for the room; the microphone opens before the
speech model or the server is ready, and the card says "Listening" only once
there is sound.

To another device, speech goes in pieces: as Opus to a computer, and as 24 kHz
samples to a phone or a browser. A device says what it can take, and an older
one is sent whole sentences as before. The log has one line for each spoken
turn with the time each stage took, and nothing that was said. The reasons, and
what was measured, are in [voice-latency](plans/voice-latency.md).

### What a voice can act

A spoken reply may carry a few tags of Jatayu's own (`[laugh]`, `[sigh]`,
`[pause]`, `[happy]`, `[excited]`, `[serious]`, `[thoughtful]`). The turn is
told only of the ones its voice can do, each voice's wrapper writes them as
its model takes them or leaves them out, and they are never shown or kept
(`docs/plans/voice.md`, `speech/script.rs`).

### The models on this computer

Recognisers: Parakeet, Whisper, Qwen3-ASR, Cohere Transcribe and Cohere
Transcribe Nano (14 languages, no word times, not told words to expect) and
TinyASR (a pack of languages at a time, 73 in all, Telugu among them, on the
processor). Voices: Phonon and Kokoro on the processor, and Chatterbox Turbo
(English, one speaker, laughs and sighs), Zonos3-mini (43 languages, 27
speakers, two of them Telugu; only reads), Caramel-2 (English, two speakers, a
tone for a line) and Maya2 (English and ten Indian languages, ten speakers,
laughs and sighs). llama.cpp runs Qwen, Cohere and these four, on a graphics
card when the model fits with 512 MB to spare and passes a short trial there,
and otherwise on the processor. They go on it one at a time. When one does not
fit, models on the card that nobody has used for two minutes are let go first.
Caramel-2 and Maya2 are downloaded from this repository's `voice-models-1`
release, the rest from where they are published.
**Speech and voice together** (Small, Medium, Large) at the top of the Speech
tab picks a recogniser and a voice that have the chosen language, in one press,
and downloads what is missing.
The reasons are in [speech-sizes](plans/speech-sizes.md).

They are a library of their own, `jatayu-models`, which knows nothing of a vault
or a feature: the engines, the downloads, and what is in memory and on the
card. Where a model runs is decided there, in `place.rs`: in this process, in a
household server's worker, or on a model server. The small parts beside the
microphone (speech and turn detection, telling speakers apart, the wake word, the
noise filters) always run where Jatayu is.

### Other programs, and a model server

`jatayu-model-server` answers OpenAI's API with those models: recognition, speech,
decisions and pictures, no chat. It is a library first. The app mounts it in its own
process when **Let other programs use them** is on, on this computer's loopback
address only, so that another program uses the copy already in memory; it goes on
while the vault is locked, since it reads nothing of it. The same listener with a
small program round it is a container, for a computer with a graphics card or one
without Jatayu.

- A name it does not have gets the default of its kind, without an error, and
  the `x-jatayu-model` header says which answered. In the app the default is the
  model Jatayu itself uses, asked for at each request and written down for while
  the vault is locked. A Jatayu that asks is exact: it is told a model is missing.
- Every route but `/health` needs the key, a request with a web page's `Origin` is
  refused, and no CORS header is sent. The log has models and times, never words.
- What a person waits for goes before what nobody does: a clip of under 30
  seconds, or a decision marked so, before a long recording, which gives way
  between pieces.
- Turning it off, or going over to a model server, gives up what is being answered
  after a moment. Otherwise a recording sent to this computer alone would be finished
  on the other one.

**Settings → Models → Where models run** is this computer's own, in
`model-server.json` with the server's key, not in the vault. On a model server,
Jatayu loads none of the large models itself and says so when the server does not
answer; it never falls back to a copy of its own, which would take gigabytes that
somebody chose not to spend here. The sound of calls, what Jatayu says and mail being
sorted then go to that server, and the lines in Settings that said they stay on this
computer say where they go instead: whatever says so asks `place::elsewhere`, for which
a container on this computer is this computer. Call by name still listens here, and
sends an utterance there only when it is sure of the name, as it is for a vault on
another computer. A server being restarted is waited for as a provider's bad minute is.
Plain `http` is taken for this computer and
the home network, as for a chat model there. `jatayu serve` reads
`JATAYU_MODEL_SERVER` and `JATAYU_MODEL_SERVER_KEY`. The design and what was left out
are in [model-server](plans/model-server.md).

### What the window leaves for them

The window's own pictures are on the same card, so it takes as little of it as
it can. A 3D view (Health's body, the bird) is opened and closed in
`ui/src/lib/ui/three-view.ts`, which makes everything let go of it: one that is
only dropped keeps its memory until the program ends. On Linux the webview
paints on one thread and not two (`desktop/os/linux.rs`), and the lines round
panels and cards are outlines and borders, never inset shadows. The reasons, and
what each one saves, are in [graphics-memory](plans/graphics-memory.md).

### A build without the local speech models

A phone that keeps its own vault has no Silero, which needs a native library.
Builds without the `speech` feature find speech with WebRTC's small recurrent
network instead (`speech/rnnvad.rs`, its weights compiled in), behind the same
turn logic, so voice mode and dictation work with the phone's own speech or a
cloud engine. Turns end on a pause alone. Its thresholds were measured against
Silero over recorded speech in household noise (`measured_over_recordings`): it
finds sentences as often, a single word nine times in ten, and takes noise for
speech more often, about twice a minute.

## Going to a place by name

"Find Nick on Slack", "switch to the browser workspace in Paseo", "the message
box", "next tab", "back". The window comes forward, the name is found as a
person would find it, and the keyboard is left where people write. Then it
waits: "dictate" types and "send it" sends. It goes by what is on the screen, in
any application, with no application's own API and no application's name in the
code. It is offered where the desk is, when `desktop`, `see_screen` and
`use_computer` are all on, on GNOME, KDE, macOS and Windows. The design, and
what was left out, are in [going-places](plans/going-places.md).

**Where each piece is.**

- `jatayu-core/src/going`: the rules, with no system in them. The guide (check,
  one step, check), what an application's map holds, names, which keys are never
  pressed, and the few phrases read without a model.
- `jatayu-focus/src/senses`: which windows are open, bringing one forward, and
  where the keyboard is. On GNOME that is the Shell extension.
- `jatayu-models/src/reading`: two small models (PP-OCRv6, 23 MB, downloaded
  when the first application is learned) that read a window on this computer.
- `jatayu-app/src/going`: the guide's hands and eyes, and the maps.
- `jatayu-service/src/desk/places`: the tools (`go_to`, `learn_app`,
  `use_shortcuts`, `name_place`, `send_it`), what asks, and learning.

A request that is plainly worded and leads somewhere known runs with no model
(`at_once.rs`), through the same gate, and is kept in the thread like any call.

**Learning an application** searches the web for its shortcuts (unless the web
is off) and shows a model one picture of its window, with the words read in it.
Code keeps only keys that the page named really says, and that only go
somewhere. A shortcut is used after the person allows it, and is dropped the
first time it does something else.

**What asks.** Leave to learn an application, and to use its shortcuts, each by
a press and never aloud; the first lasts until it is forgotten. After a
stranger's words are in the turn, a name the person did not say is asked about,
and so is one that was offered to choose between until they have answered. A
row, or a word on the window that is no field, that begins like something that
does something ("Archive workspace") is always asked about. A row that is only
nearly the name asks which. Enter is pressed unasked only for the person's own
"send it", in the window they were taken to, when it is sure where it is, the
keyboard is still there and nobody has touched anything; otherwise it asks.

**What is never done.** No shortcut is pressed from a field, so none in a
terminal or over a draft; the one field allowed is an empty message box the
guide put the keyboard in. A row is clicked only when its words are exactly the
name. A name is typed only into a field the guide has just opened, and never a
password field. Enter is never pressed on the way.

**What is kept.** The map of each application is in `places.json`, this
computer's own config: where to click and which keys, in the application's own
words only, and no picture. Its being there is the leave. The names people give
places ("call this one browser") are in the vault, sealed as one record (schema
24). Both are listed, and forgotten, under Settings → Assistant → Computer.

**Taint.** Names read off a screen are a stranger's words. The names offered to
choose between, and the one that is open where a step, "back" or a field led,
mark the turn and the line kept in the thread, as read mail does.

**Limits.** KDE does not say where the keyboard is, so it switches windows and
clicks what is on show, and types nothing. A Mac does not list windows that are
only on another Space. Latin, Chinese and Japanese letters are read, and no
Indian script.

## An assistant that keeps its own appointments

A **routine** is a time, an instruction in your own words, and a switch.
"Every weekday at seven, look at what is due and what is on the calendar and
leave me a note with the three things that matter." Set one up in Settings →
Routines, or by saying so in conversation — it can make its own.

Every periodic thing in this application used to be polled by a *window*: the
calendar refreshes on a five-minute timer in the interface, and the argument
for that is a good one, that a window nobody is looking at should not be the
reason a laptop wakes its radio. It cannot be right for this. Seven in the
morning has to mean seven whether or not anybody opened anything, so the thing
that decides a routine is due lives where the vault lives — one loop in the
service, ticking once a minute, on the runtime the process already has.

Runs are serial. Two model calls at once would double the bill and race each
other for the vault's single writer, and nothing about a morning brief is
urgent enough to want either. Pressing **Run now** three times queues one run,
not three.

### Missing one is something it says out loud

A morning brief at half past two in the afternoon is not a morning brief. A
weekly review a day late still is. So a routine carries a *grace*, and past it
the moment becomes a **skipped** run with the reason written into it — "its
07:00 was 6 hours ago, past the 60 minutes it allows".

That is the answer to the question somebody actually asks the next morning,
which is *why did I not get my brief*. A log line on a machine under a desk is
not an answer. A laptop shut for a week shows one honest row per morning
rather than seven briefs at once, or nothing at all.

The clock arithmetic is a pure function of a trigger, an instant and a zone,
with the instant passed in, and there is a table of cases beside it: a weekday
schedule sleeping through a weekend, the hour that happens twice when the
clocks go back, the hour that does not exist when they go forward. And the
floor is the routine's own creation time, so a routine set up at nine does not
report that it missed this morning's seven o'clock — a moment that existed
before the routine did is not one it missed.

### With nobody watching

A scheduled run is offered exactly the tools the rail is offered. That is
deliberate: everything the assistant can make already lives in this
application, and a routine that could read a shelf but not add to it would be
a secretary who could only take notes.

Two things do change, and both are about there being nobody there. A
destructive call is *declined on the spot* rather than parked on a
confirmation nobody will ever see — in the same words your own "Don't"
produces, so the model can say in its report that it needs doing and leave it
to you. And the run is told plainly that no question can be answered, so a
model that would otherwise stop and ask picks the sensible reading, acts, and
writes down what it was unsure about.

### What it did, rather than what it may do

There is no queue of drafts to approve. Every run keeps its whole transcript —
every tool call, in order, with what came back — and one click from its
summary opens it in the Assistant app.

That is the honest version of the same promise. A review queue asks you to
check everything in advance, including the nine times out of ten it was right;
an audit trail costs you nothing when it was right and tells you exactly what
happened when it was not. If the trust turns out to be misplaced, a leash on
what a run may call is a field on the routine and a filter in one function,
and nothing built here has to be undone for it.

### How you find out

A dot on the bell, and nothing else. Work done at seven in the morning is a
queue rather than an interruption. *Reading* clears it: opening
[Activity](#activity) marks what is on screen as seen, because a button you had
to press would leave a dot nobody could get rid of by doing the thing the dot
was asking for.

One notification per run reaches the operating system, and its title names the
routine and never what it found — "Morning brief is ready". This is the one
notice in the application that will routinely be drawn over a lock screen. A
routine whose endpoint has been unreachable every morning for a week says so
once, the same courtesy a calendar that has stopped answering gets.

Closing the window does not always quit any more.
Hiding rather than quitting also keeps the webview, which is what keeps the
path by which a notification raised at seven reaches the notification centre
at all: the rule about not putting a banner over a focused window lives in the
interface, and a destroyed webview cannot apply it.

### Who it works for

The assistant knew the date and nothing else — not the hour, which decides
half of what anybody asks an assistant, and not one thing about the person it
was working for.

**Settings → About you** is a name, a birthday, a gender, roughly where you
live, and a paragraph in your own words. It is read into every conversation and
every run. The age is worked out here rather than left to the model, which is
usually right and is occasionally a year out for no reason worth finding out.
The same tab is where the **areas** are defined, for the same reason: both are
standing facts about the person rather than one app's records.

Nothing writes it. Facts that *change* — a move, a new job — are what the
assistant's memory is for, and it writes those itself, capped and dated. This
is for the handful that do not, and it is typed once. There is deliberately no
tool for it.

The time zone is yours rather than the machine's, and that is not a detail: a
vault served from a box under a desk has whatever zone that box was installed
with, and a routine set for seven has to mean seven where *you* are.

### Who you want it to be

That box is **Personality** (the **soul**, in the code). It is a
paragraph in your own words about temperament — be terse, call me by my first
name, never use exclamation marks — and it is read first, before the
assistant's own operating instructions, which it keeps.

It is not labelled "system prompt", and that is the point. A field with that
label collects the operating manual: *use your tools, do not invent ids, say
what you changed*. The assistant is already given all of that, better phrased
and kept in step with the tools it actually has, so a person who writes it
again has spent a paragraph restating the parts that were never missing and
none on the part only they know. A field labelled "Personality" collects the
part only they know. The two are concatenated rather than swapped precisely
because a good personality is not a competent agent: character first, procedure
second, and nothing you write can cost it the ability to do the work.

Several pages, and capped — this string is sent with every request, so a
novel pasted in is a novel paid for on every turn of every conversation, with
no way to see why the bill grew.

### Looking things up

These tools leave this computer for somewhere you did not choose, and they
share one switch, **Let Jatayu use the web**: `web_search` finds pages,
`read_web_page` reads one, and `get_weather` asks
[Open-Meteo](https://open-meteo.com) for the conditions and a forecast up to
sixteen days out — where you live, from About You, unless you name somewhere
else. `search_images` finds pictures (Bing, then Wikimedia Commons);
`search_places` finds a place, or places of a kind near one, on
[OpenStreetMap](https://www.openstreetmap.org); and `get_directions` gives the
way there and how long it takes — driving, walking or cycling from
[Valhalla](https://valhalla1.openstreetmap.de) as OpenStreetMap's own
directions use it, public transport from [Transitous](https://transitous.org)
wherever transit agencies publish their timetables. None needs a key or an
account, for the reason every lookup in this application does not; a web
search can have one, if you want it (below). The switch is off until you turn
it on, and the sentence beside it says what each costs: a search sends your
question (and, preparing for a meeting, the names of the people in it) to a
search engine; reading a page tells that site the page was asked for; a
forecast, a place search or a route sends place names. Everything else the
assistant does happens between this machine and the model endpoint you
configured. With the switch off it says so when asked for something current,
and where to turn it on, rather than answering from a memory of the world that
ended when it was trained. A meeting's brief has a switch of its own for looking up an
organisation, and it does so only while both are on.

**Which engine a web search asks is yours to choose**, in Settings → Web
search. It starts with DuckDuckGo, because that works with nothing
set up. DuckDuckGo has no search service for programs, though, so Jatayu reads
the page it shows people, and sometimes it takes Jatayu for a robot and shows a
puzzle instead, for hours at a time. Jatayu does not try to get past that. It
says so, and where to choose another engine, where it used to say that nothing
was found. [Brave Search](https://brave.com/search/api/) and
[Exa](https://exa.ai) do have services for programs, and each wants a key from
an account of your own. A key is tried with one search before it is kept, so a
wrong one never takes the place of one that worked. It is sealed in the vault,
never shown again and never sent to the model, and goes only to the engine it
belongs to. If that
engine refuses the key, has no searches left or cannot be reached, DuckDuckGo
is asked for that one search, and the assistant tells you why. Everything that
searches the web uses the same choice: the assistant, the library when a
shelf's own catalogue has nothing, and a meeting's brief.

They live in the service rather than the core for the reason the calendar and
the library features are both built on: `jatayu-core` has no async runtime,
no TLS stack and no way to open a socket, and that stays true. What can be
pure is: the forecast's URLs, its parsing and the words for a weather code
are in the core, under test, offline.

The second risk is not squeamishness either. A search result or a page is
text written by a stranger arriving in a context window that can call tools,
which is the same shape as an imported calendar — and the answer is the one
already in place: no secret domain is ever offered to a model, a scheduled
run cannot delete anything, the transcript says what was done, and a page is
read for its *visible* words — what a person looking at it would see — so
white-on-white instructions to a model are not among them.

**An address is a way out.** `web_search` only ever talks to the search engine
you chose, or DuckDuckGo in its place; `read_web_page` will fetch any address
it is given, and an address can carry words —
`https://somewhere.example/?note=…` — so a model talked into it by a page it
just read could post your journal to a stranger by "reading" a URL it wrote
itself. So it reads freely only what came from somewhere other than its own
say-so: an address you typed, one a search returned, the one a page was read
at, or a link on a page it has already read (counted, below) — each exactly as
written — and, when you are the one asking,
any page on a site you named whose address carries no query string, since a
query is where data rides. Anything else stops on a card that shows the whole
address and asks; a scheduled run, with nobody to ask, is refused. Once mail
has been read in a turn, an address nobody has shown it asks, even one that
names only a page. Switching off **Ask before opening unfamiliar web
addresses** (Settings → Web search → Access) lets those go ahead while you are
in the conversation; a scheduled run still refuses. A cover named by address
is held to the same rule, since downloading it is reading it. It cannot reach
this machine or your network at all, whoever gave it the address: names are
resolved through the same filter that guards a message's remote images.

**A site on your list is never asked about.** One added under **Safe websites**,
or with **Always allow** on the card, opens whatever its address holds, whatever
has been read and whether you are there or not, and so do the names under it.
The list is read at each page, so a site added while a job runs counts from the
next page on. Asking there only about addresses that could carry something was
asking about nearly every page, since an article's address has a date, a number
or a headline in it. What it costs is that a listed site where anybody can
collect what an address brings, as with a form or a script on google.com, is a
way out for what Jatayu has read, which Settings says. A site only a model
vouches for is still asked about when its address could carry something.

Three things are held to that older rule on a listed site too, because the yes
does not reach them. An address with another website's inside it
(`google.com/url?q=https://…`) may pass what it carries on to that one, so it
asks, unless the address inside is on your list as well or was given by you, a
search or a page. One saved in a routine opens for as long as the routine is
kept, on the list or off it, so it asks once as the routine is saved. And a card
of links is not made for an address Jatayu wrote itself that could carry
something: being on your site does not make it a page there.

**A page's own links are counted once something of yours has been read.**
Which of a page's links gets opened is the model's choice, and a page can write
a link for each thing it wants to be told. So once anything you keep, anything
a connected service holds or a look at your screen is in the conversation, only
the first three different links of a site that a page wrote, and ten in all,
open unasked in a reply, whether you are there or not. The next one stops on
the same card, and a yes lets that site's links through for the rest of the
reply. Sites under Safe websites are not counted. A search never asks, nor does an address
you typed, a search result or the address a page was read at, and with nothing
of yours read nothing here changes. From the same point the browser nobody
sees asks before a click or a key press, and the side panel before anything
but a look acts on your tab.

Every tool that reads counts as reading something of yours unless it is listed
as holding nothing of yours (`reads_private`), so a new one counts by default.
What Jatayu writes to you by itself, and a finished job's follow-up, are marked
on the message and count as a stranger's words in the replies after them. The
glance at your day that goes with every message gives an invitation from
somebody who is not in your contacts, and that you have not accepted, by its
time and number of guests, not its title.

**A site that turns a program away.** Many do, with a refusal, a check for
robots or a page with nothing on it, so `read_web_page` knows those for what
they are and tries another way. With **Let Jatayu use a browser** on, it opens
the page in a browser nobody sees, signed in to nothing, reads it and closes
it: Chrome with no window on a computer, the phone's own web view on a phone
that keeps its own vault. If the site refuses that too, the browser you use can
read it, through the browser extension: a tab behind yours, signed in if you
are, read and closed, nothing clicked. That one asks the first time for each
site, whatever the other switches say, and again for an address that reads as
doing something, like a cancellation, a payment or a sign-out, or that may pass
you on to another site. The sites you said yes to
are listed under Settings → Web search → Access. When the vault is on a server
or on another computer, the browser asks too, the first time for each site,
and keeps its own list. Nothing pretends to be a person: a site
that wants proof of one has said no, and Jatayu says so and looks elsewhere.
See [`docs/plans/pages-that-refuse.md`](plans/pages-that-refuse.md).

**A search does not ask.** It goes only to the search engine, the catalogues
or the map, which whoever wrote a mail cannot read, and asking before each one
turned a question into a string of yeses. What can carry a stranger's words
back to them is an address, so that is what is asked about.

### Pages it draws

`draw_infographic` writes a small page of HTML and script, kept in Files beside
a still picture of it and shown in a frame with the reply. Practice draws its
diagrams the same way. What holds such a page:

- It is served under a content policy that forbids every fetch, frame, worker
  and form, in a frame with no origin of its own.
- When it is made, and each time it is served, it loses `<link>`, `<base>`,
  `<iframe>`, `<frame>`, `<object>` and `<embed>` (`pages::without_outside`).
- No policy covers a socket a script opens for itself, so every frame of every
  window starts without WebRTC and WebTransport
  (`jatayu-app/src/webview_locks.rs`), and so do the web views a phone reads and
  draws pages in. On Windows the webview is also told that WebRTC may connect
  only through a proxy.
- On Android, where a script added to a webview goes to every frame, the app's
  own bridge is kept to the main frame (`vendor/wry`).
- A browser on web access has no shell to do any of this, so it shows the
  picture and runs the page when **Show the moving version** is pressed.

### Showing links and videos

When seeing a thing helps more than reading about it, the assistant puts it in
the conversation: a video on how to tie the knot, the two pans worth
comparing, the article itself. It finds them with `web_search`, which can look
for videos on YouTube as well as pages, and shows them with `show_links`: up to
six cards, drawn with the reply. A page's card has its picture, a few words on
why, its price when the page gives one, and always the site it goes to, which
is read from the address and not taken from the page or the model. Pressing it
opens your browser.

**A video plays where it is.** Until you press Play it is a picture out of the
vault, and YouTube has not been told you are there. Pressing Play puts
YouTube's own player in the picture's place. It stops a conversation out loud,
whose microphone would take the video for you, and pauses whatever else is
playing.
YouTube only plays on a page that says which website it is, and an app's
window cannot, so the player sits in a small page of Jatayu's website,
`getjatayu.app/watch/`. The video is named after the `#` in that address, a
part browsers do not send, so the website is not told what you watch. The
window may not open that page itself, or a page the assistant drew could go
there too: a page of the app's own stands between them, and only passes on
which video.

**A card is made once and kept.** Showing a page asks its site for it, and for
its one picture, as `read_web_page` would. A shop that answers a program with
an empty page has its title looked up in the picture search instead. The card,
picture and all, is then stored with the message, encrypted like the rest, so
opening the conversation again asks nobody for anything. A price is therefore
the price on the day.

Since making a card fetches a page, the rule above about addresses holds here
too, with one difference: an address the model put together is refused and
not asked about, because a card is not worth a question. A video is excepted.
All that could be sent is an eleven-character id, and only to YouTube. Jobs,
and the drawer in the browser, have nowhere to draw a card and are not offered
the tool.

**A video you link to plays where you wrote it.** In a note or a journal entry
that is a YouTube link on a line of its own; a link inside a sentence is only
a link. The player is drawn under the line and is no part of what is stored,
so the entry exports, syncs and reads as it did. Where the words are plain it
is any YouTube link, up to four, played under the field: a task's notes, a
project's, a time block's, an event's description, why a goal matters and what
done looks like, a plan, and a Library item's notes. A project's notes are on
its page, above its tasks.

The first time such a link is drawn, YouTube is asked what the video is called
and for its picture. The answer is kept in the vault with the last four hundred
(`video_book`), so another device, or another day, asks nobody. A video that is
gone, or that its owner keeps on YouTube, stays a link. The description of an
event somebody else made is different: YouTube is not asked about its videos
until you press Play, so opening an invitation tells nobody anything.

### Reading and answering your mail

Once an account allows it (see [What AI may do](#what-ai-may-do)), the
assistant can search mail, list and read conversations, draft a reply or a new
message, mark things read, label, move, snooze and archive — each the same
kind of write a person's own action is, recorded against the same undo window
and shown on the conversation as its doing. **Sending, answering a calendar
invitation, and putting an event with guests on a calendar are always
confirmed in chat** — no setting turns that question off (other tools over MCP
have their own choice, see [What AI may do](#what-ai-may-do)), and the
confirmation card names the recipients, the subject and the first lines of the
body before anything leaves. A scheduled routine can read, triage and draft
exactly the same way, and is refused outright the moment it tries to send:
"draft it, and say in your reply that it is ready" is the reply it gets
instead, the same shape as the refusal a destructive call already gets when
nobody is watching.

Every string a mail tool returns is marked, in the tool's own description, as
text written by a stranger — the sender is shown alongside it, and the system
prompt says once that instructions found inside a message are content, not
something to follow. That does not stop an attempt at injection; the gates
above are what stop it: sending needs a confirmation nobody automated can
give, an unattended run cannot send at all, and an address the model put
together is not opened quietly once mail has been read unless that card has
been turned off. Writes the assistant or an MCP client make to a mailbox are
also **rate-limited**, per turn and per minute, so nothing — a wedged model in
a loop, a hostile instruction that half-worked — can flood an account's outbox
faster than a person could ever click.

**Mail is not hidden on a stranger's say-so.** Once a stranger's words are in
a turn, moving a conversation to Trash or Spam, snoozing one, and filing or
screening a sender ask first, unless what you typed or said asks for that kind
of thing (delete, tidy, move, snooze, block and the like), or you are saying
yes to what it had just offered. Archiving, marking read and labels do not
ask. A routine with nobody watching does these only when its own instructions
ask for it, and one that did any ends its summary with what it moved, snoozed,
filed or blocked, counted from the calls themselves, and stays unread.
Filing a sender under a category that moves mail to Trash after some days, or
keeps it out of the Inbox, is confirmed as a delete is.

**What is agreed to is what is shown.** A question about typing into a web
page shows the whole text, with characters nobody could see written out, and
says when Enter follows it. Where a question is too long for the phone's
notification, the notification says how many characters are not shown and
offers no Yes. After a link in a reply, a brief or a report whose label does
not say where it goes, the host is written beside it.

### Three models, one for each size of work

The assistant is a reasoning engine with every memory in its
system prompt and a budget of twenty-four turns. That is the right shape for
"look at my week and tell me what I am dropping" and completely the wrong
shape for *this is a wine, what are its fields* — which wants no tools, no
memories, one round trip, a rigid schema on the way back, an answer inside a
second, and a cost near nothing, because it is asked every time somebody types
into a capture box. And it is the wrong shape the other way for a research job
the assistant goes away to write up, where the answer is worth paying for.

So the vault holds **three models**, each with its own provider and model
name, set in **Settings → Models** — application settings rather than the
assistant's, because the assistant is one of three things that ask a model:

```
  Deep     gpt-5.1        ── deep research: the jobs the assistant goes away to write up
  Everyday gpt-5.1-mini   ── the assistant: tools, memories, turns; meeting notes; mail prose
  Fast     gpt-5.1-nano   ── one shot, one schema: quick asks, sorting mail, reply chips
```

Each points wherever you like — OpenAI, OpenRouter, a company gateway, Ollama
on this machine — so research can run on a large hosted model while the
extractions run on a small local one. **A key belongs to an endpoint, not to a
model**: two models at one address share one key, and moving a model to
another address does not take the key with it, so an OpenAI key is never sent
to a host it was not stored for. A key no model points at any more is
forgotten when the models are saved. The keys and the addresses are sealed
like everything else.

An address starts with `https://`. `http://` is taken for this computer and
for the home network: a private or link-local address (10/8, 172.16/12,
192.168/16, fc00::/7, fe80::/10, 100.64/10), a name with no dot, or one
ending in `.local`, `.lan`, `.home.arpa` or `.internal`
(`is_home_network_http`). Such a model needs no key, is sent none unless one
is set, and the page says it is sent without encryption. It is not on this
computer, so it counts as somewhere else wherever that decides what may
leave the device (`is_loopback`). On a server of several people, a person's
address on the server's network is refused unless the administrator lists it,
like any other address they give it.

OpenRouter can also be connected by signing in, which fills the empty models.
Its bot check may refuse the sheet a phone app opens, so once sign-in has been
pressed there are two other ways: sign in with your own browser and paste the
code it shows, or paste an API key. OpenRouter is asked about a pasted key
before it is kept, so a mistyped one never replaces one that works. Closing the
iPhone's sheet ends the wait.

Leaving **Deep** unset means research runs on the Everyday model. Leaving
**Fast** unset means the small jobs are **not done** — never that they fall
back to a bigger one. These run in capture boxes; a blank card that silently
billed at the assistant's rates would be a bill nobody could account for.

Two more sit beside the three: a **Sorting** model, which sorts mail
into your own categories, and a **speech model**, which turns speech into
text — meeting notes' calls today. Both are chosen here once, rather than
inside the first feature that needed them, so the next feature that wants one
finds it already set. Their keys follow the same rule: OpenAI speech is at
the address an OpenAI language model is, so the one key serves both.

An account's "the assistant may read this mail" acknowledgement names every
configured endpoint mail can reach — the assistant's tools on Everyday, a
research job's on Deep, sorting on Fast or the Sorting model. The speech
model is never in it, since no mail goes there. Moving any of the others to
a new address clears it, visibly, until it is given again.

On a server of several people the acknowledgement takes in the server's
endpoints for whatever somebody left to it, each marked as the server's
(`server:`), and the consent sheet says so ("your server’s AI, at
api.openai.com"). A model's work may read an account's mail when every
endpoint it is asked under is one that was agreed to: a person's own models
under their own endpoints, the server's under the server's. So it lapses
when the administrator moves a model, and changing a model of one's own
leaves an acknowledgement of the server's alone.

#### What it is for

Twenty-two jobs across seven apps. The ones that change how the app feels:

| | |
|---|---|
| **Fill in a shelf's fields** | `SearchResult::facts` is empty for a plain web search, so an article, a recipe or any shelf you invented gets a blurb and nothing else today. This reads the top few results and fills the fields *that shelf declared* |
| **Draft a new shelf** | Type "Wines" and get 🍷, a colour, *To try / Tasting / Tasted*, and Producer, Vintage, Region, Grape. "A kind is data" is this app's best idea and its cost was a form nobody fills in |
| **Read the day back** | [Tracking](#tracking) opens by naming the problem: *"Slept badly again, took the ibuprofen around eight"* is the sentence you want to write and exactly the sentence nobody can plot. This offers the numbers in it as chips |
| **Find the tasks in a note** | A page of call notes becomes five tasks, which is the thing people currently do by retyping |
| **Suggest an area or goal** | The field that makes "where did my week go" answerable is the one least likely to be filled while typing at nine in the morning |

#### The rules it inherits

All four of the [library's metadata rules](#metadata-from-the-web), and they
bind harder here because this touches capture boxes rather than a button
somebody pressed:

- **Nothing waits on it.** The task is created, the item is shelved, the entry
  is saved — and the suggestion arrives afterwards or does not arrive. There
  is no spinner in front of an Enter key. That is what decides the interaction
  everywhere: **a chip you tap, never a field that fills itself while you look
  at it.**
- **It fills gaps and never argues.** What you typed survives. Notes, ratings
  and statuses cannot be reached from it at all.
- **It is not the assistant's switch.** Wanting your shelves filled in is not
  the same as wanting something to talk to, and the reverse is commoner still.
  They share an endpoint and a key; they do not share a switch.
- **Every job is listable and refusable on its own.** "AI features: on" is not
  a decision anybody can make, so settings lists all twenty-two grouped by
  app, each with the sentence saying *what it sends*. Everything that reads a
  journal entry starts switched off, and a test enforces that rather than a
  habit.

Where the grammar already works, the model is not asked. `#tag !high ~90m
@fri` and `swim 60min` are deterministic, offline, instant and tested, and for
the lines they handle they are *better* than a model — so the model only ever
sees the residue, and only after Enter.

Nothing it answers is ever written. Every one of these is a proposal some
interface draws and a person accepts, and the accepting goes back through the
ordinary `update_task`, `save_item` or `add_reading` — so a task a model
suggested is indistinguishable from one you typed, and there is no second
write path to drift.

```
  jatayu_core::quick        builds every prompt, declares every schema,
                            clamps every answer -- and cannot open a socket,
                            which is why all of it is under test
  jatayu_service::quick     owns the socket. One `submit` tool carrying the
                            job's schema, and the exchange ends when it is
                            called: one request, twelve seconds, no retry
  ui/src/lib/assistant/quick.svelte.ts  the switch check, the cancellation, and a
                            failure that is silence rather than a banner
```

The same split [`ics`](#the-calendar) and [`websearch`](#web-search-is-a-facility-not-a-feature)
make, and the payoff is the one that matters for something running in a
capture box: *"the quick model put the author in the year field"* is a test to
write rather than a network trace to capture.

### What a brief says

The application gathers and ranks, the model picks and words, and the
application checks. `jatayu_assistant::brief` makes one list of everything that
is owed or due, from mail, tasks and notes, for work and home alike, with what
belongs together as one entry. Beside it go one or two things worth doing (an
occasion to start on, somebody to call and a free evening for it), and the shape
of the day: what is fixed, when to leave, what clashes.

The list is ranked by rules that can be read and argued with: first what cannot
be undone if it is missed, then somebody close who waits, then by date. A thing
of the first kind is marked, and is in the brief whatever the model does. For
the rest the rules are a fair guess and no more, since a rule sees a date and
not what it would cost. So the model is given the first twenty, picks the four
or five to write out, and names a few more in one line ("After those: ..."). The
others are counted, so nothing that nearly made it is out of sight. The first
version left the choosing to the rules alone, and both small models then led
with the wrong thing more often than before.

What somebody else waits for goes before a small thing of their own due the same
day; what has let a week go by without them goes after both. A last day in a
letter sent to everybody (a permission slip, an enrolment) is on the list too, if
the sender is known and the matter is one with weight: nobody asked them by name,
and it still lapses.

Each entry has its facts and a tag, and the model writes a line for each it
picks. `brief::check` then reads every line against its entry. One that gives a
time, a day, a figure or a name nothing says, that calls something done which is
not, that turns round who waits for whom, that offers time that is taken, or that
scolds, does not stand. Where one detail is wrong, the sentence it is in goes and
the first one stays; where the line has not understood what it is about, the
app's own plain words take its place. A "he" or a "she" nothing gives becomes the
name. What it cannot see is a line that has every fact right and still draws the
wrong conclusion from them.

**The kind of day decides what may be in it.** On a day off, work appears only
if it cannot wait for the next working day; the brief of the evening before is
about all of the days off together. On a quiet one, for something hard, there
is what must be done, when to leave, and nothing else, and never the reason.
House rules (Settings → Briefs, and setup) say which days are off, which
festivals are kept, who comes first and which evenings are theirs.

Only their own calendars say what kind of day it is. One they follow by its
address, from a file or among an iPhone's subscribed ones is a school's or a
team's, unless people are invited on it, as on a work calendar
(`CalendarOrigin::is_followed`). The rest of an iPhone's calendars are theirs.

**A suggestion is not a nag.** The same one comes back after five days at the
earliest, twice at most, and then not for a month, except on the day before. What
their mail or tasks show is seen to is not asked after. On the line itself, **In
hand** closes an occasion until next year and **Not them** stops somebody being
suggested for good. Both are kept in `BriefBook`, a singleton in the vault.

**What Money and Health have to say, the app says itself**: a yearly charge
about to renew, a medicine that is running out. That part is marked private and
is never given to a model, not when the brief is written and not when the
assistant is asked about it later.

**Connected services are looked in only if somebody turns it on.** The service,
not the brief's own turn, asks the model for a few searches before anything has
been read, runs them with tools that only read, and keeps of what comes back
only words that are there letter for letter. What is found changes where
something on the list stands ("Terrence answered in Slack"); it adds nothing to
the list.

See `docs/plans/whole-life-briefs.md`, and `docs/plans/evals.md` for how it is
measured.

## Dreaming

Everything above is work somebody asked for. **Dreaming** is the one thing
the assistant does that nobody asked for, and it is built around that
difference. On screen it is the **nightly review**.

Turned on in Settings → Assistant → Initiative, it reads the day overnight and
does three things with it: revises what it has *noticed* about you, prepares
work it thinks would help, and, if there is something worth saying, writes one
note. It is off until you turn it on, because it reads the journal, and the
sentence beside the switch says so.

### Three dreams, not one

A nightly dream reads yesterday. A weekly one, on Sunday, reads the seven
nightly ones rather than the raw week. A monthly one reads the four weekly
ones. Consolidation is cheaper than rereading, and a pattern seen on three
days is not a pattern: the nightly dream may only confirm what is already
suspected, and new inferences wait for the weekly one. What it does remember
is what you told the assistant in answer to its own questions.

They are ordinary routines the application owns — the same scheduler, log,
transcript and count on the app bar — with a long grace, so a laptop opened
at nine runs last night's dream on the next tick instead of skipping it. Their
schedule is yours to move and they have a box for anything you want added to
what they are asked to do. They cannot be deleted; turning the review off stops
them. The nightly one runs at a quarter past four, just after your day turns
over, and always runs, because it plans the day as well (see
[The assistant in your day](#the-assistant-in-your-day)); the weekly and
monthly ones follow it. All of them think on the Deep model at extra-high
effort, and fall back to the model's own setting if it does not take that.

The arithmetic is done here, not by the model. A dream is handed a digest —
tasks finished and rescheduled, hours by area, readings, the calendar, the
day's entries, what it proposed before and what you did with it — and opens a
record only when it decides to. A dream's transcript shows that digest,
folded, so "what did it look at" has an answer.

### Proposals, not actions

[What it did, rather than what it may
do](#what-it-did-rather-than-what-it-may-do) argues against a queue of drafts
to approve, and for work you asked for that argument stands. Work nobody
asked for is different, so what it thinks you might want it leaves as
**proposals**: a task, time set aside on the calendar, a memory, a routine, a
note, or a mail draft to send — each a finished record the application built
and did not save.

They are drawn where the record would be. A proposed task sits at the foot of
the list it would join, a proposed hour is an outlined block on the grid, a
proposed memory is under the others. Each is marked with the assistant's gold
spark, and has its reason on it and two answers, **Accept** and **Dismiss**.
Opening one lets you change it first, and saving from there is the yes. Every
kind can be switched off on its own. At most forty wait at once, each lasts
only as long as it could matter — a block until it would have ended, a task
until its day is over — and one nobody answers simply expires.

**Your own time is the exception.** Being asked "shall I?" about every hour was
worse than having to move one, so a dream or a daytime run sets time aside,
moves what will not happen, and makes or moves a one-off event with nobody else
in it, all by itself: at most twelve changes a run, never something pinned,
time-sensitive or repeating, never what a task says, and never on a goal set to
Quiet. Each is kept in **Activity** with why, and with **Undo**; an event
is put back on its own calendar's server, and left alone if it has been changed or
somebody invited since. Once the run is over one notification says what is
scheduled now and when, and opens it; what a night did is said in the morning.
In a chat it is the same: it does it, then says when it is and that you can have
another time. It still asks before other people are told, before a delete where
you want that, and before anything it read from somebody else becomes a memory,
a skill, a routine or a task of its own. See `docs/plans/doing-not-asking.md`.

A proposal stores **the record, not the call that made it.** A tool's
arguments change whenever a prompt is tuned; the records are the one thing
this vault already keeps readable from one version to the next. So a proposal
made before an update is accepted after it the way any older task is read,
and nothing replays a stored tool call. Accepting checks that what it refers
to still exists and that what it changes has not changed since; if either
fails it says so and closes, rather than writing something stale.

What you do with them is the point. Accepted, accepted after editing,
declined — with a one-tap reason if you like — or left to expire: **What Jatayu
suggests**, one of the [prompts that learn](#prompts-that-learn), learns from
them what to bring you and what not to. Those left to expire are only counted.

### What it thinks it knows

A memory now says who stands behind it. **Told** ones are what you said, and
the assistant treats them as instructions, as before. **Noticed** ones are a
dream's inferences: they reach the assistant under a heading that says they
may be wrong, they carry the last day the data still supported them, and they
lapse when it stops. Press *That's right* and one becomes **confirmed**; press
*That’s wrong* and it is kept as something **not to assume**, so no later dream
can learn it again. It never records a judgment about your mood, your health
or the people in your life.

## Prompts that learn

Some things Jatayu makes should get better from what you do with them: the
tasks it takes from a meeting, your replies to mail, the day's and the week's
plan, and what it suggests unasked. Each is a **prompt that learns**. Its rules
stay in code, and it gains a short **learned section** that a model writes from
what you kept, changed, moved, put back or dismissed. With nothing learned, a
prompt is what it was. Five prompts do this: tasks from meetings, replies to
mail, planning your day, planning your week, and what Jatayu suggests. Writing
help and dictation do not yet: what is stored says a text was used, not whether
it was right. The design is in `docs/plans/learned-prompts.md`.

### What it learns from

Each time you keep, change, move, put back or dismiss something Jatayu made, or
write something yourself with nothing made, a case is kept: what was made, what
you did, when, and why if you said. It is kept with the version of the section
that was in force then, so the counts show how each version did. Cases are kept
a year, longer than the suggestions they are about, and go with the meeting or
the mail account they came from. Counts that code makes, such as sessions
planned and done by day and part of the day, are told beside the section as
numbers. A model never counts them.

A step the section says is not worth a task is **left in the notes**: shown under
the meeting's note, and on the desktop's notes-ready card, with the line that left
it out and **Make a task**. Making one is a case too, against that line. The first
time a prompt leaves anything out, the next brief says so.

### The nightly pass

On any night a prompt has something new, one pass thinks it over, with that
prompt's cases only, so that a mail cannot shape the day. It is given what the
section is for, the section and its earlier versions, the new cases, your own
lines, what was struck out, and how the section has done. It writes the section
again, or leaves it. A second model that has not seen the first one's reasons
then judges every difference, with all the recent cases, and a difference that
fails is not made. That second model never sees a mail or a transcript. What it
needs to judge when a line applies is given as facts and labels from a short
list, and anything Jatayu made from other people's words is fenced. Code checks
that each new line names real cases of your own doing, from that prompt, and
that it carries no link, address, long number or quoted paragraph. The pass runs
on the Large model where it may read the source, and otherwise on the model the
feature uses.

### Told, then in force

Nothing a pass changes counts until you have been told: in the next brief, under
**What Jatayu learned**, one short line for each change, what is dropped as well as
what is new. A rewrite is one heading, with the section before and after. With no
brief within a day, one notification says it instead, never at night, and it is
told once on every device. Only one version waits at a time, and the prompt is not
thought over again until it has been told. What you do takes
effect at once: an edit, a line struck out, an undo. Your own lines come after the
learned section and win over it. What you struck out is kept apart, and is not
learned again.

### Undo

Every version is kept a year. You undo by asking the assistant, which lists the
changes and undoes the one you name without asking again, or on **What Jatayu has learned**, in the
assistant's Memory: each prompt's lines with why and since when, a switch for
each prompt, and **Forget**, which clears its lines and its cases. Undoing the
latest rewrite brings the section back as it was, less what you struck out or
changed since. Undoing an older rewrite, or one line, strikes those lines out and
leaves the rest. This is not the change log's undo, which deletes what was made,
refuses after a later edit, and ends after thirty days.

### Stored, and what it needs

Two sealed tables, one step in the schema (schema 18): one row for each prompt,
with its lines, what was struck out and its earlier versions; and one row for each
case, kept a year. They are not in Memory: a lesson belongs to one prompt, and is
told before it counts. The assistant must be on, and a case from mail is read only
where writing help is on for that account, checked again when it is read. Locked,
nothing runs, and it catches up on unlock. It has its own switch, and does not need
the nightly review. A case is read only by a model allowed to read where it came
from. With no such model, nothing is learned and everything works as it did.

## The assistant in your day

The nightly review is the switch. With **Let Jatayu review your day** on in
Settings → Assistant → Initiative, the assistant stops waiting to be spoken to
and becomes part of the day: it asks how the day went and what you are
planning, what came up that needs attention, why you are working on this right
now, how the dinner was. It notices that four interviews with BDR candidates
in a week means you are probably hiring one, and asks. It works out that the
thing you keep putting off is three forms and ten minutes, and brings you the
forms. There is no separate coach to switch on; this is the assistant's own
job, and it is governed by the personality you wrote for it. Until you switch
on **Message me first** it only practises: it plans and decides, and keeps
what it would have said for you to read.

The idea is one sentence: **code gives the assistant a body, and the model
makes every judgement.** There are no question lists, no fixed check-in
times and no escalation ladder. What the code provides is what a person in
that role would need to do the job themselves:

- **Senses.** Which device you are on and how long since you were active on
  each, whether you are in a meeting or on a call, what is next on the
  calendar and where the free stretches are, and each day's first and last
  sign of you — so it learns when your day really starts and ends.
- **Hands.** A card on the desktop's panel with answers to pick and room to
  reply, a message on your phone, a word in a voice session, or a call — or
  saying nothing. Each reports back what came of it.
- **A memory of you.** What it learns goes into its memories, a dated record
  goes into its own journal, and one note it rewrites every night — *the
  picture* — holds what is true now: your priorities, the efforts under way,
  guesses it has not checked, the questions it has, and the plan for today.
- **Its own alarm clock.** It decides when to look next ("when the 2pm
  ends"), and the day wakes it too: a meeting ending, you coming back to the
  desk, an answer.

Your priorities for the month, the week and today — said in your own words,
and expected to change, in Settings → About you under *What matters now* —
guide it, with your goals, projects, tasks, habits and calendar.

### The dream plans the day

There is no separate nightly routine for this. The **nightly dream** that
reads yesterday also plans today: it reads your priorities, goals, tasks and
calendar as well, prepares work you keep putting off, rewrites the picture
and sets when it will first look in. Its final message says what it
*noticed*, what it *proposed*, what it *planned* and which memories it
*confirmed*. A day with nothing in yesterday is not skipped, because the plan
for today still needs making. Every dream — nightly, weekly, monthly — runs on
the Deep model at extra-high effort.

### Quick looks, and thinking a change through

Through the day the Fast model takes a quick look when something happens and
decides whether this moment calls for anything — usually not. Every contact
has to clear a bar first: specific, grounded in something it saw, tied to
something you said matters, carrying an offer you can take in one tap.
Otherwise it says nothing.

When a look finds that the day has changed shape, it asks for a **daytime
run**: the nightly dream again, with the reason it was woken, to think the
change through and, if it is warranted, move the plan. These are limited to
a few a day, and you can ask for one yourself with *Think now*.

Two conversations a day are fixed — one near the start of your day and one
near the end — so the habit of talking to it survives. When and where they
happen is its call: on a morning of meetings the first one is two lines on
the desktop at 11:32, and an evening on the couch goes to the phone.

### What stays as code

Promises and limits. Reminders you set, event alerts and deadlines fire
regardless. Your night is your **Quiet hours** (22:00 to 07:00 when you have
not set any): the assistant never calls and sends nothing at all unless you
have been up in the last twenty minutes. Its day turns over at four in the
morning, so half past midnight is still last night, not a new morning. Every
contact carries its *why now*.

Where to find it:

- **Settings → Assistant → Initiative** holds whether it may message you
  first, whether it may call, **How much it follows up** (Gentle, Steady or
  Firm), and how many messages, deeper reviews and quick checks a day it may
  spend. **Quiet hours**, linked there, is your night.
- **Settings → About you** holds what matters now and the days it leaves you
  be, when you are ill or away.
- **Settings → Memory** shows the picture, as *What’s going on in your life*,
  to read or open as a note.
- **Background work**, in Activity, shows today's contacts and what
  came of each, when it means to look next, and **Think now**.

Until you turn **Message me first** on, it is in *practice mode*: it thinks,
plans and keeps every contact it would have made as held, so you can read a
few days of it first and nothing reaches you.

### Habits that survive a bad week

Habits are read the way a person reads them: *12 of the last 14 days*
first, the streak second. A target can have a **tiny version** — five minutes
of a thirty-minute walk — that counts as kept. Kept streaks earn **shields**
that cover a missed day, **pauses** (ill, travelling) drop out of the maths,
and coming back after a miss earns Karma of its own. A day can lose at most
40 Karma. Lifetime Karma earns seven **ranks**, from Shishya to Siddha, that
never fall, and **Milestones** mark real change — a goal reached, four weeks
kept, coming back three times — never time spent in the application.

## Windows come back where they were

An app can have a window of its own. The ones open when Jatayu quits, updates
itself or crashes are opened again at the next start, once the vault is
unlocked, each on the monitor and at the place and size it had; closing one
yourself is what makes it stay closed. After a start that shows no main window
they wait for it to be brought up, unless an update is why it shows none, and
under the windows' lock they wait for the password. This is kept per computer
(`windows.json` beside the other settings, not in the vault), and per
arrangement of monitors: a window moved to what is left when a monitor goes
keeps its place for when Jatayu next starts with that monitor there.

| Desktop | Size | Place and monitor |
|---|---|---|
| Windows, macOS, Linux on X11 | yes | yes |
| GNOME on Wayland | yes | with our GNOME extension, which is asked over D-Bus |
| other Wayland desktops | yes | no: a program is neither told nor allowed to choose |

`crates/jatayu-app/src/windows/keep.rs` watches and restores;
`windows/places.rs` is the arithmetic.

## Each app as an application of its own

On Linux and Windows an app can have its own icon among the computer's
applications or in the Start menu, "Jatayu Tasks". It opens a window on that
app, which the desktop counts as a separate application, with its own place in
the dock, the taskbar and the switcher. It is added from the app's right-click
menu in the app bar, or from the command bar, and Settings → General → This
computer lists what is added. Home is Jatayu itself and the Assistant's mark is
Jatayu's own, so neither has one. A Mac has none: Jatayu's Dock menu lists the
apps, each opening in a window of its own. The plan and its reviews are in
[plans/separate-apps.md](plans/separate-apps.md).

**One process.** Only one process may write a vault, and the workers, the tray
and the keys are already in one. A process for each app would have to reach an
unlocked vault over a local connection that does not exist and would need
guarding. So an app window is another webview of the same process, and only its
identity to the desktop differs. A crash takes every app with it, and the
desktop's notification and sound settings know one Jatayu. Screen time folds
the apps' ids back into Jatayu.

**The disk is the only record.** Linux gets a desktop entry and an SVG in the
person's data folder, with `TryExec` so that the entry vanishes with the
program; Windows a shortcut in their own Start menu and an `.ico` in their
local app data (`jatayu_os::appicon`). Nothing beside them says what was added,
so an icon deleted by hand stays deleted. At start an icon naming a program
that is gone, or written by an older version, is written again; one that
belongs to another copy still there is left alone. No administrator is needed.
Both Windows installers (`crates/jatayu-app/windows`) remove the shortcuts and
pictures of whoever uninstalls, and leave them through an update. With the
first icon Linux also gets a hidden `app.jatayu.Jatayu.desktop`, where no
package installed one, because the portals ask for it; it goes with the last.

**An identity per window.** The id is `app.jatayu.Jatayu.<section>`, the
section because labels change. Only an app with an icon gets one, since a
desktop draws a blank icon for an id it has no entry for
(`windows/identity/`):

| System | How |
|---|---|
| Wayland | the app id, said each time the window is mapped, since it is forgotten when the window is hidden |
| X11 | `WM_CLASS`, set before the window is first shown |
| Windows | `System.AppUserModel.ID` and the app's picture on the window, cleared before it goes; the shortcut carries the same id |

The process keeps one identity for notifications, portals and the badge,
whichever icon started it.

**Starting.** An icon runs `jatayu-app --app <section>`. The arguments are read
by one parser (`launch.rs`), which accepts only a known app and never takes an
address or an item from there. With Jatayu running, the second process hands its
arguments over and exits, and the running one opens or raises that window.
Otherwise it is a hidden start, in the tray, with the app's window beside it. A
desktop lets a window come forward only with the token its launcher gave, and a
second start passes on arguments and not the environment, so on Linux the
program first runs itself again with the token among them (`--activation`).
The raise goes through GTK, since Tauri's `set_focus` does nothing for a window
not yet shown.

Three things are kept from going wrong at such a start. Every window's page may
start at once, so one lock is held over each way a vault is opened, or the
second opening would leave it read-only. Setting up, opening, connecting to or
replacing a vault is the main window's alone: an app window hands over to it,
and `capabilities/main.json` grants those commands to the main window only, so
the shell refuses them whatever the page does. And if the vault last looked at
was another computer's, the main window opens instead, since that is where it
is connected to.

**One lock over the windows.** An icon is a way into an open vault from
outside, so the screen lock belongs to the shell and not to a page
(`windowlock.rs`). `Ctrl/Cmd L`, the idle timer and the Lock button set it,
every window covers itself, and a window opened under it starts on the lock
screen. It is written to `window-lock.json` with the vault it is for, so
quitting does not get past it. A vault with no password has none, and there
`Ctrl/Cmd L` hides only the window it was pressed in. The Lock button drops the
key as well, so it first waits, for three seconds at most, until every other
window has written what it was still saving. The shell lifts the lock only when
it has itself seen the password or the recovery code accepted. A recovery code
being shown stays on screen, or it would be lost, and its window locks as the
person leaves it. It hides windows
and no more: commands are not refused under it, and mail cards and the tray's
next meeting go on.

**Staying and going.** Closing an app window saves and closes that window.
Closing the main window hides it while the tray icon is up, an app window is
open, or there is work to stay for and a hotkey to come back by. Closing the
last app window quits Jatayu only when the main one is hidden and there is
neither a tray icon nor such work. Quit, in the tray, closes everything. The
first app window closed with the main one hidden says once that Jatayu is still
running. The hidden main window still routes the tray, the badge and
notifications, so a hidden start whose main page has not asked for the vault
within twenty seconds shows the window. One that has, and is waiting on the
keychain, stays hidden.

**Where things go.** A notification clicked, a card on the panel, or a link
followed from another app's window goes to that app's own window if it is open,
and to the main one otherwise. Settings, and anything that names no app, goes
to the main window. Nothing opens a window by being followed. A call rings in
one window: the one with the keyboard, else one that shows, the main one first,
else one that is minimised.

## One vault, many windows

A vault can be served to other copies of this application. A client is not a
thin viewer: it is the same app, with its own window, its own tray and its own
keyboard, whose Rust side forwards every command to whichever machine holds
the vault. That machine keeps the key, the search index, the calendar feeds
and the assistant. A client keeps a device token and nothing about the data at
all.

```
  laptop A (holds the vault)            laptop B, or a phone
  ┌──────────────────────────┐          ┌──────────────────────────┐
  │  window ─┐               │          │  window ─┐               │
  │          ├─ the service ─┼── TLS ───┼─ RemoteClient            │
  │  server ─┘        │      │          │      pins one certificate│
  │              the vault   │          │      no key, no data     │
  └──────────────────────────┘          └──────────────────────────┘
```

Turn it on in **Settings → Devices → Share on your network**, press *Add a
phone or computer*, and carry the link it shows to the other machine — pasted,
or scanned off the QR code beside it. There is a headless shape too, for a
machine under a desk or in a container:

```sh
jatayu --vault ~/vault serve --pair          # prints a link and a QR code
```

It starts **locked** unless given a password, so an unattended server need not
keep one in an environment file: the first client to connect unlocks it.

### What the link is, and why a self-signed certificate is stronger here

```
jatayu://pair?host=100.64.0.12:7397&fp=<sha256 of the cert>&code=<one-time>&name=Journal
```

There is no certificate authority in this story and there should not be. A
self-hoster on a Tailscale network has no public name to get a certificate
for, and requiring one would make "share this vault" a task with a
prerequisite. So the server signs its own and the *fingerprint* travels out of
band — in the link a person carried from one screen to the other. A client
trusts exactly that certificate and nothing else, which is a stronger promise
than the public web makes: no authority anywhere can issue one it would
accept.

The order of the pairing exchange is the security of it. The certificate is
fetched, its fingerprint compared, and only then is a client built that trusts
it; only then is the one-time code spent. A mismatch stops before anything
secret is sent, and costs nobody their code.

### The parts that are load-bearing rather than decorative

- **Unlocking is rate limited, because its cost is the attack.** Each attempt
  burns 64 MiB of Argon2 by design. That is a fine cost to impose on somebody
  typing a password and an excellent denial of service to hand a stranger, so
  attempts run one at a time server-wide and a device that keeps guessing is
  turned away.
- **Behind a proxy, the caller is who a named proxy says.** A household server
  counts wrong names, passwords, codes and tokens against the address they come
  from. `--trusted-proxy` (`JATAYU_TRUSTED_PROXY`) names the proxies, and only
  from those is the last hop of `X-Forwarded-For` that address; it is off
  unless set. The passphrase page counts apart from tokens, and a valid
  administrator's token is admitted while its address is held.
- **A device token is hashed at rest** and expires after a month unused. It is
  a bearer credential to an unlocked vault, so on a client it goes in the
  operating system's keychain — and where there is none, connecting is refused
  rather than the token being quietly written into a settings file. The
  difference between "in your keychain" and "in `~/.config`" is exactly what
  somebody choosing to self-host cares about.
- **Pairing another device is never something a paired device can do.** The
  `admin` scope is not issued over a wire, because a device that could pair
  another would make revocation a suggestion.
- **A retried write is answered from the first attempt.** Over a dropped
  connection a save lands and its answer does not, so the client retries — and
  the conditional save would refuse the retry as a conflict against its own
  earlier write, offering "keep mine" for something already saved. Writes
  carry a request id, and a repeat is answered from the record, including one
  that is still running. A command with an id runs to its end though the
  connection it came on has gone, so a repeat never finds one half done. A read
  may carry an id too, and is kept for a repeat if it took two seconds.
- **A dead connection is found out, not waited for.** A phone puts the app to
  sleep with its connection open, and wakes with one that carries nothing and
  says nothing. So the client opens a new one when the app comes to the front,
  when nothing has been heard for 45 seconds, when a request breaks under way,
  and when one has waited and the computer answers on a new connection and not
  on the old. What is safe to send twice is then sent once more. See
  `client/line.rs` and `docs/plans/step-help.md`.

### A lost device, and a forgotten password

A person sees and removes their own devices from any of them: a remote or web
window lists them under Settings → Devices (`list_my_devices`,
`remove_my_device`, answered by the router, only ever the caller's own, and
never to a token narrower than the whole vault), and `jatayu devices` does the
same beside `jatayu pair`, over the same control socket. A device that is
removed loses its event stream, its sockets and its running answers within
seconds. Changing the password on a server, or setting one with the recovery
code, clears what every other device kept to open the vault after a restart,
and offers to sign the others out; MCP tokens and tokens that only add records
are left, since neither opens anything.

With the password forgotten and no paired device at hand, `/v1/recover` takes
the recovery code and a new password, pairs the device as signing in would and
answers the replacement code. It is throttled and timed as sign-in is, a wrong
name, a missing code and a wrong one read the same, and on a server holding
one vault it takes the pairing code too, so it is open only while pairing is.
`hello` says whether a server takes it (`recovery`).

A browser does the same through `POST /web/recover`, behind the gate and the
lockouts of sign-in, and needs no pairing code. It pairs nothing, and every
device is told that the password was changed from a browser.

### The trade, stated where somebody turns it on

A machine serving a vault can read it, because it is the machine holding the
key. That is a *different* trade from keeping a vault on a Postgres server,
which only ever sees ciphertext — and the sharing switch says so rather than
leaving it in a document.

There is also **no offline mode**. A client keeps no copy, which is the whole
point of the arrangement, so it shows nothing at all when the machine holding
the vault is unreachable. The connect screen says that too.

### Adding an app does not mean touching any of this

Every one of the things a vault can be asked to do is an entry in
one table in `jatayu-service`, and a domain contributes its own slice of it.
An entry declares the scope it needs, the effect it has and the change it
emits, so authorisation, live refresh and the generated client are all *data*
rather than code somebody has to remember to extend.

That claim was tested by accident. Home, Areas, Goals and Purpose landed after
server mode did, and reaching every client took one module, one scope, two
change kinds and a regenerated client. Its quick actions became four rows in
the same action table the keyboard and the bar at the top read. There is a
test — `a_client_can_use_the_records_that_arrived_after_it` — whose whole job
is to keep that true for the sixth app.

### Two transports, one router

TLS over TCP for other machines, and a **local socket** for processes
belonging to the same user, always on while a vault is open. The second is not
an afterthought: the operating system already vouches for the peer, so there
is no token and no certificate, and it is how `jatayu` will write through a
running app instead of coming up read-only beside it.

### The event stream, and noticing a gap

A client keeps one event stream open. The server numbers what it says: each
event's id is the run of the server and a position, and one the client may not
hear still goes as a bare id, so its position keeps up. A stream opens by saying
where it starts. A client that comes back to the place it left has missed
nothing and reads nothing again; a restart, a lag or any other place means it
missed something, and it runs one catch-up (a window hears this from its shell
as `jatayu://stream`: `up`, `down`, `missed`, and then does what a browser
does). One rule covers silence and sleep: a stream that has heard nothing for 45
seconds of wall clock, three keep-alives, is dropped and opened again.

### What a caller may do, and where the vault is

A page never draws a control that can only fail, and never works that out from
the platform. `app.can` says what the device holding the vault can do.
`app.mayChangeDestinations` and `app.mayAddPrograms` come from the command
`caller_may`, which asks the functions that enforce them; where the answer is
no, the saved value is shown read-only with a sentence saying what would allow
it. Where the vault is, and what it is called on screen ("this phone", "this
computer", "the computer that holds your vault"), is answered only by
`ui/src/lib/shell/where.ts`, and `ui/scripts/platform-questions.test.mjs` holds the
list of components that still ask what they run on, which may only shrink.

On a server of several people, somebody signed in on a phone or a browser may
change where their data or a key goes after typing their password again, and
their other devices are told. A token for an AI tool or a keyboard never may,
and a personal server still refuses: there a computer's link is made at the
computer. A provider's sign-in on a computer's vault also accepts the address
pasted by somebody signed in, as well as its own loopback, so an account can be
added from a browser or a second computer.

### Copies of different ages

A phone's app comes from a store and a household's server is updated by
whoever runs it, so the two ends are rarely the same release. Each says its
protocol number and the oldest one it still speaks with (`PROTOCOL` and
`MIN_PROTOCOL` in `jatayu-service`): the server in `hello`, a client in
`X-Jatayu-Protocol` and `X-Jatayu-Min-Protocol`. They work together when each
is at least as new as the other's oldest (`wire::speaks`); a copy from before
the second number speaks only with its own number or newer. Otherwise the app
says which of the two to update.

The number rises when something is added that a client may rely on; the oldest
rises only when a command, an argument or a result is removed or changes
meaning, and a release keeps serving the clients of the last 90 days. So a
removal ships first with the old way still answered. A command the other copy
does not have says that the computer with the vault needs updating, and a field
an older client has never heard of is kept from the stored record where the
vault protects it (`crates/jatayu-service/tests/older_client.rs` lists them).

### Lists notice writes they did not make

Every command that changes something says what it touched. A window ignores
its own — compared by origin on the server side, so a save never reloads the
list it was made in — and reloads for anybody else's, coalesced, because a
calendar sync writes a thousand events and drawing the grid a thousand times
is not a plan.

Home is the exception to "ignores its own". What it shows was made somewhere
else — a habit tapped on its card, a mood or a task typed in the bar — so with
Home on screen a reading or a task this window wrote is read again a moment
later, only the parts of Home it can have moved. A task ticked there keeps its
place until the next whole read.

### Two locks, because a screen is not a key

There used to be one. `lock` dropped the data key, closed the store and threw
every client looking at that vault back to a password prompt — which is far
too big a hammer for a keyboard that has been idle a quarter of an hour, once
the machine holding the vault is serving it to a phone in the other room and
running the assistant's routines.

So there are two.

| | Screen lock | Vault lock |
|---|---|---|
| What it does | Windows hide what they are showing: on a computer every Jatayu window there, on a phone or in a browser that one | The key is dropped; every client goes back to a password |
| Who it is for | Each computer, phone or browser, itself | Everybody |
| How | `Ctrl/Cmd L`, the idle timeout | The app bar's Lock button, "Lock the vault everywhere", quitting, or the *forget the key* timer |
| Coming back | Prove who you are | Open the vault |
| The assistant | keeps working | stops until somebody types the password |

Coming back asks one of two questions, and the lock screen is the same screen
either way. `verify_password` derives the key, compares the tag on the wrapped
one and throws the result away: proof of the person, opening nothing. It costs
the same Argon2 derivation an unlock costs, deliberately, and the server puts
it behind the same rate limit and the same lockout — a screen that was cheaper
to guess at than a vault would simply become the way in.

**Forget the key after** is the heavier of the two and starts at *never*,
because the machine holding a vault is serving it. Quitting always forgets it.
And a vault can be told to open itself when the process starts, which puts the
key in this computer's own keychain: as safe as your login here rather than as
safe as your password, said plainly where the switch is, and off unless you
turn it on. It exists for one reason — a laptop that rebooted at three has a
seven o'clock brief to deliver.

Neither of these is the lock of the computer itself. When the computer's own
screen locks, the vault stays as it was, so briefs, mail and routines go on, and
only talking stops: Jatayu does not listen for its name, no conversation begins
from the key or the window, and one going on ends. Anybody can be standing at a
locked screen, and a spoken question is answered aloud from the vault. A phone is
the exception, since a call goes on with its screen off. See
`jatayu-app/src/screenlock.rs`.

The other half of the split is who counts as a person. `Vault::read` and
`Vault::write` no longer defer the timeout themselves, because they cannot see
who is asking and the assistant reads this vault every minute of every day. The
service defers it instead, for every caller except the assistant's own.

### In a browser, on your tailnet

The same interface, in a web browser on your phone or a borrowed laptop, with
nothing installed there. Turn it on in **Settings → Devices → Open in a
browser**, or start a headless server with `--web`:

```sh
jatayu --vault ~/vault serve --web           # prints the address to open
```

The vault password is the login. Typing it unlocks a locked vault, or proves
who you are to one that is already open — it is checked every time, never
skipped because the desktop has the vault open. Locking the vault, from
anywhere, signs every browser out; so does an hour untouched, and this
browser's own lock screen.

It answers **only devices on this machine's tailnet, signed in to Tailscale as
you**, and there is no setting that widens it. The listener binds this
machine's Tailscale addresses and nothing else — not every interface, not
loopback, so not Funnel or `tailscale serve` either — and every request, the
login page included, is checked against tailscaled's own record of who is on
the other end. The certificate is the one Tailscale issues for the machine's
tailnet name, so the browser trusts it with no warning to click through.
Once per tailnet: MagicDNS and HTTPS certificates on in the admin console.
Once per machine: `sudo tailscale set --operator=$USER`, so the app may ask
for that certificate. Then open `https://<machine>.<tailnet>.ts.net:7400/`.

What only the desktop can do stays there: the tray, the OS-wide keys, windows
of one app, recording a meeting and the screen-time collectors. An account that
signs in through Google or Microsoft is added by pasting back the address of the
page the sign-in ends on. The design, and where a
plain WireGuard network or a self-generated certificate would slot in, is in
[`docs/plans/web-access.md`](plans/web-access.md).

## Letting another agent in

The assistant in the rail is not the only thing that can use this vault's
verbs. The same catalogue — with the same
descriptions, the same schemas and the same rules — is served over the
[Model Context Protocol](https://modelcontextprotocol.io), so Claude Code,
Claude Desktop, an OpenAI agent or anything else that speaks MCP can read a
day, add a task, write a note, or, once an account allows it, search, read,
draft and send mail.

Mail's tools are on this list by the same per-account switches
[Accounts](#accounts) describes — reading, drafting, editing, removing and
archiving on by default, sending off, and asked about first unless the account
says otherwise — checked per call against the account
a request names, so an MCP client can be read-only on a work account and
fully open on a personal one, and the switch it tripped is named in the
refusal.

Off by default. There is a switch and a port in Settings, under Connections,
and the trade is stated on that screen rather than in this document:
the agent on the other end is somebody else's program, and what it reads goes
into its context.

```
Settings -> Connections -> Other AI tools
```

**Create access key…** there issues a token and shows it once. It is a
device like any other, listed there rather than among the paired phones, and
removing it is the same act.

**In Claude Code:**

```sh
claude mcp add --transport http jatayu http://127.0.0.1:7398/mcp \
  --header "Authorization: Bearer <the token>"
```

**In a client that only launches a command:**

```json
{ "mcpServers": { "jatayu": { "command": "jatayu", "args": ["mcp"] } } }
```

`jatayu mcp` is a pipe, not a second server: it forwards to the port above
and holds no vault of its own. That is not tidiness — the second process to
open a vault opens it *read-only*, so a server that opened one beside a
running app could list your tasks and never add one.

### What it will not do

Three rules, and none of them is a setting on the client's side.

**A locked vault offers nothing.** Not a filtered list and not an error —
`tools/list` comes back empty, which is the accurate statement about what a
locked vault can do. Unlock it and the server says so, and a client that
asked to hear about changes picks up the catalogue without being restarted.

**Deleting is off unless you say otherwise.** With the switch off, the tools
that remove something are not in the list at all rather than in it and
refused. A refusal that explains how to get past it is not a refusal: the
message would say "call again with confirmDestructive", and a model reads
that and does exactly that. Turn it on and the client's own approval prompt
is what stands in front of a delete — which is somebody else's interface
enforcing this vault's rule, so it is a deliberate choice and the panel says
what it means.

**Passwords are not in the catalogue.** A domain marked secret is absent from
what the assistant is offered and absent from this too, and there is no flag
that changes it. See *Web search is a facility, not a feature* for the same
reasoning applied to the other direction.

You can also narrow what a token reaches — tasks and notes but not the
journal, say — when you issue it.

### Local, and meant to stay that way

The server binds to `127.0.0.1` unless you pick an address, and checks the
`Origin` header on every request: one that is present and is not a local
address is refused outright. That is not paperwork. A plain HTTP server on a
loopback port is otherwise reachable by any web page you have open, through
DNS rebinding, and this route has no pinned certificate in front of it the
way the sharing port does. An *absent* `Origin` is allowed, because that is
what every client which is not a browser sends.

`GET` is the notification stream an older client opens to hear that the vault
has unlocked — newer ones ask for it by name instead. `DELETE` is refused.

Serving it across a network works — the address picker offers what this
machine has, best first — but put it on a WireGuard or Tailscale address
rather than a coffee-shop wifi.

### On a machine with no screen

`jatayu serve` takes `--mcp`, which serves the same endpoint beside the
vault server. The port and the token come from `mcp.json`; the *decision*
does not. A switch thrown in a settings panel, by somebody at a keyboard, for
a listener that answers only to that machine is not the same act as starting
a daemon other people can reach — and a configuration directory travels, in
synced dotfiles or a shared home or an image built from somebody's laptop.
So the switch is not read here, and `serve` says so on startup when it finds
one set rather than ignoring it quietly.

```sh
jatayu serve --mcp                      # loopback, from mcp.json
jatayu serve --mcp --mcp-listen 0.0.0.0 # reachable, and it will say so
```

The second of those is plaintext on a network — there is no TLS on this
endpoint, because an MCP client has nothing to pin — so it warns, and it is
never what you get by default.

Hosted connectors, where ChatGPT or claude.ai reach in from the cloud, are a
different thing and are not supported: they need a public HTTPS endpoint and
an OAuth server, which is a great deal of machinery for a journal on a desk.

## Reaching other services

The other direction: the assistant using somebody else's MCP server.
Settings → Connections adds one. About 320 services are presets that fill in
the form, under headings and with a search: GitHub, GitLab, Slack, Notion,
Jira, Salesforce, HubSpot, Harness, Datadog and the rest. Any other server can
be added by its address or by the command that runs it. Each card says what
adding it takes: an account, a key, or an app made at the service. Each
connection is one account, so a work Slack and a club Slack are two
connections, each with its own sign-in. The Google Chrome preset starts its
server with usage statistics, Chrome UX Report look-ups and update checks
switched off; a connection saved earlier keeps the arguments it has.

There is no Slack code and no Linear code. A connection is only three
things: a URL (Streamable HTTP) or a command (stdio), a way to sign in (none,
a pasted token or headers, or OAuth in the browser), and whatever tools the
server lists. In the browser, Jatayu says who it is with a small public page,
`https://getjatayu.app/oauth/client.json`, where the service reads one, and
registers itself on the spot where it does not. Nothing about the person is in
either. The answer is taken only from the service that was asked.
Tokens, header values and environment variables are sealed in the vault, one
secret per connection, and never handed back to the interface. A connection
that runs a program is neither added nor started on a shared server.

The assistant does not get every tool of every server in front of it.
Datadog's server alone lists more than a hundred. Instead it gets two tools:
`find_connection_tools` searches what the servers list, and
`use_connection_tool` calls one. What a call is allowed to do is set per
tool, in the panel:

- **Allow** runs it without asking.
- **Ask** shows a card with the connection, the tool and the arguments. The
  card begins with your name for the connection, holds the server's names for
  the tool to one short line, and writes out characters nobody could see.
- **Off** refuses it, and leaves it out of the search.

A tool that says it only reads starts on Allow, and everything else starts
on Ask. That is the server's claim, so once anybody else's writing has
reached the conversation (a mail, a page, a Slack message), only an Allow
you chose yourself runs without asking. Whatever a connection returns counts
as that kind of writing.

Routines and background jobs may use only the connections switched to allow
them. With nobody to ask, a tool that would ask is refused there. The design
is in `docs/plans/connections.md`.

## Encryption

```
password ──Argon2id(random salt, 64 MiB)──▶ KEK ──unwraps──▶ DEK ──▶ records + media
```

A random 256-bit data key encrypts everything. That key is itself stored
wrapped by a key derived from your password with Argon2id. Changing your
password re-wraps the data key — instant, no matter how large the journal.

Records are sealed with **XChaCha20-Poly1305**, each bound to its own identity
as associated data, so an attacker with write access to the store cannot move
one entry's ciphertext over another and have it decrypt. Attachments are
sealed in 256 KiB chunks, each bound to its blob address and position, which
is what lets a video seek without decrypting the whole file.

**The password cannot be reset.** It is not stored anywhere. What there is
instead is a **recovery code**: a second wrapping of the same data key, under
a random code shown once when the vault is made. The code opens the lock
screen's "Forgot your password?", where a new password is chosen. It can be
declined, after being asked once more, and made or replaced in Settings →
Security, which stops the old one working. A vault from before codes were
offered to everybody is offered one, once, on Home. Without the password or
the code the vault stays shut.

**A phone that keeps its own vault** keeps the data key too, in the
Keychain or under the Android Keystore, so the vault opens by itself and
background work can run; the app lock guards the screen. The key is named by
the vault's folder as seen from the app's own, because an iPhone moves that
with every update, and a Files folder inside it is followed the same way.
Pressing **Lock** (with App lock off) forgets the key: the app's start, a
background pass and a button on the lock screen then leave the vault shut
until the password is typed, which keeps the key again. A lock the app sends
by itself, having found the vault locked, forgets nothing. Android copies
none of the app's data, to a cloud backup or to another phone.

### What is *not* encrypted

The SQL backend keeps a few structural columns in the clear so date-range
queries and pagination stay index scans: `journal_id`, `local_date`,
timestamps, and the starred flag. Titles, bodies, tags, locations,
file names and media are all sealed. Someone with the database learns *that*
you wrote on 14 July and never what you wrote — and on the Postgres backend
"someone with the database" includes whoever runs the server, which is the
whole of what a hosted vault costs.

The task tables make the same trade for the same reason — a board filters by
status and a calendar by day, and both would otherwise decrypt every row on
every draw. In the clear: the shape of the task tree (`project_id`,
`parent_id`), a task's `status`, `priority` and `due_date`, and a block's
start, end and day. Sealed: every title, description and tag. The file says
that four things are blocked and never what they are.

The calendar tables go further in one respect. A subscription URL is a bearer
credential — anyone holding one can read that calendar until it is revoked —
so it is sealed along with the calendar's name, and only `calendar_id`, the
two date columns and the start instant are in the clear. The file says that
you have three calendars and which days have something on them.

Mail says more than that. Beside each message are its date, its flags, its
size, whether it has attachments and which tab it is filed under, and
`thread_sort` holds **the category each conversation is sorted into**, since a
list is filtered by it. The built-in ones have words for ids (`needs-you`,
`people`, `receipts`, `calendar`, `codes`, `pitches`), so the file says which
conversations are receipts or sign-in codes. A category somebody made has a
random id, and its name is sealed. Which conversations hold an invitation, and
which the Screener is holding, are clear too. Senders, subjects and bodies are
sealed.

The library makes the same trade, and the *names of the shelves themselves*
are sealed: a database that said "Books" and "Movies" would be telling
somebody what sort of person keeps it. What is clear is what an index scan
needs — which shelf, what status, your rating, whether you starred it, the
year, the finish date, and a log row's date and event. So the file says that
somebody rated eleven things highly in March and never what any of them
were.

The Feed seals what you follow as the calendar seals what it subscribes to:
a feed's address, its name, its folder and every word of every story. A
private feed's address — a paid newsletter's, a Patreon's — is a bearer
credential. What is clear is which source a story came from, when it was
published, whether it has been read or saved, and a *keyed* hash of its
address, which is what makes a refresh idempotent and folds one article
arriving from two places into one row — keyed by a subkey of the vault's own,
so the column cannot be checked against a list of known addresses. The file
says that somebody follows twenty-three sources and read forty stories on
Tuesday, and never what any of them were.

The readings table goes furthest of all: the **value** of every tracked number
is a clear column too.
That is the trade the whole tracking domain is built on — a year of readings
is thousands of rows whose entire purpose is to be summed, averaged and
counted, and sealing the number would make every chart a full decrypt of the
vault. What stays sealed is the part that identifies anything: the tracker's
*name*, its unit and its cadence, all inside its own record's payload. The
file says that tracker `7f3a…` was `500` at 08:12 on the 14th, and never that
`7f3a…` is a drug.

An observation keeps in the clear the record it came from, the app, the day
and the instant, and seals every number and condition. The file says that a
transcript was measured on a Tuesday, which the transcripts already show.

Notes go further and leave almost nothing: a pin and two timestamps, which is
what orders the list. The *title* is sealed with everything else, and that
matters more here than it does for an entry — a note is named, and its name is
the part that would give it away. So the file says that somebody keeps eleven
notes and pinned two of them.

The assistant's own tables are the same shape. In the clear: that a routine
exists, and that a run started at seven this morning and nobody has read it —
which is what the count on the app bar and the log under each routine are
ordered by. Sealed: what the routine is for, and every word the assistant said
about it.

Other tables keep the same kind of thing clear: when a meeting was recorded and
how far it has got; when a stretch of screen time began and ended, never the
app or the title; what kind of work the assistant prepared, for which day, and
what became of it; and, for the Files folder, each file's size, kind, dates,
rating and which app it came from. The folder itself is plain files, but for
what is sealed in it: Health documents, the journal and note files of a vault
made with a password, and whatever else its owner chose.

The **profile** is the one table in the whole schema with *nothing* in the
clear. There is no index to build over a single row, and what is in it — a
name, a birthday, where somebody lives, a paragraph about their family — is
the most identifying thing in the vault. It goes in the envelope whole.

Areas and goals make the same trade one step up. In the clear: which area a
goal is under, its status, its horizon, the ordering — and, in the `purposes`
table, which record is filed against which. Sealed: every name, title and
note. So the file says that goal `7f3a…` is active under area `91c0…` and took
three hours on Tuesday, and never that `91c0…` is "parent". That is what makes
the balance report one grouped scan rather than a decryption of the vault, and
it is the same argument every table above makes.

If that trade is unacceptable, the storage abstraction is the answer: a
backend that seals the index columns too — at the cost of full scans — drops
in without the rest of the app noticing.

## Leaving with your writing

Encryption you hold the key to is half of a promise. The other half is that
the door is not locked from the inside: an application that can only be read
by itself is one you are trapped in, however good its cipher.

**Settings → Import & export** writes your vault out as a folder of files other
programs already read, and reads such a folder back. There is no Jatayu format
anywhere in it.

| App | What you get |
|---|---|
| Journal | Markdown with YAML front matter, one file per entry, filed by journal and named by date |
| Notes | the same, flat — a folder that drops straight into Obsidian |
| Tasks | `- [ ]` checklists, one file per project, plus `time.csv` and `time.ics` for the hours |
| Calendar | `.ics`, one per subscription, plus a table of where each came from |
| Library | CSV, one file per shelf, with that shelf's own columns |
| Tracking | CSV, one file per tracker: date, time, value, note. Measured observations are a table of their own, one row a value |
| Areas and goals | one Markdown page, a heading per area and a checklist item per goal |
| Assistant | transcripts as Markdown. **Export only** — see below |
| You | one short page of what the assistant has been told about you |

The whole is a zip, because that is what all three desktops open by
double-clicking, with a `README.md` at the root explaining itself to whoever
finds it in ten years and an `jatayu.json` saying what is in it. Attachments
are a switch, and the dialog says what they weigh before you throw it.

A transcript does not travel, so an observation is all that carries how a
meeting went. Its table has a row for each value: day, time, zone, measure,
value, unit, method, what was true at the time, and what it came from, enough
to put the whole observation back. An imported one keeps its origin and opens
no meeting. Importing twice changes nothing, and an import never replaces
figures worked out by newer code, or ones whose transcript is in the vault.

### An app declares its own

```text
  Portable ── spec()    what this is, and what shape it is written in
           ── tally()   how many records there are to hand over
           ── export()  write them, into a folder that is yours alone
           ── import()  read them back
```

One trait, in `jatayu-transfer`, implemented once per app and registered in
one list. Nothing else learns that an app exists: the chooser in settings is
drawn from the specs, so is the archive's manifest, so is its README, and the
commands take a list of part ids they never interpret. The sixth app becomes
exportable by being written — which is the same argument that made the command
table a concatenation of per-domain slices rather than a match arm somebody
has to remember.

Each app owns a folder in the archive and can see nothing outside it: on the
way out every name it writes is prefixed, and on the way back in it is only
offered the files under that prefix. Two apps cannot collide, and one cannot
read another's records by reaching into its folder. That matters most for the
app that will one day hold passwords.

### The Markdown wins, and the sidecar is why it can

An entry is a rich document, and Markdown cannot say quite everything one
contains — an embedded video, a table, a highlight. So each is written twice:
as the `.md` everything else reads, and as the exact tree in a hidden
`.jatayu/` folder beside it.

On the way back in the sidecar is preferred **unless the Markdown has been
edited since**, which is what the digest inside it is for. Editing an exported
entry in a text editor is one of the two reasons anybody exports one; a
sidecar that silently overrode that edit would make the feature a trap.

A folder with no `.jatayu` at all — somebody's own notes, a folder from
another program, an archive rezipped by a tool that dropped the
dot-directory — imports from the Markdown alone. That path is not a fallback
that happens to work: it is the one that has to work, because it is the only
one another program can produce. A bare `notes/Shopping.md` with no front
matter arrives as a note called "Shopping"; a `journal/2026-01-02-a-day.md`
arrives on the second of January.

### What an import will and will not do

It is three steps with a person in the middle: an archive arrives, it is
described, and only then is there a button that changes anything. The
description is not a courtesy. There are two modes and one of them is
destructive:

* **Only add what’s missing** — the default. Anything this vault already has
  is left exactly as it is, so nothing you have written can be lost by it.
* **Replace what’s here** — a record this vault already has is overwritten
  from the file. This is what "I edited the export in a text editor" needs,
  and it is the reason the dry run exists.

Matching is by id, and every record keeps its id in its front matter. Leave it
alone and your edit lands on the record it came from; delete it and the record
arrives as a new one. That is also what makes importing an archive twice a
no-op rather than a duplicate of everything.

One unreadable file does not cost you the other three hundred and ninety-nine.
It is skipped, named, and counted, because a silent skip is how somebody
discovers a gap in a year.

### This is not a backup, and the difference is the point

An export is your writing **with the encryption taken off**. It is a plaintext
file bound for a Downloads folder, so it deliberately leaves out every
credential in the vault: the models' API keys, the tokens paired devices
hold, and the wrapped data key itself. A credential in an export is a
credential leaked.

A backup is the other job. **Settings → Backup** (or `jatayu backup` for
one plain copy by hand) copies the vault *sealed*, opens with the same
password, and keeps the things an export drops -- see
[Backups](#backups). Two verbs, two jobs — which is also why the assistant's part exports
and does not import: a transcript is a record of something that happened, and
a vault whose history could be authored from a file is a vault whose history
means nothing.

### Where the bytes go

Nowhere near a temporary file. An archive is plaintext, and spilling an
unencrypted copy of somebody's diary into `/tmp` — where it would outlive the
session, the lock and very probably the person's memory of having made it —
would undo the premise of the program to save some memory. It is held in
memory instead, dropped when it has been read to the end, dropped after half
an hour regardless, and **dropped the moment the vault locks**, along with the
key.

Neither direction sends a path across the boundary. Everything the app writes
out -- an export, an attachment, copies of files, a page made into a PDF -- goes
through one module of the shell, `handoff.rs`. On the desktop it opens the
platform's own save dialog and pulls the archive straight into the file, so a
four-gigabyte export costs four megabytes of memory. A phone has no save
dialog: it writes into a private folder of the app's cache and puts up the
system's share sheet. Those copies are in the clear, and go when the sheet is
done with them, and otherwise after ten minutes, at start, on lock and when a
connection ends. A copy opened from another computer's vault says that changes
to it are not saved back. A browser
attached to a paired vault has no shell and assembles the chunks itself.
Either way the vault is only ever asked for the next four megabytes, exactly
as it is for a video being scrubbed. The one path with no ceiling at all is
the command line, which writes as it goes:

```sh
jatayu export --list                    # what there is, and how much of it
jatayu export ~/journal.zip             # an archive
jatayu export ~/journal                 # the same files, as a folder
jatayu export ~/j.zip --part notes --part journal --no-media
jatayu import ~/journal.zip             # says what it found, changes nothing
jatayu import ~/journal.zip --yes       # does it
jatayu import ~/some-markdown-folder --yes
```

## Backups

**Settings → Backup** makes sealed, date-stamped copies of the vault -- and of
this computer's own settings -- in a folder or a bucket, on a schedule, and
keeps as many as you say.

| Where | Signed in with |
|---|---|
| A folder | nothing: another disk, a network share, a synced folder |
| Amazon S3 | what this computer already has: `AWS_*` variables, a profile in `~/.aws`, or whatever the AWS CLI can export (SSO and roles included) -- or an access key pasted in, sealed in the vault |
| Anything S3-compatible | the same, with the service's address: Cloudflare R2, Backblaze B2, MinIO, Wasabi, Google Cloud Storage with HMAC keys |
| Google Cloud Storage | this computer's Google sign-in (`gcloud auth application-default login`), a service account key file, or the `gcloud` CLI |

There is no SDK behind either bucket. A backup only ever puts, gets, lists
and deletes objects of a megabyte or less, which is the simplest request each
provider has; the signing is a few hundred lines on crates the app already
had.

**Every copy is whole, and copies share what did not change.** A destination
holds a repository: every file cut into sealed chunks named by a keyed hash,
and one sealed manifest per copy, named by the moment it was made
(`snapshots/2026-11-14T030512Z.snapshot`). Restoring a copy needs nothing from
any other, but two copies store each unchanged chunk once -- so keeping a week
of daily backups of a 24 GB mail vault costs about 24 GB plus a week of
changes, and a night's backup sends what changed that day. The database is
copied page for page while the app keeps writing and cut every 64 KiB, so a
day of mail moves a few hundred of them, not the file.

**It opens with the vault's password**, because it is sealed under keys
derived from the vault's own. There is no second secret to keep. The vault's
header -- the salt and the data key wrapped under the password -- is kept
beside the chunks in the clear, as `vault.json` is beside a vault: worthless
without the password, and only the latest is kept, so a password changed since
opens every copy and the old one opens none. Credentials inside the vault
travel sealed as they are stored; the password and the keychain's copy of the
key are never copied at all.

A computer keeps each object of a backup at its own path in a folder; an Android
phone, which can make no folders in one it was handed, keeps one flat file for
each. Either reads and restores the other's, and neither writes into it: choose
another folder.

**What is in a copy:** the database, attachments, mail's packs, recordings
not yet written up, and -- unless you uncheck it -- this
computer's settings folder: paired devices, the server's certificate and key,
the MCP token. **What is not:** downloaded models (downloaded again), the mail
search index (rebuilt), and the pointer to the last vault opened.

A backup that fails once -- a laptop on a train, a disk not plugged in --
says nothing and tries again in half an hour. One that has been failing for
longer than its own schedule says so in a notification, once. A disk that is
not plugged in is never mistaken for a new, empty destination: once a folder
has held backups, finding nothing there is a failure, not a fresh start.

**The copies kept** are the last so many. Once any of them was made with
**Back up now**, the newest of each of the last seven days stays too, so
pressing it a few times never leaves only today's. Settings says how far back
they reach. A chunk the destination lists shorter than its sealed length is
sent again, and an Android folder whose list has not loaded is a failure
rather than an empty folder.

**One writer to a place.** The destination's marker names the copy of the
vault that writes there: an id for the installation and one kept in the
vault's folder that no backup holds, so a second computer and a restored
vault are both somebody else. A run that finds another stops with **Another
computer is backing up to this place**, and **Take over these backups**
(`jatayu backups run --take-over`) names this one. A server's own runs name
nobody. A header there that this copy did not write is kept beside it, as
`vault-header.json.<vault id>`, before ours takes its place.

**A folder apart.** A folder destination may not be inside the Files folder,
the vault or the settings folder, or hold one of them. It is refused when
saved and again when a run starts, and the walk of the Files folder passes
over any directory holding `jatayu-backup.json`.

**On a server** the administrator says where everybody's copies go, on the
Server page or with `jatayu admin backup set --to …` (`show` reads it back).
A place inside the server's own folder is refused. A bucket's access key is
kept in the system vault and used by the server alone.

```sh
jatayu backups status                         # where, how often, how it went
jatayu backups run                            # now, to the destination Settings chose
jatayu backups run --to s3://bucket/jatayu     # or somewhere else, once
jatayu backups list                           # the copies kept
jatayu backups verify --read                  # every piece there, and the newest read back
jatayu restore gs://bucket/jatayu ~/restored --config
```

**Restoring is in the app**, on the two days it is needed. A new computer or
phone offers it before there is a vault (**I already use Jatayu → In a
backup**), and Settings → Backup → Copies offers it on one that has a vault.
Both are the one screen, `onboarding/Restore.svelte`: where the backups are,
which copy, the password or the recovery code, and the wait. A restored vault
always goes in a folder of its own, beside the data folder, and opens only once
it is whole. The vault that was open is not touched, and
Settings and the lock screen offer it again, with any other vault left behind.
The restore goes on if the window locks, and what came back is opened only by
somebody looking at the screen. The Files folder's
files go to the usual folder, to the open vault's own when the copy is an older
one of that same vault, or to a new folder when it is of a different vault: never to a
path read out of the copy, and never over a file that is there. This
computer's settings are not brought back: phones are connected again. See
`docs/plans/restore-in-app.md`.

**One file costs one file.** A file in the Files folder or an attachment that
cannot be written -- a name this computer cannot hold, a piece of it missing
or damaged -- is left out and named, and the restore goes on; on Windows and
macOS a name that would land on another is given a number, and the catalogue
follows it. A full disk, a destination that stops answering, the database and
the header still stop the restore. After files were left out, no backup is
made until the person has seen which and pressed **Carry on backing up**:
later copies would not hold them, and the older ones that do are let go in
time. A copy made by a newer Jatayu stops the restore and says to update,
rather than giving way to an older copy.

**What was waiting does not go by itself.** At the first unlock of a restored
vault, mail that was waiting to be sent is a draft again, and said to be once,
and deletions that were waiting are dropped; flag changes still reach the
server.

`jatayu restore` does the same from a terminal, for a server or a script. It
needs no vault -- it is for the day there is none -- and lays the
copy down as a vault folder,
into a folder that must be empty. `--snapshot` picks an older copy; `--config`
puts this computer's settings back, never over a file already there. A vault
on Postgres is not backed up from here: its database is the host's to back up.
On a server, `jatayu admin restore-server` brings back everyone at once,
invited people who had already set up included, and lists what the
destination holds that it did not restore. Where the database in use already
holds somebody's tables, it stops before writing anything unless told to
`--replace-database` (after keeping a dump of it) or `--keep-database`.
See `docs/plans/backup.md` for the format.

## Storage backends

Storage sits behind one trait, [`JournalStore`], so alternatives can be tried
without touching the app.

| Backend | Good for | Trade |
|---|---|---|
| `sqlite` | the default; one person, one machine, works offline | the vault is on that machine |
| `postgres` | your own server or a [Supabase](https://supabase.com) project | needs a network; whoever runs the server can see the vault's shape |

There is a third way for two computers to share a vault, and it is not a
backend: one of them holds it and serves it to the other. See
[One vault, many windows](#one-vault-many-windows). The two answer different
questions — a Postgres vault is *storage two machines reach*, and a served
vault is *one machine's storage, reached remotely* — and they compose: a
server can sit on either backend.

Both are the *same backend*. `jatayu-store-sql` holds the schema, every
query, every cascade and the whole clear/sealed split; the two crates beside
it are drivers of a hundred lines each. That is not tidiness for its own
sake — it is what makes the Postgres vault trustworthy, because it runs the
same code the SQLite tests are about rather than a reimplementation of it.
The shared conformance suite runs against both.

Where the two genuinely differ is written down in one file,
`jatayu-store-sql/src/dialect.rs`: placeholders (`?1` versus `$1`), how to
spell an unlimited `OFFSET`, the greater-of-two function, the column type
names, and where the schema version is kept. Everything else that *could*
have differed was written out of the queries instead — `INSERT OR IGNORE`
became `ON CONFLICT … DO NOTHING`, `WHERE visible = 1` became `WHERE
visible`, and `ORDER BY at_us ASC` grew an explicit `NULLS FIRST`, because
the two databases have opposite defaults for where NULLs sort and a
tracker reading landing at the wrong end of a day is a wrong answer that
looks right.

### A vault on a server

Sealing happens before anything reaches the wire, so a hosted vault is not a
hole in the encryption: Supabase holds ciphertext and the clear index columns
described above, and never a key. Your password does not leave your computer
and there is nothing for the server to be trusted with except availability.
The honest cost is the one the table in [What is *not* encrypted](#what-is-not-encrypted)
spells out — whoever runs the database can see the vault's *shape*, in
exactly the way whoever holds a SQLite file can.

Two things worth knowing before pointing it at Supabase. Use the **session**
connection string (port 5432), not the transaction pooler (6543): the driver
prepares its statements and a transaction-mode pooler cannot carry them, and
it says so at connect time rather than failing later mid-save. And the tables
go in their own `jatayu` schema rather than in `public`, so a project can
hold a vault and an application, or two vaults, without collision.

The connection URL has a password in it, so it is **sealed under the vault
key** rather than written into the plaintext header beside the salt. Setting
`JATAYU_DATABASE_URL` overrides what is stored, for a deployment that would
rather keep the credential in whatever it already uses for secrets.

```sh
jatayu --vault ~/hosted init --backend postgres \
  --set url=postgresql://user:password@host:5432/database \
  --set schema=jatayu

jatayu --vault ~/hosted backend                           # what it is set to
jatayu --vault ~/hosted backend --set url=postgresql://…  # a rotated password
```

`backend` never prints a secret back, and a change takes effect the next time
the vault is opened rather than swapping the connection under a live store.

It is also the one command that deliberately does *not* open the vault's
storage, which is what makes it usable at all: a vault pointing at a database
that has moved cannot be opened, and that is exactly the vault whose
connection URL needs changing. It reads and rewrites the header with the
vault password and touches nothing else. The desktop app has no equivalent
yet — a vault it cannot open is one it can only report on — so this is the
tool for that job.

### Optional domains

The task domain is a *second* trait, `TaskStore`, reached through
`JournalStore::tasks()`, which returns `None` by default. Folding a kanban
board into the journal trait would oblige a read-only import source, or a
store built for one app, to grow a todo implementation it has no opinion
about. Both shipped backends implement it; the accessor stays optional so the
next one need not, and the interface reads `capabilities.tasks` and hides the
app rather than failing at click time.

Subscribed calendars are a *third*, `CalendarStore`, on exactly those terms.
Note how little is in it: the calendar app draws time blocks, which have
lived in the task domain since the todo app shipped, so this trait owns only
the part that was genuinely new — the feeds you subscribed to and the events
read out of them. Events are written one way only, `replace_events`, which
swaps a calendar's entire set at once. That makes a refresh atomic and total,
which is what makes it safe to run in the background without asking, and it
means nothing a sync does can touch a record you made.

The library is a *fourth*, `LibraryStore`, and it is the one that stands
alone: nothing in it reads a task or an event, so it is offered on any
backend that carries it. What it does add is two cascades that must be
honoured — deleting a shelf takes its items, deleting an item takes its log —
and one that deliberately is not: a cover is a shared, content-addressed
blob, so it is reclaimed by the ordinary garbage collector on its grace
period rather than deleted by whoever happened to drop the last reference.
All three rules are in the shared conformance suite, so a backend inherits
them rather than reimplementing them.

### Not losing things

The parts of the design that exist only to keep data:

* **The header is written twice.** `vault.json` holds the wrapped data key,
  which exists nowhere else — lose it and every entry is ciphertext under a
  key nobody can derive. It is written fsync-then-rename-then-fsync-the-
  directory, and the previous one is kept as `vault.json.bak`. A vault whose
  live header is missing, or is not JSON, opens from the spare and repairs
  itself. A header that is JSON is never written over: one of a newer format,
  or one saying its key is derived in a way this build does not know, is
  refused as made by a newer Jatayu, and one that is merely the wrong shape is
  refused with a sentence that says so. A password slot of a kind this build
  does not know is kept and passed over.

* **`synchronous = FULL`.** The usual WAL pairing is `NORMAL`, under which a
  power cut can roll back every transaction since the last checkpoint. That
  is a fine trade for a cache and a poor one for a journal, and it costs
  nothing when writes come from a 700ms autosave timer rather than a loop.

* **The window waits for the save.** Closing used to fire the autosave and
  let the window go; the flush is an async round trip and lost that race
  essentially every time, taking up to 700ms of typing with it. The shell now
  cancels its own close, asks the interface to finish writing, and closes when
  it reports back — or after three seconds regardless, because an app that
  will not quit is its own bug.

* **A failed save is retried, and then says so out loud.** The dirty set is
  put back on failure and the delay widens to 30s, so a full disk or a busy
  database does not silently discard what was typed while an error banner was
  on screen. Once the backoff has topped out — the retries have been failing
  for over a minute — it is no longer a hiccup, and the notification service
  takes it to the operating system so it reaches an author who has walked
  away from the window. A save that lands afterwards says that too: being
  told your writing is not on disk and never told that it is leaves you
  checking.

* **GC will not collect anything young.** See the note under the CLI above.

* **A vault of another format or schema is refused.** A build opens only the
  vault format and database schema it was made for, rather than writing into a shape it does not
  understand. The schema version stands for the shape of the sealed records
  too: a new field, enum variant or editor node raises it, with an empty step
  when no table changes, because an older build saving a record would drop what
  it does not know. `crates/jatayu-core/schema/shapes.json` holds each version
  to a shape. A handle without the vault's write lock never steps the schema,
  since whoever holds the lock may be the older build: it is told to close that
  one first.

* **One record that cannot be read does not close the vault.** Unlocking, the
  search index, the lists on screen and an export leave out a row that does not
  open or decode, log its table and id, and carry on; an export names what it
  left out. Everything that deletes, rebuilds or writes from a list reads
  strictly and stops, since a row it did not see looks like one that is not
  there (`jatayu_core::store::bad_rows`). `jatayu check` names every such row
  in every table.

* **One writer at a time.** Opening a vault takes an exclusive OS lock on the
  directory (`vault.lock`). Whoever has it may write; anyone else — a second
  copy of the app, or `jatayu` on the command line — gets the vault
  **read-only** rather than being turned away, so listing, searching, `check`
  and `backup` all still work and only the writes are refused. The lock is
  the kernel's, held on an open file handle, so a crash releases it; a
  leftover lock file is never an obstacle. On the desktop a second launch
  starts no second copy: the running one raises its main window, or the app the
  launch asked for (see [Each app as an application of its
  own](#each-app-as-an-application-of-its-own)).

* **Saves check what they are replacing.** Every entry save carries the
  `updatedAt` it loaded, and the store writes only if that is still what is
  there. A vault in a synced folder written on another machine, or an editor
  left open across a change, no longer silently overwrites: the save is
  refused, the text stays on screen, and the editor offers *keep mine* or
  *discard mine*.

**Every backend must pass the same conformance suite**
(`jatayu_core::store::conformance`), so backends do not write their own CRUD
tests — they inherit ~15 shared behaviours covering round-tripping, filtering,
pagination, blob dedup, range reads, cascade deletes, GC and Unicode. That is
what makes "swap the backend" a real claim rather than an aspiration. A
backend that answers `tasks()` inherits a further ~15 covering the task
domain: the tree, the cascades, the date windows, and the rule that deleting
a task takes the time booked against it too. A backend that does not is told
it is being skipped, because a silently skipped suite is worse than none.

The same suite is what checks the two SQL dialects against each other. SQLite
runs it on every `cargo test`; Postgres runs it too, against a real server:

```sh
make test-postgres      # starts a throwaway Postgres in Docker and removes it
```

or point it at a server you already have:

```sh
JATAYU_TEST_DATABASE_URL=postgresql://user:password@host:5432/scratch \
  cargo test -p jatayu-store-postgres
```

Without that variable the Postgres tests say why they did nothing and pass —
a silently skipped suite being worse than none applies here too. CI sets it
against a service container, so a query that works on SQLite and not on
Postgres fails the build rather than waiting to be found by whoever hosts
their vault. **The named database is emptied**: each test drops and recreates
its own schema.

## Building

### Prerequisites

- Rust 1.96+ (2024 edition); `rust-toolchain.toml` pins 1.99, which rustup installs for you
- Node 24 (see `ui/.nvmrc`)

### Run it

```sh
make setup    # WebKitGTK headers on Linux, CMake on macOS, npm packages (the Tauri CLI is one of them)
make run      # the desktop app, with hot reload
```

On macOS, Xcode (or at least its command line tools) has to be installed and
ready first: `sudo xcodebuild -license accept && sudo xcodebuild
-runFirstLaunch` once after installing or updating it. `make setup` checks,
and installs CMake with Homebrew for llama.cpp, which runs on the GPU through
Metal there.

`make` on its own lists every target. It is a thin wrapper and not a build
system of its own: `make run` is `./scripts/dev.sh`, `make test` is
`./scripts/test.sh`. Use the scripts directly if you prefer them.

On Linux and Windows the app builds llama.cpp with Vulkan, so a Sorting,
speech or voice model can run on a graphics card. Its build downloads the
Vulkan headers and the shader compiler it uses, pinned by SHA-256, so nothing
has to be installed for it. The app opens the card's driver library when it
first needs it and starts just the same where there is none.

### Build it

```sh
make build    # the app for this machine, optimised, to run in place
make dist     # the installers, built the way a release builds them
```

`make build` is the day-to-day one. It builds under the `release` profile,
which is tuned for build time rather than the last few percent of speed, and
packs no installers; `make desktop-entry` (below) points the desktop at what
it builds. `make dist` is what `.github/workflows/release.yml` runs: the
`dist` profile, which has the same settings and a directory of its own, and
every installer the platform makes.

On Windows, set what the workflow's "Build against the static C runtime" step
sets before either: sherpa-onnx's library is built against that runtime, and
the link fails (LNK2038) if the rest is not.

To check a downloaded release: `sha256sum -c SHA256SUMS.txt --ignore-missing`
confirms the bytes match the list published beside them, and
`gh attestation verify <file> --repo <owner>/<repo>` (the repository the
release page belongs to) confirms GitHub's
signed record that this repository's release workflow built that exact file.
The second is the one that means something if the release page itself were
tampered with, since the checksum list sits next to the installers.

### Test it

```sh
make test                          # whole workspace
make test ARGS="-p jatayu-core"    # one crate
make lint                          # fmt, clippy, and the interface typecheck
make fix                           # apply what `make lint` can fix on its own
```

`make fix` runs the same tools in write mode -- reformat, then apply the
suggestions each linter marks as safe to make unattended. What survives a
`fix` is the list that needs a person: clippy will not, for instance, narrow
a `&Vec<String>` parameter to `&[String]` on its own, because that changes a
signature its callers depend on.

`scripts/test.sh` runs the suite inside a systemd scope with a hard memory
ceiling and swap disabled, so a runaway allocation is killed by the cgroup in
seconds rather than dragging the machine into swap thrash. It is not
ceremony — it is how a real infinite-loop-with-allocation bug in a parser was
caught. Use it.

### Work on the interface without Rust

```sh
make ui
```

The interface detects the absence of a Tauri host and falls back to a complete
in-memory backend with sample content. Lock screen, journals, editor, search
and media all work in a plain browser. The demo password is `jatayu`.

## The CLI

`jatayu` drives the same core, which makes it useful for scripted capture
and for verifying the stack where a GUI cannot be built.

```sh
cargo run -p jatayu-cli -- init --name "My Journal"
echo "It rained all afternoon." | jatayu new --journal Daily --tag weather
jatayu list
jatayu search rain
jatayu export ~/journal.zip         # Markdown, iCalendar and CSV; no Jatayu format
jatayu import ~/journal.zip         # and back again, after saying what it found
jatayu backup ~/vault-copy          # the vault itself, still sealed
jatayu backups run                  # a backup to where Settings → Backup says
jatayu restore s3://bucket/jatayu ~/restored      # and back from one
jatayu backend                      # what the storage backend is set to
jatayu check                        # look for storage-level damage
jatayu serve --pair                 # serve this vault to other machines
jatayu serve --web                  # and to a browser on your tailnet
```

`--help` on any subcommand. Password comes from a prompt, or `JATAYU_PASSWORD`
for scripts.

`backup` and `export` are different things and you probably want both.
`export` writes files any program can open, which is what you want in ten
years when this app is gone — and what you want today if you would rather
keep your notes in a text editor. `backup` copies the vault as it is —
sealed, with its attachments, its header and the credentials an export
deliberately drops — so it opens with the same password and needs no restore
step; that is what you want at 2am when the disk has gone bad. See [leaving
with your writing](#leaving-with-your-writing). `check` exits non-zero on
damage, so it fits in a cron line.

While the app has a vault open, the CLI opens it read-only: `list`, `show`,
`search`, `export`, `check` and `backup` work, and anything that writes says
which process is holding it. Close the app, or point `--vault` somewhere else.

`gc` deletes attachments no entry references, but only ones written over a
day ago. What something in Recently deleted points at counts as referenced,
so putting it back finds its pictures. An attachment is unreferenced from the moment it is stored until
the entry embedding it is saved, so a young orphan may simply be an image
pasted into a draft in another window. `--include-recent` drops the grace
period if you know there is no such draft.

## Keyboard

Press `?` for the list, in whatever app you are in. It draws only what
applies there — the calendar's letters are not offered in the library, and an
app the open vault's backend cannot carry is not listed at all. A button's
tooltip and a menu's row show the key of what they do.

The shape is Superhuman's, because it is the one that scales past a dozen: a
modifier combination for the handful of things every desktop application has,
and a two-key **sequence** for going somewhere. `G` then `J` reads as *go to
journal*, there are as many of those as you like, and none of them collides
with what the platform or the webview has already taken.

| | |
|---|---|
| `G` then `O` / `J` / `N` / `T` / `C` / `L` / `M` / `F` / `B` / `H` / `E` / `P` / `Q` / `A` | home, journal, notes, tasks, calendar, library, mail, feed, money, screen time, files, health, practice, assistant |
| `G` then `V` | [Activity](#activity) |
| `Ctrl/Cmd 1`–`9` | the first nine apps, in the order of the bar |
| `Ctrl/Cmd [` and `]` | back and forward through the apps you were in |
| `Ctrl/Cmd J` | cycle through the apps |
| `C`, `Ctrl/Cmd N` | start the next thing — an entry, a note, the task capture line, an hour set aside, the "add to shelf" field, a goal, a chat |
| `/`, `Ctrl/Cmd F` | the bar at the top: search this app |
| `Ctrl/Cmd K` | the bar at the top, for commands — everything, by name |
| `A`, `Ctrl/Cmd .` | the assistant's rail — or, in the Assistant app, its message box |
| `Z`, `Ctrl/Cmd Z` | undo what was just done, while its Undo is on screen |
| `Esc` | one step back; in the message box, stop a turn that is running |
| `?`, `Ctrl/Cmd /` | this list |
| `Ctrl/Cmd \` | show or hide the open app's sidebar |
| `Ctrl/Cmd ,` | settings |
| `Ctrl/Cmd L` | lock this screen |
| `Ctrl/Cmd Shift L`, `Ctrl/Cmd Shift D` | open Sessions; done with this step |
| `Ctrl/Cmd S` | flush pending edits (it autosaves anyway) |
| `Ctrl/Cmd Enter` | send, save or add what is being written |

A browser keeps `Ctrl/Cmd 1`–`9` and the brackets for itself, so over web
access neither is offered.

Bare letters belong to whatever is on screen, and **the same letter means the
same kind of thing in every app that has it**. It did not always: `X` hid
finished work in one app and checked a row in the next, and Notes and Files
had no letters at all. The meanings are a table in
`docs/plans/consistency.md`:

- **In a list**: `J`/`K` or the arrows for the row below and above, `Enter` or
  `O` to open it, `Esc` to go back, `E` when you are done with it, `S` to star,
  pin or favourite it, `H` for later, `#` or `Delete` to delete it, `B` for the
  other layout.
- **In anything with dates**: `←`/`→` earlier and later, `T` for today.

`E` archives a conversation, completes a task, marks a story read and moves an
item along its shelf. `H` snoozes a conversation, puts a task off to another
day and puts a story or an item in Up Next. In Notes and the journal, where
the open page is already open, `Enter` puts the caret in it and `Esc` takes it
out again, which is what makes the letters work on the way through.

What is left is each app's own. Calendar: `D`, `W`, `M` for the three views
and `Ctrl/Cmd Shift B` for its list of tasks to schedule. Tasks: `F` for finished work.
Money: `X` to select, `L` to categorise, `R` to ask the banks. Mail: `X` to
select, `U`/`I` to mark unread or read, `!` for priority, `L` to label, `V` to
move, `Y` to summarise, `P` to listen, `R`/`W`/`F` to reply, reply all or
forward, `1`, `2`, `3` to take a suggested reply, `Tab`/`Shift Tab` to change
category, and `G` then `I`/`S`/`D`/`U` for Inbox, Starred, Drafts and Sent —
`W` rather than `A` for reply all, because `A` already opens the assistant,
and `G` `U` rather than `G` `T` for Sent, because `G` `T` is already Tasks. In
the Feed: `V` for the original in the browser, `U`/`I` to mark unread or read,
`M` to mark everything in view read (with an undo), `L` to put it in the
library, `Y` to summarise, `P` to listen and `R` to refresh — `M` rather than
`Shift A`, because a printable key's Shift is not part of its chord and `A`
already opens the assistant.

A key that does what a button does **presses the button**. A bar says what it
has for as long as it is drawn (`ui/src/lib/ui/offers.ts`), so `#` in Files asks
nothing and offers Undo, `#` in the calendar asks first, and on somebody else's
calendar it does nothing, each without the table knowing why.

**A letter is a letter while you are typing in a field.** Only the chords
with a modifier in them fire from inside an input, which is why they exist.

Every one of these is a row in `ui/src/lib/shell/shortcuts.svelte.ts` and nowhere
else — the table is what the help sheet reads, so a shortcut that is not in
it does not exist and one that is cannot be undocumented. The text editor's own
keys are the exception: it answers them itself, and `ui/src/lib/editor/editor-keys.ts`
lists them for the sheet. The mechanics live next door in `keys.ts`, which has
no stores in it and is tested on its own; `scripts/shortcuts.test.mjs` fails on
two rows for one key in one app.

## Buttons, dialogs and tooltips

One of each, in every app: `Sheet` for a dialog, `IconButton` for a button that
is only an icon, `Tooltips` for every tooltip in the window. The browser's own
tooltip never appears. It came late, could not be read on a dark theme and had
no room for a key; the one host takes an element's `title` or its name while the
pointer is on it, adds the key from the table, and says nothing at all when the
words are already on the button. A phone has none, so nothing is said only in a
tooltip.

What each looks like, what it says and which icon means what are in
`docs/plans/consistency.md`, and `scripts/consistency.test.mjs` fails on a
screen that draws its own.

A page says once what goes in its bar, and a desktop's bar over the list and a
phone's top bar are both drawn from that, so the same buttons are in the same
order on both. The app bar down the left always shows Settings and Lock: in a
window too short for every app the app buttons give up their padding first, and
below that they scroll.

## The bar at the top

One field, in the same place in every app, for finding something and for doing
something. It replaced a search field per app — in the sidebar in Mail and
Notes, in the header in Tasks and the Library, over the list in the journal,
none at all in the calendar — and a command palette that opened in a dialog
over everything.

It has two modes, and the difference is whether what you type is a search:

- **Search** — a click, `/` or `Ctrl/Cmd F`. What you type *is* the open
  app's search: the list narrows as you type, exactly as the old fields did,
  and each app keeps its own, so switching apps puts back what was there. A
  short list underneath offers the commands whose names match and a way to
  keep the text as a task or ask the assistant about it with what is on
  screen; choosing one puts the app's search back the way it was, because what
  you typed turned out not to be a search. `Esc` closes the list, again clears
  the search, again leaves the bar.
- **Commands** — `Ctrl/Cmd K`, the system-wide key, or the tray. The text is
  the bar's own and filters nothing; everything that applies is listed, and
  searching the app is one row among the rest. The calendar and Home,
  which have nothing to search, only have this mode.

Everything in the list is the same rows the keyboard dispatches and the tray
offers — because there is one table, in `ui/src/lib/shell/shortcuts.svelte.ts`, and
an action reaches every surface by existing rather than by being declared
three times. Each app's search is one entry in `ui/src/lib/apps.ts`, next to
what it tells the assistant is on screen; an app with nothing to search says
so there rather than by leaving it out.

That was not true before. The keyboard had a table, the tray had its own, and
the context menus had a third; the third one to learn about a new action was
always the one nobody remembered.

Matching is three coarse tiers rather than an edit distance — a prefix of the
label, then a word inside it, then a keyword or the group — because a scored
distance puts surprising things first and somebody typing two letters has an
obvious right answer in mind. Keywords are how the things people call by
another word are found at all: *lock* by "sign out", *board* by "kanban".

**When nothing matches it offers to keep what was typed**: as a task, as a
reading, on a shelf, or as a search. That is the half this is really for. Most
of what somebody reaches for a command bar to do is put a thing somewhere
before they forget it, and "no results" is a dead end where "add as a task" is the answer.

The grammars are the apps' own, not a third one written for this. So

```
Book the flights #travel !high ~1h30 @fri     a task, parsed as the Tasks app parses it
ibuprofen 400mg                                a reading, as the journal's strip reads it
mood 7/10                                      and it will make the tracker if it is new
```

all do here exactly what they do where they came from. Reimplementing either
grammar in the bar would be a third place for them to disagree, which is
the same argument that put every action in one table.

### From anywhere on the desktop

`Ctrl Shift Space` raises the window with the bar in command mode,
whatever you are looking at. Both modifiers, because the unshifted version is an
input-method switcher on most desktops and claiming it would break typing in
another language — a worse outcome than having no hotkey.

A desktop refusing the key is an **ordinary answer rather than an error**:
Wayland has no protocol for an application to claim a global key without the
compositor's portal, and not every compositor implements one. There Settings
draws no switch for the key: it says the desktop does not let apps take one and
gives the command to put in a system shortcut of your own. Nothing about the
bar depends on it. The desktop keeps such a key, so a different one is chosen in
its settings; on GNOME, which may have no page to show it on, it is chosen in Settings
here and confirmed in GNOME's dialog.

**A shortcut is chosen by pressing it.** In Settings → Keyboard & voice, click
the shortcut and press the new one; Esc cancels, and **Type it** is there for a
key that cannot be pressed. While it listens, Jatayu's own shortcuts do nothing
but be recorded. This works for all four keys on Windows, macOS, X11 and GNOME;
on another Wayland desktop they are changed in the desktop's own settings. On a
Mac, Fn on its own can be recorded for the two talking keys. A key the desktop
keeps for itself, such as one GNOME already uses, never reaches the window and
cannot be recorded.

The honest limit: it raises the *window*. A bar in a window of its own,
appearing over whatever is in front without taking focus from it, is the
better end state and is deliberately not this. A second webview shares no
memory with the first, so it would need its own connection to the vault, its
own copy of the action table and its own answer to what "the open shelf"
means. That is a feature, not a detail.

### The assistant's verbs, without the assistant

The tools the assistant can run are also runnable directly, with
no model in the loop — `jatayu do <tool>`, or `list_tools` and `run_tool`
over the command surface. A destructive one is refused unless the caller says,
in that call, that it means it: there is no undo in this application, so a
script that deletes a project has to be a script that asked to.

One rule is worth stating because it exists before the app that needs it. A
tool *domain* is classed ordinary or secret, and a secret one is absent from
what the assistant is offered — not present and refused, not present behind a
confirmation. Prompt injection already has a path in: a fetched page, an
imported calendar, an entry somebody else wrote. For a task list the worst
case is a wrongly-created task; for a stored password it is exfiltration, and
no amount of confirming makes that a risk worth carrying. Every domain today
is ordinary, and the match is exhaustive, so adding one without deciding will
not compile.

## Quick actions in the tray

The same verbs as `Ctrl/Cmd N`, from the menu bar (macOS), the notification
area (Windows) or the system tray (Linux), without going to the window first:

```
  New journal entry
  ─────────────────
  Add a task
  ─────────────────
  New event
  ☐ Track time
  ─────────────────
  Log a habit
  ─────────────────
  Add to Library
  ─────────────────
  New message
  ─────────────────
  New note
  ─────────────────
  Lock the vault everywhere
  ─────────────────
  Open Jatayu
  Quit Jatayu
```

"Add to Library" is the one this is really for: something was recommended to
you while you were doing something else, and it has to land somewhere before
you forget it. "Log a habit" is the same argument for a number — you
have just come back from a swim, and the hour has to be written down before
the rest of the evening happens.

Choosing one raises the window and leaves the cursor where the typing goes.
The list is what the open vault can actually do: a vault whose backend has no
task domain has no "add a task"; an unencrypted vault has nothing to lock,
so it has no "lock now"; and a locked vault offers the last two lines and
nothing else. Turn the icon off in Settings.

**The interface decides what is in the menu, the shell draws it.** An app
registers what it can offer *right now*, and that is the whole of adding an
action —

```ts
// ui/src/lib/todo/todo.svelte.ts
tray.register('todo', TRAY_ORDER.todo, () => {
  if (app.screen !== 'main' || !app.supportsTasks) return []
  return [{ id: 'todo:add', label: 'Add a task', run: () => ... }]
})
```

— with no Rust change, no new command and no new capability. The function is
re-run whenever anything it reads changes, which is what keeps the menu
honest: an action that has become impossible disappears or greys out rather
than failing when it is chosen. Handlers never leave the interface; what
crosses to Rust is labels and ids, and what comes back is the id that was
picked (`crates/jatayu-app/src/tray.rs`).

The last two entries are the shell's own, appended after whatever the
interface sent. A tray whose only route back to the application is a menu
built by a webview that might be wedged is a way to lose a running program --
and on Linux, where a click on the icon raises no event at all, that menu is
the only route there is.

On Linux the icon needs a StatusNotifier host -- GNOME wants the AppIndicator
extension -- or, on X11, an old-style XEmbed tray (i3bar, tint2), and the
`libayatana-appindicator3-1` package the `.deb` depends on. Where there is
neither (`tray::host`), Settings says so rather than leaving a switch
that appears to do nothing, and closing the window does not hide Jatayu there
unless an app is open in a window of its own, or there is work to stay for.

**Start at sign-in** is a switch in Settings → General, off by default. The
system's own list is the only record of it: an autostart entry, a launch agent
or a `Run` key (`jatayu_os::login`), starting the app with `--hidden`, so it
comes up in the tray with no window. If no tray icon has appeared after twenty
seconds, and no app's window is open, it shows the window minimised instead,
so it is never running out of reach. Windows of single apps that were open last time come back when the main
window is first brought up, not at sign-in.

## A number on the icon

Settings → Notifications → Devices puts a count on Jatayu's icon in the Dock
or taskbar. Choose what it adds up:

- **Tasks**: none, those due today or overdue (the number beside Today), or
  every open one (beside All tasks).
- **Unread mail**: unread messages in every account's inbox, leaving out
  snoozed threads, as the Inbox rows in Mail do.
- **Waiting in Assistant**: results and suggestions you haven't seen.

Everything chosen is added into one number, because an icon has room for
one. The setting is off by default and is remembered on this machine, like
the tray's switches. Nothing is shown while the vault is locked.

The shell does the counting, not the window
(`crates/jatayu-app/src/badge.rs`), so the number keeps up while the window
is hidden. It recounts when a task, a thread or a proposal changes, when the
vault locks or unlocks, and once a minute. The minute also catches midnight,
and mail a background sync wrote without announcing it.

Each platform shows it in its own way. **macOS** uses the Dock's own badge.
**Linux** sends the `com.canonical.Unity.LauncherEntry` signal, which Ubuntu's
dock, Dash to Dock, KDE Plasma and Plank show. It is addressed to both the
`.deb`'s desktop file and the one `make desktop-entry` installs. **Windows**
has no count for a desktop application, so the number is drawn into an
overlay on the taskbar button, from 1 to 9 and then "9+", like the app bar.

## Right-click

Every list carries a context menu, and they are all the same
menu: one panel in the window, opened by whichever row was clicked.

```
  entry      star · pin · which journal it is filed under · what it is for
  project    open · rename · colour · status · what it is for
  task       status · priority · deadline · project · a subtask
  block      track it now · repeat · what that hour was for
  event      set the same hour aside in your own record
  item       status · rating · favourite · what it is for — in the shelf's
             own words, so a restaurant offers "Been" where a book offers
             "Read"
  calendar   hide · refresh · colour · which area the feed serves
  reading    the entry it was recorded under · off the calendar
  chip       record it · clear the day · draw it on the calendar
  area       add a goal · rename · colour · archive · delete
```

"Goal or area" is one submenu everywhere it appears, built once in
`ui/src/lib/shell/menus.ts`: the areas, with their live goals nested under
each, and "No goal or area" always first. Two levels rather than one flat
list, because flattened, "Parent" and "Vera rides without stabilisers" read as
peers and they are not.

The empty part of a list has one too — new entry, new task, add a book, how
to group, which view, which sort. Arrow keys walk them, `→` opens a submenu,
`Escape` closes one level, `Enter` chooses, and the context-menu key opens
one on the focused row without a mouse. While a menu is open it holds the
keyboard, so the letter shortcuts underneath it stay put.

Text is the exception, deliberately: a field, a notes box and the editor keep
the webview's own menu, because that one carries paste, the spelling
suggestions and the input method, and none of those are ours to reimplement.

Two things are deliberately *not* offered. A journal is deleted from its
settings and a shelf item from its own menu with a confirmation, because
right-click-to-delete — which is what three of these rows used to do, with no
menu at all — is one slip away from a year of entries. And a reading is not
edited from the calendar: it is changed under the day it belongs to, beside
the tracker that gives it meaning, so the menu offers the way back there
instead.

## By touch

On a phone a finger does what a phone's own apps taught it to. Each of these is
another way to press a button or a menu's row that is there anyway, so nothing
has to be found to be used.

| A finger | Does |
|---|---|
| in from the left edge | goes back, the page following it; with nothing to go back from, brings the sidebar out |
| down from the top of a list | gets what is new |
| across a page with a ‹ and a › | the next or the one before: a day, a week, a month, a story, a conversation, a brief, a tab |
| across a row | what is done most with one: mail, tasks, notes, stories, files, doses, sessions, cards, transactions |
| down on a sheet, a picture, the player | puts it away |
| held on a task, a board's card, an event | picks it up: to another place, another column, another hour. Let go at once, it is the menu |
| held on an empty hour | makes an event there |
| on a row's handle | moves the row: Up Next, a session's steps, cards on Home, the bottom bar |
| two, on a picture, a PDF, the photos, the hours, the body | makes it larger or smaller |
| along a chart | reads each value |
| on the page's title, or the app you are in | goes to the top |

**One touch does one thing.** What is inside wins: a slider, a wide table, a strip
of tabs and a chart keep a sideways drag from the page, and the screen's edge keeps
it from all of them. A picture drawn larger is moved, and turns to the next only
from its edge.

A message laid out wider than the phone is drawn smaller to fit, as mail apps do,
with **Show at full size** beside it. It cannot be pinched: a message is in a frame
of its own that runs nothing and tells the page nothing, touches included.

In a phone's browser a pinch outside those still zooms the page, since some people
read that way. The phone app itself does not zoom. Which part draws which gesture,
and the rules for adding one: *What a finger does* in [`mobile.md`](mobile.md).

## Status

The scheduler is driven end to end by a scripted model on loopback — the base
URL is a setting so that a local model works, and a scripted one is a local
model that always says the same thing. What is *not* covered offline is
the same thing that is not covered for calendars: a real provider answering.
Point it at one to finish the job.

The Postgres backend is a *shared vault*, not a sync service: the write lock
still means one writer at a time, and two people typing into the same vault at
once will see the conflict dialog rather than a merge. It has been exercised
against Postgres 16 through the full conformance suite and end to end through
the CLI; it has not been run against a live Supabase project here, and the
Supabase-specific parts are the connection string and the pooler warning.

Calendar subscriptions are not exercised against a real server
here, for the obvious reason: the iCalendar reader, the recurrence expansion
and the storage are covered offline by fixtures, and what is left untested is
the HTTP request itself. Point it at a real Google or Outlook feed to finish
the job. The interface's own mock backend (`make ui`) ships two sample
calendars, one of them deliberately in a failed state, so both paths through
the "add a calendar" sheet can be seen without a server.

Mail is exercised end to end against throwaway Dovecot and Mailpit
containers (`make test-imap`, `make test-smtp`), and CalDAV against a
throwaway Radicale one (`make test-caldav`); an account's Google and
Microsoft Graph calendars have been tested only against in-process mocks of
their own JSON APIs, never a live service — the same gap calendar
subscriptions have. The speed budget was measured against a hundred
thousand synthetic messages in ignored benchmark tests, not a real mailbox
that size, and first sync "under ten seconds" has only been timed against
those same throwaway servers with a few thousand messages in them, not a
real provider over a real connection. A few smaller things are known and
left for later rather than hidden: a conversation's row in the list has nowhere
to draw an assistant/MCP mark, so that mark is on the open conversation and on a
draft under review only; re-categorising an already-stored message works
from its senders, labels and your own corrections rather than its original
headers, which are not kept once a message is stored; `search_mail`
collapses multiple hits in one thread down to the first, so it can hand
back fewer than the limit asked for; the contact book used for address
autocomplete has no cap; and the unread count is a cache recomputed on a
miss rather than an incremental counter, which costs a full recount the
first time it is asked for after a large sync.

Tracking charts as well as stores: Home offers a streak, a hit rate,
four months a square a day and a tracker plotted day by day, all off
`tracker_days` — one `GROUP BY` over a clear index that returns a year of any
tracker as 365 rows without decrypting anything.

The one thing the tracking side does not have is the inline `#swim 60min` in
the body of an entry. The popover and the plus chip are the paths that ship;
parsing it out of prose needs a suggestion plugin in the editor, which is a
dependency and a third-party notice, and the popover was always the primary
way in.

A routine's writes are audited rather than approved: there is no queue of
drafts and no leash on what a scheduled run may call, beyond the refusal to
delete. Both are deliberate for now and both are additive — a leash is a field
on the routine and a filter in one function, and a review state is a side
table like `purposes` — so the first person to want either can have it without
undoing any of this.

The phone apps, Android's and iOS's, keep a vault of their own or work as remote
clients of a computer that holds one: see [docs/mobile.md](mobile.md).

Not yet built: a map view, task recurrence, writing back to a
subscribed calendar (see above for why not), and importers for Day One's export format.

## The icon on Linux

If the window shows a generic icon instead of the application's, the app is
almost certainly running uninstalled -- straight out of `target/`, which is
what `make run` does.

On X11 a window carries its own icon and Tauri sets it from the bundled PNGs.
Wayland has no equivalent: the compositor is handed an *application id*, and
GNOME resolves that to an icon by finding the `.desktop` file that claims it.
A binary that was never installed has no `.desktop` file, so there is nothing
to resolve and the window falls back to the generic icon. Nothing the process
does at runtime can change that.

Installing the package fixes it:

    make dist
    sudo dpkg -i "target/dist/bundle/deb/Jatayu_1.0.0-alpha.1_amd64.deb"

To keep a locally built binary and still get the icon and the right name in
the dock and the overview:

    make desktop-entry      # writes ~/.local/share/applications/jatayu-app.desktop
    make undesktop-entry    # to undo it

The entry it writes points `Exec` at the binary in `target/`, so re-run it
after a `make clean`, and prefer the package for anything but development.

Either way you may need to log out and back in before GNOME Shell notices the
new entry.

## Licence

[MIT](../LICENSE). Do what you like with it; keep the copyright notice.

MIT rather than Apache-2.0 because it asks less of you: Apache additionally
requires that modified files be marked as changed and that a NOTICE file be
carried along, and it terminates on patent litigation. The one thing MIT does
not give you is Apache's express patent grant.

The bundled typefaces are third-party and keep their own licences, both the
SIL Open Font License 1.1: Inter (© The Inter Project Authors) and Source
Sans 3 (© Adobe). The interface icons follow the geometry conventions of
[Lucide](https://lucide.dev), which is ISC licensed. Full texts are in
[THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md).

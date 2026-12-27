# The same app on every device

December 2026. A review of every feature on every platform, holding the vault
and as a window onto another computer, found about two hundred gaps. Most had
a handful of shared causes. This is what was changed at each cause, what was
decided where there was a choice, and what is still missing and said so.

Eleven places to run: a computer with its own vault (Linux, Mac, Windows), the
same three as a window onto another computer, a phone with its own vault
(Android, iPhone), a phone paired with a computer (both), and a browser.

## The rule

**Never draw a control that can only fail.** A page asks one of four things,
each answered in one place, and never works it out from the platform:

| The question | Who answers |
|---|---|
| What can the device holding the vault do? | `app.can(…)`, from the host's `Capabilities`. Not said means no. |
| What may *this caller* change? | `app.mayChangeDestinations`, `app.mayAddPrograms`, from the service command `caller_may`, which asks the functions that enforce it |
| Where is the vault, and what is it called? | `app.vaultHere`, `app.vaultPlace`, `app.elsewhere`, from `ui/src/lib/shell/where.ts` |
| How does this device take and give files? | `ui/src/lib/files/handoff.ts` and the shell's `handoff.rs` |

## Shared causes, and the change at each

### 1. Files in and out of a phone
Holding the vault was read as being a desktop shell. `files.local` and
`files.canPickNatively` are now false on a phone, so every picker uses the
page's own chooser. Everything that writes a file out goes through one shell
module, `handoff.rs`: a save dialog on a computer; on a phone a private copy
in the app's cache and the system's share sheet (one new command in
`jatayu-phone`). The copies go when the sheet is done with them, and otherwise
ten minutes later, at start, on lock and when a connection ends. The cache
folder itself is now told to `jatayu-os` by the phone shell: it was worked out
from `HOME`, which means nothing on a phone. The editor gains an attach button. A window onto
another computer says, before opening a file elsewhere, that changes to the
copy are not saved back.

### 2. Links, printing, full screen
Links in messages and stories ask for a new window. The vendored `wry` now
answers that on iOS and Android as it does on a Mac, only for a real tap, and
hands it to `navigation::new_window`, which already decides what may open.
`mailto:` opens Jatayu's own composer. A stranger's `tel:` and `sms:` links stay
refused. One `printDocument()`: the system's print on computers and in
browsers, a PDF in the share sheet on phones, which can print it.

### 3. What a phone is told ahead of time
Every timed reminder is a `Notification` that carries its moment (`at`), built
by one function used both when the moment comes and by the list a phone
schedules ahead, which gains deadline nudges and medication doses. A phone and
its computer recognise the same reminder by its key and moment, so it shows
once. An iPhone tells the computer what it holds, and is not pushed it; an
Android phone sees every push before it is shown, so it schedules as well and
drops the second. It says what it has scheduled too, and the computer withdraws,
with a push that shows nothing, whatever has since been finished or moved; an
iPhone cannot be told, so there a reminder may still show at its old time. On a
phone's own vault "This computer" means the phone;
stored settings do not change. A dose held by a paired phone says "if you
haven't taken it yet", since it may have been logged elsewhere. Timed session
steps get an alarm.

### 4. A window onto another computer
The shell tells the page when its event stream opens, drops and comes back
(`jatayu://stream`: `up`, `down`, `missed`), and the page runs the catch-up a
browser already runs. The server numbers what it announces, so a window that
comes back to the number it left reads nothing again. A stream silent for 45
seconds by the wall clock (three keep-alives) counts as dropped, which also
catches a laptop or phone that slept.

### 5. "Always record" on one computer
A locked computer never starts by itself. When more than one computer could
record, a pure rule (`automatic_start_after`) says how long each holds back
from who is at it: one already on the call starts at once, and one untouched
for five minutes does not start by itself. A computer alone starts as it did.
The first to begin claims the recording inside the
service (`begin_recording { claim }`), and "Recording" is announced only
afterwards. Found on the way: an error sending audio could delete the whole
recording; only the person may discard now, and unsent audio keeps being
retried in the background.

### 6. What this caller may do
`caller_may` above. Where a caller may not change where data goes, the page
shows the saved value, read-only, with one sentence naming what would allow
it. A browser's boot now says what it can do. A browser can reset a forgotten
password with the recovery code (`POST /web/recover`, the same gate and
lockouts as `/v1/recover`), and every device is told. A sign-in on a personal
computer accepts an answer pasted by somebody signed in, as well as its own
loopback. On a household server, somebody with only a phone or a browser may
change where their data goes after typing their password again.

### 7. A phone with its own vault
A small pure-Rust voice detector (WebRTC's, already in our lock file) behind
the existing `Turns`, so voice mode and dictation work with the phone's
built-in speech or a cloud engine. Sign-ins use the in-app catcher. The phone
can be connected to a computer later: its own vault is set aside, which is one
flag read where the phone asks whether it holds a vault, and can be taken up
again. The background pass knows
about sends, backups, feeds, downloads and practice, and automatic downloads
wait for Wi-Fi unless told otherwise. Local models are refused where they
cannot run.

### 8. Computers
A clicked notification opens its subject on Linux and Windows; on a Mac it
brings Jatayu forward. "Start Jatayu when you sign in", off by default. Jatayu asks whether anything shows tray icons
before hiding there. On Wayland without the shortcuts portal the global keys
say they are unavailable and how to bind one. On Windows nothing watches the
microphone, so the two switches that need it are not drawn. Every sentence about what Jatayu can do on this
computer is built from the desk's own `abilities()`.

### 9. Android, touch and words
Android's own calendars. Values that only a mouse could read are read by
pressing. Undo, redo and table actions in the phone's toolbar. Help is written
to be true everywhere, and a test holds two of the rules. A folder backup made by
Android can be restored on a computer and the reverse; neither writes into a
folder the other made.

## Decided

| Question | Chosen | Instead of |
|---|---|---|
| Edits to a copy opened from another computer | Say they are not saved back | Watching the copy and uploading: conflicts, locks, half-written files |
| Voice detector on phones | WebRTC's small one, no download, measured against the computer's on recordings | Shipping sherpa-onnx (tens of MB, both stores' builds), or hiding voice |
| "This computer" on a server | As it was: phones are pushed when nobody is at a desk | Also always the phone: doubles every reminder for somebody at a paired desk |
| A dose logged on the computer while the phone is offline | It may still ring, worded "if you haven't taken it yet" | Silent pushes to an iPhone, which Apple delivers when it likes |
| Unsent recording | Kept in memory and retried up to 12 hours | A sealed spool on the client's disk |
| Side panel's Ask on a client | Say it works on the vault's computer | Forwarding a narrowed scope over two hops |
| Windows desk (apps, volume, lock) | Promise only what exists | Writing it with no PC to try it on |
| Notification clicks on a Mac | Left as they are, and said | A thread waiting for each notification (sixteen, then none), or `UNUserNotificationCenter` with no Mac to try it on: a mistake loses every notification |
| A microphone watcher on Windows | Not yet; its switches are not drawn | Shipping one nobody has heard on a real call: it can keep the wake word deaf |
| Backup folders made by the other system | Read only | Writing both layouts |
| Rereading after a reconnect | Only when the server's count moved on | Every time |
| Global keys without the portal | Say so | Editing GNOME's own settings |
| `mailto:` tapped in Jatayu | Jatayu's composer, else the system's | Always the system's |
| Household member with only a phone or browser adding an AI key | Allowed on a household server after the password is typed again, and their other devices are told | Refusing: anybody with the password can already sign in there as a computer, so the refusal kept nobody out. A personal server still refuses: there a computer's link is made at the computer |
| Help per platform | One text true everywhere, with a test | Blocks per platform |

## Not built, and said so

Recording a meeting on a phone; sharing into Jatayu from another app; mail
actions on phone notifications; Listen on the lock screen; episodes kept on a
paired phone; blocking computer apps; app limits on iPhone (Apple's
entitlement); Touch ID and Windows Hello; a separate parsing process on
Windows; reading controls by name on Mac and Windows; encrypted drafts on a
client; backing up a database server's vault; printing or exporting a mail
message, or saving all its attachments at once; meeting notes from an audio
file; a sleep timer kept by the phone for a reading (the page keeps it, and may
not run while the screen is locked).

## Older versions

Protocol 5 and schema 19 are not in a release yet, so nothing older can
connect and nothing here needs a fallback. One optional preference (`hour24`)
joins a sealed record; if 19 ships first, it needs a number of its own.

## Not tried

No Mac, Windows PC or real phone was used; CI compiles all of them. The
release build was used in an Android emulator with a vault of its own: links,
attaching and sharing files, a PDF, reminders and their withdrawal, full
screen, rotating and locking worked there. To try by hand before a release:

- Windows: a notification arrives, and clicking it opens its subject; start at
  sign-in, hidden in the notification area.
- Mac: start at sign-in; the Screen Recording button in Screen time; printing a
  visit brief.
- iPhone: a link in a message; Share on a file, a mail attachment and an
  export; a rest and a focus round ending while locked; voice with the phone's
  own vault, somewhere noisy; refusing the microphone.
- Android: the same, and its calendars; a reminder with the computer off, and
  that it shows once with the computer on.
- Two computers on one vault with "Always record": only the one in use records.

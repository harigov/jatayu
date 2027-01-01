# Seeing the screen and using the computer

"What do you think of this design?" "Scroll down." "Rename that layer to
Header." Two tools, offered beside the rest of the desk's
([desk.md](desk.md)) to the same turns: somebody at this computer, typing or
talking, never a routine, a background job, a chat or a phone.

| Tool | What it does |
| --- | --- |
| `look_at_screen` | A picture of the whole desktop, the application in front, and the names of its buttons and fields. `closer` is one part at full sharpness. |
| `use_computer` | Click, drag, scroll, type, press keys, or press a control by name; then a fresh picture. |

Going to a window, a chat or a field by name has its own tools and its own
leave, under the same two switches: [going-places.md](going-places.md).

`agentSettings.seeScreen` and `useComputer` switch them off (Settings →
Assistant). Both are off until somebody turns them on, as `desktop` is, and a
computer connected to a vault elsewhere has to allow it there too
(`docs/plans/desk.md`); then nothing is pictured or pressed until asked for.

## Where things are

- `jatayu-service/src/desk/screen.rs`: what passes between the tools and the
  shell. Places are fractions of the desktop, so neither side knows the
  other's pixels.
- `desk/screen_tools.rs`: the tools, what each conversation has seen and may
  do, and what asks first (`judge`).
- `src/sights.rs`: how a picture reaches the model. Chat Completions has no
  room for one in a tool's answer, so the answer has a marker and the picture
  goes in a user message after it as the request leaves (`llm::CacheMarks`).
  Only the last two are sent. Held in memory for 15 minutes, never saved.
- `jatayu-app/src/screen`: the eyes and the hand. `linux/` is the ScreenCast
  and RemoteDesktop portals, a PipeWire frame, and AT-SPI for names;
  `direct.rs` is `xcap` and `enigo` on macOS and Windows.

## What asks first

- Looking: never. But the screen is other people's writing, so the rest of the
  turn is held to the rules for one that has read mail.
- Scrolling, and keys that only move: never.
- Anything else: once for each application in each conversation, until ten
  minutes pass without using it.
- What sends, buys, deletes, agrees or runs something: every time. The model
  says so (`consequential`), and so do the words on the button, Enter outside
  a search field, and Delete.
- Passwords, codes and card numbers: never typed, in any language the browser's
  gate knows. A label that can't be read, Space outside a text field, Ctrl or
  Cmd with Backspace, a web address the person didn't give and typing after Tab
  ask too.

A yes cannot come from the assistant's own click: while it is moving the mouse
an "Allow" is refused (`screen::acting`).

The gate reads the model's own account of what it is clicking. It cannot check
that a place on a picture is the button it was said to be. The person watching,
and being able to stop it, is the rest of the protection.

## Stopping it

Moving the mouse or pressing a key stops it: before its next step, and within
half a second while it types. It is told from its own input by keeping still
for a moment and asking when the last input was. Talking over it and Stop do
the same. A click, a drag or a shortcut is always finished, so no button or
Ctrl is left down.

It also stops when another application comes to the front than the one it was
allowed in and looked at (`Within`), so that text meant for one is not typed
into another.

## The systems

| | Seeing | Using | Names of controls |
| --- | --- | --- | --- |
| Linux, Wayland | asks once, then remembered | asks once; "Allow Remote Interaction" has to be on | yes |
| macOS | Screen Recording permission, then a restart of the app | Accessibility permission | not yet |
| Windows | no question | no question; not in windows run as administrator | not yet |

On Linux a character with no key on the layout is dropped by the desktop, so a
run of text with one in it is pasted, as a dictation is.

## Trying it for real

`screen::linux::tests::a_real_desktop_is_seen_and_used` uses the real portals.
It is ignored, and does nothing unless `JATAYU_SCREEN_TEST` names a directory
for its pictures. Run it inside a `gnome-shell --headless` with its own bus,
home and PipeWire and a text editor in front, never on a desktop in use.

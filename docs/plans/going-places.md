# Going places: any window, pane or field, by name

> **Built, 1 January 2027.** Designed 31 December 2026 and changed 1 January. Three rounds of
> review of the design by Fable and Gemini Neon, and a fourth on reading about an application
> online. Where the reviewers and the owner differ is near the end, and what was built
> differently is under "As built". Where this and the code disagree, the code wins.

"Go to Slack." "Find Nick on Slack." "Switch to browser on Paseo." "Open GitHub PRs."
"Message box." "Back." Somebody talking to their computer moves the keyboard to where they
want it, in any application, and nothing else happens until they say what to do there.

## Decided by the owner

- It is part of using the computer, and general: no application is a special case in code.
- Only what a person sitting there could use. No application's own API, no MCP, no links
  that need an internal id.
- Windows, macOS, GNOME and KDE. Sway, Hyprland and niri later.
- The first time an application is used, Jatayu learns its keys and its layout and keeps
  them. What is written about it online is read first, rather than exploring each one.
- After it arrives it waits. "Dictate" types. "Send it" sends, and is its own yes.

## The idea

**There are three ways to get anywhere, and arriving is always checked.**

| Way | What it does | Covers |
|---|---|---|
| **Pick** | choose a name from a list of names | windows, browser tabs, a chat, a workspace, a file |
| **Land** | put the keyboard in a named part of the window | message box, search, sidebar, terminal, "the Subject field" |
| **Step** | go to the next or the previous one | tabs, chats, panes |

"Find Nick on Slack" picks the window, picks the chat, and lands in the field people write in.
"Back" goes to the last place that was arrived at. What parts a window has is learned with the
application, and is not a list in code.

**Pointing always works. A key is a quicker way that has to be earned.** Anything on the
screen can be clicked wherever the keyboard happens to be. A key means different things in
different places: in a terminal inside Paseo, the key that finds a workspace goes to the
shell. So the click comes first, and shows what ought to happen. A key is used only once it
has been seen to do the same, and only from where it is known to be safe.

Three pieces do it. None knows the name of any application.

| Piece | What it is | Where it lives |
|---|---|---|
| **The senses** | what is in front, where the keyboard is, what can be read | one file for each system |
| **The map** | for one application: how to pick, land and step there | data, learned, on this computer |
| **The guide** | check, take one step, check | shared code, beside the screen |

## The senses

Each question is answered in one place for everybody, and "can't tell" is an answer.

**What is in front, and what else is open?** The window system is asked, never the
application. Some of this is in `jatayu-focus` today, which on macOS needs leave to record the
screen before it can read a title. Every window has an identity, which is compared before each
key and each click. Today's check compares the application's name, and passes when neither
could be read (`Within::App` in `screen/mod.rs`), so it is mended first.

**Where is the keyboard?** In a field or not, in a secret one or not, and where its cursor is.
The system already knows, because it helps people type.

| | Windows | The field that has the keyboard |
|---|---|---|
| GNOME | Jatayu's Shell extension | the same extension: what the Shell tells input methods |
| Windows | the window manager | UI Automation |
| macOS | Accessibility | Accessibility |
| KDE | a KWin script, as `jatayu-focus` loads today | KWin says whether there is one, not where or whether it is secret |

A terminal inside an application passes for an ordinary field, and a password asked for in one
is not marked as secret. So being in a field is never, by itself, a reason to press or type
anything.

**What can be read?** The names assistive technology gives, and otherwise a small text reader
on this computer, which is new, reading only the part that changed.

## The map

```
Paseo, on this computer                                         learned 31 December
  pick  a workspace   click the magnifier, top left
                      → a list opens under "Search workspaces and actions…"
                      → click the row → its name is at the top of the window
                      or Ctrl+K                      proved
  land  message box   click "Message the agent…", under the conversation
                      or Ctrl+L                      from its own list, not proved yet
  step  workspace     Ctrl+Tab                       from its own list, not proved yet
```

A line holds **what to click**, **what is seen afterwards**, and, when there is one, **the
key**, **who said so** and **whether it is proved**.

It says what the application is like, never what was in it: no person, chat or file, and no
picture. Parts are kept by their words and by what they are next to, since a draft hides the
words in a message box, and never by pixels. It stays on the computer it describes, since keys
follow the keyboard, the version and what the person has changed. Deleting a map loses speed
and nothing else.

**Names** are the person's, and go with them in the vault. "Call this one browser" while a
workspace is open keeps the name at the top of the window under "browser". "GitHub PRs" can be
a page, which is opened as any page is. And an answer is a name too: the first "find Nick"
asks "Nick Alvarez?", and after a yes, Nick is Nick Alvarez. "No, the other Nick" changes it.
When a name finds nothing any more, it asks.

## The first time

The first time somebody asks to go somewhere in an application with no map:

1. **It asks once.** "I haven't used Slack before. Can I look it up, and look at its window?"
   Beside the button: its name goes to the web search, and what it sees of the window goes to
   the model. Yes is for this application, for going places, and lasts until it is taken back.
2. **It looks it up.** The link in the application's own Help menu when one is in view, and
   otherwise a search for its name, this system and "keyboard shortcuts". What is kept is what
   a key does, the key, and the site it was read on. A site that turns programs away is left
   alone, and nothing more is asked about it.
3. **It looks at the window, once.** A model says what the parts are and where the lists of
   names open. Pages rarely say where to click, and only the window shows what is there now.
4. **It does what was asked**, by clicking. What happened is the first line of the map. "Next
   workspace" has nothing to click, so there the keys are asked about first.
5. **It names the keys, and where it read them.** "slack.com says Ctrl+K finds a person or a
   channel, and Alt+Down goes to the next one. Shall I use those from now on?" One question,
   with every key in it. A key code knows can send, close, delete or run something is never
   offered, whether a page, a menu or the person named it.
6. **Each key is proved when it is next wanted.** What has to be seen is settled before it is
   pressed:
   - *A finder:* a field that was not there before has the keyboard, and the name picked from
     it is then the one at the top of the window.
   - *A part of the window:* the keyboard is where clicking that part puts it.
   - *The next one:* another name from the list is at the top, and the opposite key brings the
     first one back.

   Anything else, and the key is dropped and the click is used. A name at the top that only
   changes proves nothing: archiving a message does that too.

**Exploring is for when the pages give nothing.** Then, in the same visit, it looks for the
application's own list of keys, in a menu or under Help, by pointing and clicking. When there
is no list either, it goes on clicking. The person can also just say "in Slack it's Ctrl+J",
which is offered and proved like the others.

**A page is a claim, and so is a list read off the screen.** Either may be out of date, for
another version or another application of the same name, or changed by the person in their
settings. So code does not try to tell whose page it is: the person sees the site, and the
proof decides. A page's words are fenced, and only keys in that fixed form come out of it. A
wrong one can still be pressed once, which is what the question and the keys never offered
are for.

**Where a key may be pressed.** With the keyboard in no field, or still in the message box the
guide itself put it in, while that is empty and says so. Never in a terminal. From anywhere
else, and over a draft, it clicks. That covers the common round, from one agent to the next.

What was learned is in Activity. Each map can be read in plain words, and forgotten.

**Staying right.** Every use is checked, so a new version needs no special care. A key that
stops working is dropped the first time. A click that no longer finds its words fails, says
so, and asks to look at the window again, since something private may be in it by then. Text
read off a screen can be wrong, as Ctrl+O was once read as Ctrl+0, and this is what catches
it.

## The guide

```
same window, and may this be done from here?  →  one step  →  is what should be seen there?
        no: click instead, or stop                                no: say so, or ask
```

- **Nothing is typed unless a field is known to have the keyboard**, and it is the one the
  guide has just opened.
- **A row is clicked where its words were read.** Enter is never pressed, so nothing can be
  sent by mistake, and it does not matter which row is lit.
- **A row is clicked only when its words are exactly the name**: what was said, or what that
  name stands for. Anything else asks first, and the answer is kept. Two: number them and ask.
  None: say so, with the nearest. Lists mix places with actions, such as "Archive workspace",
  and this needs no list of dangerous words.
- **Arrived means the window says so:** the name at the top, or the title, is the one picked.
  If that can't be read, it says "I think this is Nick", and "dictate" and "send it" ask
  first.
- **Escape only closes what the guide opened.**
- **A secret field is never typed in**, as today. And no key counts as harmless because
  `use_computer` counts it so: in the trial, Ctrl+L went to a shell.
- It stops when the person touches the mouse or the keyboard, when another window comes
  forward, and when a step fails. It does not try the same step again.

The guide asks no model. A name it knows goes straight to it from the words that were heard.
When it can't get there it says so, and the assistant may go on with `use_computer`, under the
rules that has.

## What asks

- **Once for an application**, and once for its keys. Both are leave, so they are a press, as
  leave is today.
- **A place the person did not just say.** If it is not in their own words this turn, somebody
  else's words may have put it there.
- **A row that is not exactly the name**, once. This and the one above are only "which one?",
  so they are answered aloud, by name or by number.
- Nothing else. Going somewhere is not free of effects, though: opening a chat marks it read,
  as it does when the person opens it.

## Arriving

It says where it is in two or three words and waits. It keeps **where it arrived**: the
window, the name at the top, and the field's place. "Dictate" and "send it" work only while
those are still so and nobody has touched anything since. Otherwise it says what is in front
now instead. How to send in each application is not part of this, and has its own design.

## Rules this changes

Each is written down somewhere today, and is changed knowingly.

- **Leave to use an application lasts one conversation** (`screen_tools.rs`). For going places
  only, it lasts until taken back.
- **What was said aloud is never the yes** (`screen_tools.rs`). "Send it" is, by the owner's
  decision, for the text just dictated, in a place where arriving was confirmed.
- **Nothing learns outside `LEARNABLES`** (`AGENTS.md`). That is for prompts that learn a
  person's preferences from what they do. A map holds facts about an application, each checked
  by code. It keeps the same promises: told, readable, undone in one press.

## What others do

| | Taken | Left |
|---|---|---|
| [Talon](https://github.com/talonhub/community) | one vocabulary, and a mapping for each application | mappings written by hand, pressed without looking |
| [Windows Voice Access](https://support.microsoft.com/en-us/topic/voice-access-command-list-dac0f091-87ce-454d-8d57-bef38d3d8563), Dragon | number the matches and ask; "focus on" is not "click" | nothing for a chat or a pane by name |
| Screen readers | ask the system where the keyboard is, and doubt one answer | |
| [PowerToys Shortcut Guide](https://github.com/microsoft/PowerToys/tree/main/src/modules/ShortcutGuide) | keys as plain data for each application | shipped lists, which go stale |
| Agents that learn applications ([AppAgentX](https://arxiv.org/abs/2503.02268), [KnowAct](https://arxiv.org/abs/2607.12625)) | keep what was proved; check before and after; fall back to looking | pixels, and trust in old notes |

That research found that remembering an application saves many steps and adds little success.
So the map is for speed, and the checks are for being right.

## Left out

Gaze and head tracking. A special model for using computers. Shipped lists of keys, since
the maker's page is newer. Typing into the system's launcher to change window. Watching for the
blinking cursor. Keys for a website inside a browser, until something says reliably which site
it is; its tabs, and what can be clicked in it, work like anything else.

## In what order

1. The senses, and going to a window by name.
2. The guide with clicks only: pick, land, back, names, and the arrival check. Useful alone.
3. Looking an application up, the map, keys, and stepping, which has nothing to click.

Windows, macOS and GNOME go together. **KDE gets windows by name and clicking what can be
seen, and no typing**, until it can tell where the keyboard is and when the person touches
the mouse. Neither is there today (`screen/mod.rs`), and the others do not wait for it.

## Not known yet

- **How fast.** Only the trial's slow version was timed, at 2 to 8 seconds. The aim is under
  one second for a place it knows by a key.
- **Windows, macOS and KDE.** What the systems say was read in their documents and source.
  Nothing has been run there.
- **The first time, as a whole.** Its parts were done one at a time in Paseo, by a script told
  where to click, with no model choosing. The real Slack, and an application with no list of
  keys, have not been tried.
- **Looking up, by Jatayu itself.** The check below was done by another model with its own
  search. Three of the eleven applications had their keys only in their source code, which a
  plain search may miss, and two makers' help sites turned a program away.
- **Names cut short.** Where the top of a window shortens a name, or two people share one in
  full, arriving can't be read as certain, and it asks. How often is not known.

## What was tried

What the makers' pages say, for eleven applications (Paseo, Slack, Discord, Teams, Telegram,
Chrome, VS Code, GNOME Text Editor, Obsidian, Signal, Spotify):

| | Of 11 |
|---|---|
| a page or source by the maker | 11 |
| a key that finds something by name | 9; the other two give one for search |
| a key to the next and the previous one | 8 |
| a key to the message box or the editor | 4; not Slack's or Discord's |
| Linux named | 5, and GNOME's own editor, which has no other |

So the pages are good for picking, and the window is needed for landing. Paseo has no page of
shortcuts, and its source says what the trial found: Ctrl+K and Ctrl+L are off in a terminal.

On a hidden GNOME 50 desktop, with real Chrome, Text Editor and Paseo and throwaway scripts:

- The Shell knew in about 1 ms whether a field had the keyboard and where its cursor was:
  right in Chrome's page, address bar and password field, in Text Editor, in Paseo's message
  box and finder, and when there was none. Neither Chrome nor Paseo gave names to assistive
  technology.
- Windows were listed by title and brought forward every time.
- From a terminal pane inside Paseo, which passes for an ordinary field, Ctrl+K and Ctrl+L
  went to the shell. From the same place, clicking the magnifier, typing a name and clicking
  its row got there, and the name at the top said so.
- Paseo's list of keys was found under Help and read, with its note on where a key does not
  work.
- In a made-up chat application with two people called Nick, it asked. When a finder never
  opened, nothing was typed. Before there were checks, a word meant for the system's overview
  was sent as a message.

## Where the reviewers and the owner differ

- **Reading about it online.** Both reviewers had cut this, as out of date, untrusted, and a
  way for an application's name to leave. The owner asked for it. Proving each key answers the
  first two, and the third is in the question. They then asked for a stronger proof, which is
  step 6, and for no rule about whose page it is.
- **A key from an empty message box.** Neon would always click from a field. Fable would allow
  it, as otherwise a key is hardly ever used: the message box is where the guide leaves the
  keyboard. It is allowed.
- **Finding the keys by itself.** Neon would only ask the person, as hunting through menus was
  tried in one application. The owner asked for it to learn by itself, so menus are read, but
  only when the pages give nothing.
- **The system's own channels.** Reading focus from the window system and the input method is
  not "what is on the screen", strictly. Both reviewers called it the sound way, and it asks
  the computer, never an application.

## As built

Built on 1 January 2027. What differs from the design above, or is left out:

- **Not on Sway, Hyprland or niri yet**, nor on other Linux desktops but GNOME and KDE.
- **KDE** switches windows and clicks names that are on show. It does not say where the
  keyboard is, so nothing is typed and no shortcut is pressed there, and it is not told when
  the person touches the mouse.
- **Looking up is a web search only.** The link in an application's Help menu is not followed,
  and with the web switched off nothing is looked up.
- **Its own list of keys is not hunted for by itself.** When no page gives any, the assistant
  is told it may look under Help with `use_computer` if the person wants them.
- **A place nobody said** is asked about only once a stranger's words are in the turn, and so
  is a name that was offered, until they have answered. A row, or a word on the window that is
  no field, is always asked about when it begins like an action, offered or not.
- **A field counts as arrived at only when it is a new one**, or the one that was learned.
  Where the system names no field but this one could be it, the answer is "I think this is…",
  and "send it" asks.
- **A next or a previous shortcut is first tried there and back**, so both have to be known
  and allowed before either is pressed. One that works and then stays put is at the end of its
  list, and is kept.
- **"Back" leads to where they were**, also when they went there by hand, and to that window
  even when another of the same application has the same thing open.
- **A part of the window in front comes before an application of that name.** "The terminal" is
  Paseo's own where it has one, and the Terminal application otherwise.
- **The sign before a name is no part of it.** "Design" is #design, and is gone to unasked.
- **Pictures leave the mouse pointer out** on GNOME, as they do elsewhere. It rests on what was
  clicked last and hides letters of the next name.
- **Learning looks at the window they used last**, after the download, and nothing else may
  have come in front by then.
- **"Dictate" does not ask first** when arriving was not certain; "send it" does. Dictating is
  held back only when another window has come forward by itself.
- **Stopped half way, it leaves what it had opened**, since the mouse is theirs by then. Asked
  again, it closes that first: what it lists would be taken for what was there all along.
- **A card can come to the front** on a Wayland desktop without XWayland, where Jatayu has to
  show it in a window of its own. It stops then, as it does for any other window.
- **One nudge of the mouse can go unnoticed** when it falls within a few tenths of a second of
  something Jatayu did. Using it for longer does not.
- **Tried for real** on GNOME, in a made-up chat in Chrome with a stand-in model: a name takes
  1.5 to 2.5 seconds, a next or a previous one about 1, a window a few hundredths.
- **Untried for real:** Windows, macOS, KDE, Slack, and a real model.

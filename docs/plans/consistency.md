# One product: buttons, dialogs, tooltips, words and keys

Status: built, December 2026. These rules hold for every app and every later
change. The list bar, the action pane and a phone's top bar are in
[../mobile.md](../mobile.md); Settings has rules of its own in
[settings.md](settings.md).

The [November review](ux-review.md) gave the apps shared bars and colours. What
was left was smaller and everywhere: about 700 of the browser's own tooltips,
only two of which named a key; thirty dialogs in ten widths, most without a
close button; the same round icon button written out per screen; and a keyboard that did
a great deal in Mail and nothing at all in Notes or Files.

## Tooltips

One host, `components/ui/Tooltips.svelte`, draws every tooltip in the window. A
component never draws one, and the browser's own never appears: the host takes
an element's `title` while the pointer is on it. It shows after half a second,
at once when moving along a row of buttons, on Tab as well as the pointer, and
never on a phone.

| What it is                            | What the tooltip says                                                       |
| ------------------------------------- | --------------------------------------------------------------------------- |
| A button that is only an icon         | Its name, from `aria-label`, and its key. Write no `title`                  |
| A button with words on it             | Nothing, or one line with what the words cannot say. Its key, if it has one |
| Words cut short by the column         | The whole of them (`title` with the same text: shown only when it is cut)   |
| A relative time ("2 h ago", "Sat")    | The whole date and time                                                     |
| A mark with no words (a dot, a badge) | What it means, in a few words                                               |
| Something that needs explaining       | Not a tooltip. An `InfoTip`, the (i), which a finger can press too          |

- **A name is what pressing does**: a verb first, sentence case, four words at
  most, no full stop. "Archive", "Move to…", "Show the sidebar". An ellipsis
  when it asks something before acting.
- **A line of explanation** is one sentence of 90 characters at most.
- **Never the only place** something is said: a phone has no tooltips. What
  costs money, leaves the device or cannot be undone is said on the page.
- **Keys are never typed into the words.** `data-shortcut="mail:archive"` names
  a row of the shortcut table and the host reads the key from there. The list
  bar, the action pane and `IconButton` do it by themselves: an action `archive`
  in Mail looks for `mail:archive`. A context menu row takes `shortcut`.

## Icon buttons

`<IconButton icon="trash" label="Delete" onclick={…} />`, round, in three sizes:
`small` (28) inside a row or a field, the default (32), `large` (36) in a header.
On a phone each is at least 40. `danger` for what removes, `on` for a toggle that
is on, `busy` while it works. No component styles a `.close`, `.icon-btn` or
`.more` of its own.

The same meaning has the same icon and the same words everywhere:

| Meaning            | Icon      | Words                              |
| ------------------ | --------- | ---------------------------------- |
| Put away a layer   | `close`   | Close                              |
| Take out of a list | `close`   | Remove (it still exists elsewhere) |
| Destroy, or trash  | `trash`   | Delete                             |
| Change             | `pencil`  | Edit                               |
| Make               | `plus`    | New _thing_, or Add                |
| Mark as liked      | `star`    | Star, Favorite or Save             |
| Finish             | `tick`    | Done                               |
| Later              | `clock`   | Snooze…, Schedule…                 |
| Fetch again        | `refresh` | Refresh                            |
| The rest           | `more`    | More                               |
| Narrow             | `filter`  | Filter                             |
| Order              | `sort`    | Sort                               |

## Fields

- **A date** is `DateField`, **a time** `TimeField`, the two together
  `DateTimeField` (`components/ui/`). They hold what the browser's own did:
  `YYYY-MM-DD`, `HH:MM`, or both with a `T`. `field` beside other fields,
  `field-quiet` in a row of facts. Never `<input type="date">`:
  `scripts/consistency.test.mjs` refuses it, and the week, the month and the
  time with it.
- **A list to choose from, a tick, a number, a search, a long text** is the bare
  element, which `styles/controls.css` draws. No chevron, spinner or grip of a
  component's own.
- **A fact of an open thing** is a `Prop` in a `.props`.

## A few choices

`<Segmented value={…} options={…} onchange={…} label="…" />`,
`components/ui/Segmented.svelte`, is the one segmented control: two to five
choices of a word or two, all on show, one of them on. A settings page uses
`Choice`, which draws it or a menu by how many there are. A page's own sections
are `SubTabs`, and choices that carry facts or buttons of their own are cards.
`keys` makes the arrows move the choice, as in `Choice` and the grades in
Practice; the others do not have it yet.

`<DayPicker week={…} picked={…} ontoggle={…} label="…" />`,
`components/ui/DayPicker.svelte`, is the one row of days of the week, for
anything that happens on some of them: a routine, a reminder, a repeating
event, a site's limit. The week itself is `NUMBERED_WEEK` or `LETTERED_WEEK` in
`lib/ui/week.ts`, by how the record keeps its days.

## A row on a phone

A row carries one button at most, and it is ⋯. What a pointer finds as icons at
the end of the row is in that menu, and the same menu answers a right-click.

## Sidebars

`components/ui/sidebar/` draws what `app.css`'s "Sidebars" styles.

- `<SideRow label="Inbox" icon="inbox" selected={…} count={…} onclick={…} />`
  is a row that is one button. An emoji or a picture goes in `leading`, a dot or
  a badge is a child. `current` says `aria-current` too; only the sidebars that
  said it before pass it. A row with controls of its own (a note with a
  proposal on it, a calendar with its switch) writes itself.
- Rows being picked to act on many are `SidePickRow`, under a `SidePick`: one line
  on their own edges, with a box for all, how many, and what can be done, given as
  a bar's actions are (`TopBarAction`). It draws two as round icons and the rest in
  a ⋯, what deletes among them unless that is all there is. Never filled, never a
  card: it is a row. "Select …" in the heading's ⋯ starts it, a `.side-pick` "Done"
  in the heading and `Esc` end it.
- `<SideHead label="Shelves" add={{ label: 'New shelf', run }} />` is a heading
  and its add button. Other buttons are children, before it.
- `<SideName bind:value placeholder="Shelf name" oncommit={…} oncancel={…} />`
  names a new or renamed thing where its row will be.
- The row is another component's element, so a sidebar styles it as
  `.side-nav :global(.side-row.x)`.

## Popovers and pickers

- `components/ui/Popover.svelte` is a panel hung from what opened it: a press
  elsewhere closes it, a phone can put a scrim under it (`scrim`) and back puts
  it away (`back={false}` where the screen answers back for several at once).
  Its button and its positioned box are the screen's. Not a menu (`MenuPanel`),
  nor a dialog that holds the focus.
- `components/ui/SearchList.svelte` is a field that narrows the list under it,
  with the arrows, Enter and Escape. The two category pickers are its rows in a
  `Popover`. Not for suggestions under a field that keeps what is typed.
- What is opened from inside a popover or a dialog, and drawn outside it, says
  whose it is (`ownedBy`, `lib/ui/dismiss.ts`), so a press in it does not close
  what it came from. `lib/ui/floating.ts` places it, and keeps it on the screen.
- **A button's menu** hangs under the button (`menu.show(event, items)` finds the
  button that was pressed); the menu of a right-click opens at the pointer.
- **A menu on a phone** never opens a second one beside itself: a submenu takes
  the first one's place, with the way back on top, and a menu of more than seven
  rows comes up from the foot of the screen (`MenuPanel`).

## Dialogs

`<Sheet title="Add a calendar" size="medium" onclose={…}>`. The sheet draws the
heading and the close button, scrolls what is inside, and pins `footer` under it.
Escape, the scrim, the close button and a phone's back all do the same thing.

- **Three sizes**: `small` (420) asks a question or takes a line; `medium` (560)
  is a form; `large` (760) is a form with a list or a picture beside it.
- **The heading** says what pressing the main button will do ("Add a calendar"),
  or what this is ("Keyboard").
- **The footer**: anything destructive at the left, then Cancel, then the main
  button at the right. One main button, a verb ("Add", "Save"), never "OK".
  Ctrl/Cmd Enter presses it, from any field.
- **On a phone** a medium or large sheet is as wide as the screen and its footer
  stands above the keyboard.
- **From a sidebar** a sheet is drawn over the window by itself (`outOfSidebar`,
  `lib/ui/portal.ts`): a sidebar slides, and would take it along.
- **Not losing work**: a long form somebody fills in over minutes passes
  `scrimCloses={false}`, so a press beside it does not throw it away. While
  something is under way that must not be cut short (signing in, importing), a
  sheet is `locked`, and only its own buttons close it.
- A short form whose picker opens past its edge takes `sheetClass="spills"`.
- `ConfirmDialog` asks yes or no and `ChoiceDialog` asks which. Neither has a
  close button: Cancel is there. Ask only for what cannot be undone; for the
  rest act, and offer Undo in the toast. Mail that moves offers it in the pill
  a sent message has (`undo.offer`, `lib/ui/undo.svelte.ts`), for ten seconds.

## Pages and lists

- A list has a `ListBar`; an open thing has an `ActionPane`; a form has a footer.
- A pane that goes above the thing beside a pointer and at its foot on a phone
  is written once, around the thing, with `components/ui/DetailShell.svelte`.
- A plain header, a name with a few words under it, is
  `components/ui/PaneHeader.svelte`. One that is edited in place or carries
  menus writes its own with `.pane-titles`.
- **A page says its bar once.** What it put in a phone's top bar (`inTopBar`,
  and `alsoInTopBar` for a pane of a page) is what a desktop's `ListBar` draws
  too: `fromTopBar` turns the one into the other, and `withAdded` puts a pane's
  buttons in its page's bar. No row of buttons of its own under the bar.
- The bar does not repeat what the sidebar shows. The Library's shelves are tabs
  in its bar on a phone, or with the sidebar folded, and rows of the sidebar
  otherwise.
- A line of facts that can wrap takes `dotted` (`app.css`), which puts the dots
  between them and none at the start of a line. Not dots typed in the words.
- In a menu, what deletes is last, also when a bar had no room for it.
- A row of the Feed's queues (Up Next, In progress, History) is
  `components/feed/MediaRow.svelte`.
- A health chart's words about the point under the pointer are
  `components/ui/charts/ChartTip.svelte`, and its axis is
  `lib/ui/chart-scale.ts`.
- Nothing to show is `EmptyState`: one sentence for what is not here, one for what
  to do about it, at most one button. Loading is `Loading`, never a blank pane.
- The element that holds a page's title row and its content is a `column-page`,
  and the content a `page-column` (`app.css`), with `narrow` for forms, settings
  and names with values. The two have the same edges at any width; no component
  says a page's width itself. A screen that wants its cards closer sets `gap`.
  Words only a screen reader hears are `.sr-only`.
- **An opened thing has one row over it.** Its action pane says `title` and
  `detail` where the page does not, and the page's `ListBar` is not drawn over it.
- A section label is `.eyebrow`. A rail beside a list is `--detail-w`, a list
  beside a page `--list-w`, Mail's `--mail-list-w`.
- How things look -- which weight, which grey, where the accent goes, what gets a
  box -- is [design-language.md](design-language.md).
- Sizes and colours come from the tokens in `theme.css`. No pixel font sizes, no
  hex colours outside art and brand marks. `--text-2xs` is only for a count on an
  icon and the figures on a chart's axis.
- A shared part's element does not have the class of the component it is used in,
  so a scoped `.head > *` or `.head button` misses it. Write
  `.head > :global(*)`.

## Words

[words.md](words.md) rules: how the app speaks, and the one word for each thing.
`ui/scripts/words.test.mjs` holds to it what a script can see. What this page adds:

- Dates: "Today", "Yesterday", a weekday within the week, then "Nov 14", with the
  year only when it is not this one.
- Counts: "3 tasks", "1 task". Never "(3)" or "task(s)".

## Keys

Every key is a row in `lib/shell/shortcuts.svelte.ts`, and the same letter means the
same kind of thing in every app that has it. The model is Superhuman's, which
Gmail, Linear and Things readers already half know, with Slack's, Claude's and
the platform's for the chords.

**In every list**

| Key                        | Does                                                                              |
| -------------------------- | --------------------------------------------------------------------------------- |
| `J` `K`, `↓` `↑`           | next and previous                                                                 |
| `Enter`, `O`               | open it; in a note, an entry or a block already open, write in it                 |
| `Esc`                      | back one step: out of the text, then the selection, then the open thing           |
| `X`, `Ctrl/Cmd A`          | select it, select all (Files uses `Shift` and the arrows, as a file manager does) |
| `E`                        | done with it: archive a message, complete a task, mark a story read               |
| `S`                        | star, pin, favorite, save                                                         |
| `#`, `Delete`, `Backspace` | delete                                                                            |
| `H`                        | later: snooze, a due date, Up Next                                                |
| `L`, `V`                   | label it or say what it is; move it                                               |
| `B`                        | the other layout: the board, the covers, the grid, the month                      |
| `P`                        | play it, or have it read aloud                                                    |
| `Y`                        | sum it up                                                                         |
| `R`                        | answer it, in Mail; elsewhere fetch again                                         |
| `Z`, `Ctrl/Cmd Z`          | undo the last thing, while its Undo is offered                                    |

`C` presses the + on the page where there is one: a rule in Money's Rules, a meal
in Nutrition. Elsewhere it starts what the app is for.

One exception: `V` in the Feed opens the original, as it does in every feed
reader, because a story is not moved anywhere.

In a Practice session, `Space` shows the answer of a card that is turned over,
`1` `2` `3` grade it and `Enter` goes on from a typed one. `P` plays its sound
and `Z` takes the last grade back, as in the table above.

**In anything with days, weeks or months**: `←` `→` earlier and later, `T` today.

**Everywhere**

| Key                        | Does                                      | As in                      |
| -------------------------- | ----------------------------------------- | -------------------------- |
| `Ctrl/Cmd K`               | find a command                            | Slack, Superhuman, Linear  |
| `/`, `Ctrl/Cmd F`          | search this app                           | Gmail, Slack               |
| `C`, `Ctrl/Cmd N`          | start the next thing                      | Superhuman; Notes, Day One |
| `?`, `Ctrl/Cmd /`          | the list of keys                          | Gmail; Slack, Claude       |
| `G` then a letter          | go to an app                              | Superhuman, Linear         |
| `Ctrl/Cmd 1`–`9`           | the first nine apps in the bar            | Slack, every browser       |
| `Ctrl/Cmd [` `]`           | back and forward through the apps visited | Slack, Finder              |
| `Ctrl/Cmd \`, `Ctrl/Cmd .` | the sidebar; the assistant's side         | Linear; Slack              |
| `Ctrl/Cmd Enter`           | send, save or add what is being written   | Slack, Gmail, Claude       |
| `Ctrl/Cmd Shift L`         | open Sessions                             |                            |
| `Ctrl/Cmd Shift D`         | done with this step of a session          |                            |
| `Ctrl/Cmd ,`               | settings                                  | every Mac app              |

A browser keeps `Ctrl/Cmd 1`–`9` and `[` `]` for itself, so web access has
neither.

**In text**: the platform's `Ctrl/Cmd B`, `I`, `U`, and Slack's for the rest.
They are the editor's own, listed for the help sheet in `lib/editor/editor-keys.ts`.

### Adding a key

- Give it the meaning above, or none at all. A letter is a letter while somebody
  is typing.
- Add it with `listKeys` or `timeKeys` where one fits, so its words match the
  other apps'. The list it walks carries `data-key-list` and its rows `data-row`.
- Give it an `id` of `app:action`. That puts it in the button's tooltip and the
  menus.
- Where a bar already has the button, use `pressKeys`: the key presses whichever
  one is on screen (`lib/ui/offers.ts`), so its question, its Undo and its being
  disabled are the button's own and are not written twice.

## What checks this

- `scripts/consistency.test.mjs` fails on a `title` that repeats its
  `aria-label`, a tooltip that is too long or spells out a key, an icon button
  with no name, a dialog that is not a `Sheet`, a local copy of a shared control,
  a segmented control, a sidebar row or heading, a popover or a picker's list
  written out by hand,
  a scoped `> *` that misses the shared parts, and a font size or colour that is
  not a token. For the look it fails on a weight that is not 400, 500 or 600,
  capitals, the accent as a wash, a gradient anywhere but `scenes.css` and
  `charts.css`, a layer over the page that the page shows through, and a dashed edge round something that takes no drop. Exceptions
  are listed there by file, each with its reason; `--list` prints what it finds.
- `scripts/phone/check.mjs` opens every screen in a browser and fails on one that
  is wider than the window, a dialog whose backdrop does not cover it, and words
  read through other words. Run it in Dusk as well as Paper (`--theme dusk`).
- `scripts/shortcuts.test.mjs` fails on two rows for one key in one app, on a
  letter that means something else than it does above, and on a button that names
  a row there is not.
- `scripts/editor-keys.test.mjs`, `scripts/offers.test.mjs` and
  `scripts/tooltip.test.mjs` hold the smaller rules.

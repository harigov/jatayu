# Design language: ink on paper

Status: being built, December 2026. Rules here hold for every change to how the
app looks; [consistency.md](consistency.md) holds for what its parts are and
say. Where they meet, this note decides size, colour and weight, and that one
decides which part to use.

## Why

Before this the same information, at the same density as other good software,
read as crowded. Nine reviews, one per area, on a desktop at 1440 x 900 and a
phone at 393 x 852, found the same few causes in every app:

- **The accent was on everything.** One rust brown filled the + button, the
  action pane's main button, the assistant's round button and every badge, and
  tinted the open sidebar row, its label, its icon and its count, links, dates
  and charts. It also sat next to the red for overdue, so "selected",
  "proposed" and "late" looked alike.
- **Three selection colours**: the app's hue in the app bar, the accent in the
  sidebar, another tint of it in the list.
- **Boxes in boxes.** 237 full borders. A card had a border, a wash of colour, a
  tinted tile for its icon, and bordered rows. A task row had up to five pills.
- **Everything bold and everything small.** Seventeen font weights, and 1,640
  uses of 12 or 13 pixels against 214 of 14, much of it in a grey of 2.3:1.
- **Labels in tracked capitals** on a desktop, in sentence case on a phone.
- **No shared sizes**: ten control heights from 22 to 40 pixels.

## The rules

One sentence: quiet chrome, clear type, one voice of colour.

1. **One filled button to a window.** It starts something new or finishes what
   the screen is for, and it is in the title row: the +, Compose. `isFilled` in
   `topbar.ts` says which one a bar fills. An open editor or dialog has its own
   Send or Save. Buttons in cards and rows are never filled, but for what a page
   is there to begin: Practice's Start, the brief's Read. Everything else is
   neutral: `.btn-outline` is a quiet fill with no border, `.btn` alone is
   words. A primary button with nothing to do yet is neutral too.
2. **The accent is ink.** It is drawn in, not painted with: the one filled
   button, links inside text, focus, an on switch or tick, today, the line of
   the time now, the dot of something unread. Never a wash behind content, never a heading, never a selected
   row, never a chart of an app that has a hue of its own.
3. **What is open is neutral**: `--bg-active` in the app bar and a sidebar,
   `--bg-selected` in a list, words in `--fg`. The icon keeps its colour.
4. **An app's hue is a mark.** Its symbol, its sidebar icons, its own chart
   series. No washes, gradients or tinted tiles, but for the few cards that are
   painted whole (*Scenes*) and the marks of a chart (*Charts*).
5. **A category's colour is a dot of 6 to 8 pixels or a bar of 3.** The words
   beside it stay in text colours. Three exceptions: the calendar's blocks, a
   light fill of their colour with the bar and no border; the cover of a book
   or a film that has no picture; and a chart, whose marks are the colour of
   what they count.
6. **Red is late, failed or destructive**, and only the word that says so. A
   task's priority is its ring's weight, in `--warning`: never red, which on the
   same row says it is late.
7. **Space before lines.** Groups are told apart by space and a heading. A
   hairline goes between the rows of a dense list or table, and round a card.
   No box inside a box: what is in a card is rows.
8. **Metadata is text**: `Doing · Tomorrow · 1h 30m · #design`, in
   `--fg-subtle`; 13 pixels when it is the line under a title, 12 when it stands
   at the end of the title's own line. A status is a word and comes first. A pill
   is something to press.
9. **What the assistant suggests is a row with a gold spark** where the row's
   icon would be, the reason under it, and a tick and a cross. Gold is Jatayu:
   the mark, its button, its spark, and stars; nothing else is gold. On a time
   grid a suggestion is outlined where a real block is filled. No dashes; a
   dashed edge means one thing, a place to drop something.
10. **Round things are pressed, squarer things hold.** Buttons, tabs and icon
    buttons are pills and circles. Fields, rows, cards and menus have corners.

### Type

| Role                                    | Size and weight       | Colour        |
| --------------------------------------- | --------------------- | ------------- |
| Page title                              | 20 / 600, `--text-lg` | `--fg`        |
| Dialog and card group title             | 16 / 600              | `--fg`        |
| Card title                              | 14 / 600              | `--fg`        |
| Section heading (`.eyebrow`)            | 13 / 600, no capitals | `--fg-muted`  |
| Row title, body                         | 14 / 400, unread 600  | `--fg`        |
| Control                                 | 13-14 / 500           |               |
| Title of a row with an excerpt under it | 14 / 500              | `--fg`        |
| Secondary line: reasons, notes, places  | 13 / 400              | `--fg-subtle` |
| Meta: dates, counts, tags               | 12 / 400              | `--fg-subtle` |
| Axis ticks, app bar labels              | 11 / 500              |               |
| Figures                                 | 24 / 600, tabular     | `--fg`        |
| The figure a card leads with            | 34 / 600, `--text-3xl` | `--fg`       |
| The one figure a card is about          | 44 / 600, `--text-hero` | `--fg`      |

Lines are 24 pixels for 20, 22 for 16, 20 for 14, 18 for 13, 16 for 12 and 14
for 11. Three weights, 400, 500 and 600. `--fg-faint` is for placeholders, disabled
things and decoration, never for words somebody has to read.

### The title row

Always in this order: title with its line under it, earlier and later, the
views, then at the right filter, sort, layout, the rest, the ⋯, and last the
one main button. The views sit beside the title where the pane is wide enough
(720 pixels) and on a second line, from the title's left edge, where it is not.
The row is `--header-h` high in every pane, and what is in it is centred on one
line across the window, with a line under the title or without. A phone's bar
has at most three controls: the search, the ⋯ and the main one last; earlier
and later count for one. Content starts on the title's left edge: a pane has
one, and a card's outer edge stands on it.

In a narrow pane the title and the main button keep the first line. The other
icons fold into the ⋯ together, and the step goes under the title before the
title is cut short. A pane is dragged to a width, but gives some of it back
when the window is too small for what is beside it. Every page is looked at in a
window 900 pixels wide as well as in a large one.

### Surfaces

| Surface | Token                                     | Holds                                         |
| ------- | ----------------------------------------- | --------------------------------------------- |
| Frame   | `--chrome`, `--sidebar`, `--bg`           | The bars, the sidebar, a page of cards        |
| Page    | `--surface`; opaque, `--stage`            | Lists, a thread, a note: words on it          |
| Raised  | `--bg-raised`; menus and toasts `--float` | Cards: a hairline, no shadow. Menus: a shadow |
| Sunken  | `--bg-sunken`                             | Fields, tracks, wells. Never words to read    |

In most themes the frame and the page are washes over a gradient, so none of
their tokens is a colour by itself. Three rules follow. What lies on the page
paints nothing: a bar over a thread, a message's body, a story. What the page
scrolls under, or what covers it on a phone, is `--stage`, the page's colour made
opaque; a menu is `--float`; the app's lock is the backdrop. And a wash is never
ink: a halo round a point in a chart is `--card`, words on a filled button are
`--stage`.

A tile that opens something, like a folder, is a quiet fill (`--bg-hover`)
without an edge. A card has 20 pixels inside it, 16 on a phone, and 16 between
it and the next.

### Scenes

A page of cards had nothing on it to look at first: every card was the same
white rectangle, and the charts in them were thin grey lines. So a few cards are
painted, edge to edge, and the rest stay paper.

| Scene     | Cards                                                       | What it is                                 |
| --------- | ----------------------------------------------------------- | ------------------------------------------ |
| `sky`     | Brief, Weather                                              | The hour the brief is for; the weather out |
| `hue`     | Health, Mail, Feed and Screen time at a glance, Health today, Screen time today, Net worth, Money this month | The app's own colour, deep |
| `night`   | Last night                                                  | A night sky                                |
| `console` | Body                                                        | The dark the 3D figure stands on           |

- **Few.** One or two to a page: the card it opens on, and one that is about a
  time or a place. If every card were painted there would again be nothing to
  look at first. `lib/boards/scenes.ts` is the list.
- **A scene brings its own colours.** `styles/scenes.css` sets `--fg`,
  `--border`, `--accent` and the rest, white on dark, on the card itself, the
  same in every theme. What is drawn in a card uses the tokens it uses anywhere
  and does not ask where it stands. The one filled button is white.
- **Words clear 4.5:1 in every sky.** The bright part of a scene is in a corner.
  A new sky, or a lighter one, is measured behind the words, not judged by eye.
- **Gradients that stand still.** No picture files, no blur, no shadow, nothing
  that moves: WebKitGTK draws a blurred or moving layer again on every frame of
  a scroll.
- **Reading is paper.** A brief opened to be read loses its sky until it is
  closed.
- **A card is never a layer of its own**: no `isolation`, `z-index` or
  `transform` on it. The dialogs and lists opened from a card are drawn inside
  it, and would come out under the cards after it. One opened from a painted
  card goes out to the window (`lib/ui/portal.ts`), or it takes the scene's
  white ink with it.

### Charts

The marks are drawn once, in `styles/charts.css`, and a chart sets `--c`, the
colour of what it is about, and wears them. It uses its card's app's colour
(`--app`) unless it is about something with a colour of its own.

- **A card says its figure first**, large, with a line on what it means, and the
  chart stands under it as the shape of that figure.
- **A mark is lit from above**: full colour at its top, a lighter step at its
  foot. Now is at full strength, what is past is further back.
- **A column stands in a track**, so an empty day is a day and not a gap.
- **A line is a curve through every reading** and never above or below two
  neighbours (`lib/ui/curve.ts`). It ends in a point with a halo. A line that
  is the card's subject runs to the card's own edges (`.viz-bleed`).
- **A ranked list has its bar behind the row**, not under it.
- **A dial or a ring is one figure out of its own whole**: readiness, a day's
  calories, points to the next rank. Parts of a whole are a bar, never a pie.
- **Grey is what is left over** (`--chart-rest`): bulk mail, everything else.
- Columns rise once, in 0.6 s, when a card is first drawn, and not at all for
  somebody who asked for less motion.
- A colour somebody stored goes through `shownColor`, which lifts a deep one on
  a dark card by the theme's `--color-lift`.

### States

| State              | How it is drawn                                                         |
| ------------------ | ----------------------------------------------------------------------- |
| Pointed at         | `--bg-hover`, 120 ms                                                    |
| Pressed            | `--bg-active`, and a button gives by 2%                                 |
| Focus, by keyboard | 2 px of accent, 2 px off                                                |
| Open, selected     | `--bg-active` in the frame, `--bg-selected` in a list                   |
| Selected, unread   | both: the neutral fill, and the row keeps its dot and its 600           |
| On (a toggle)      | a neutral fill; a switch or tick is accent; a star is gold              |
| Not yet possible   | `--fg-faint` on `--bg-hover` for a main button, 35-45% for an icon      |
| Loading            | nothing for a quarter of a second, then one quiet line; no layout shift |
| Failed             | the words in `--danger`, in plain language, with what to do beside them |

Panes and sheets move for 220 ms on `--ease`. Ticking a task off draws its ring
full and then its tick, and the row stays for a moment before it folds away. The
task is saved as it is ticked; only the row waits, and a second press while it
does is an undo. All of it stops for somebody who asked for less motion.

### Sizes

Controls are 28, 32 or 36 (`--ctl-sm`, `--ctl`, `--ctl-lg`), and 40 or 44 to a
finger. Corners are 4 for a block or a tag, 6 for a cover, 9 for a row, a field
or a tile, 12 for a card or a menu, 16 for a sheet. Gaps come from `--sp-*`.
Words to be read stop at `--read-w`, a page of writing at `--measure`, lists at
`--page-w`. A pane that scrolls ends with `--fab-clear`, so the assistant's
button never stands on its last row.

Writing -- notes, the journal, the brief, a book's title on a cover with no
picture -- is in the one reading face, `--font-read`. Everything else is in the
interface's.

### Themes

Paper is the default and the reference: a frame of warm grey a step darker than
the page, near-white paper, warm greys and an ink blue. Every theme keeps
`--fg-subtle` at 4.5:1 or better on its cards. Glass themes keep their character
in the backdrop; the content over it is close to plain. The assistant's button is
the icon's gold on midnight in every theme, which is also why it does not count
as a second filled button. A change to a screen is looked at in Paper and in one
dark glass theme (Dusk): what is wrong in the others is wrong in that one.

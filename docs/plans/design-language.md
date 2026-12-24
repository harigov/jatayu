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

1. **One filled button to a screen.** It starts something new or finishes what
   the screen is for: the +, Compose, Send, Save. `isFilled` in `topbar.ts` says
   which one a bar fills. Everything else is neutral: `.btn-outline` is a quiet
   fill with no border, `.btn` alone is words. A primary button with nothing to
   do yet is neutral too.
2. **The accent is ink.** It is drawn in, not painted with: the one filled
   button, links inside text, focus, an on switch or tick, today and the time
   now, unread. Never a wash behind content, never a heading, never a selected
   row, never a chart of an app that has a hue of its own.
3. **What is open is neutral**: `--bg-active` in the app bar and a sidebar,
   `--bg-selected` in a list, words in `--fg`. The icon keeps its colour.
4. **An app's hue is a mark.** Its symbol, its sidebar icons, its own chart
   series. No washes, gradients or tinted tiles.
5. **A category's colour is a dot of 6 to 8 pixels or a bar of 3.** The words
   beside it stay in text colours. The calendar's blocks are the exception: a
   light fill of their colour, with the bar, and no border.
6. **Red is late, failed or destructive**, and only the word that says so.
7. **Space before lines.** Groups are told apart by space and a heading. A
   hairline goes between the rows of a dense list or table, and round a card.
   No box inside a box: what is in a card is rows.
8. **Metadata is text**: `Tomorrow · 1h 30m · #design`, 12 or 13 pixels in
   `--fg-subtle`. A pill is something to press.
9. **What the assistant suggests is a row with a gold spark** where the row's
   icon would be, the reason under it, and a tick and a cross. Gold is Jatayu:
   the mark, its button, its spark, and stars; nothing else is gold. On a time
   grid a suggestion is outlined where a real block is filled. No dashes; a
   dashed edge means one thing, a place to drop something.
10. **Round things are pressed, squarer things hold.** Buttons, tabs and icon
    buttons are pills and circles. Fields, rows, cards and menus have corners.

### Type

| Role                                   | Size and weight       | Colour        |
| -------------------------------------- | --------------------- | ------------- |
| Page title                             | 20 / 600, `--text-lg` | `--fg`        |
| Dialog and card group title            | 16 / 600              | `--fg`        |
| Card title                             | 14 / 600              | `--fg`        |
| Section heading (`.eyebrow`)           | 13 / 600, no capitals | `--fg-muted`  |
| Row title, body                        | 14 / 400, unread 600  | `--fg`        |
| Control                                | 13-14 / 500           |               |
| Secondary line: reasons, notes, places | 13 / 400              | `--fg-subtle` |
| Meta: dates, counts, tags              | 12 / 400              | `--fg-subtle` |
| Axis ticks, app bar labels             | 11 / 500              |               |
| Figures                                | 24 / 600, tabular     | `--fg`        |

Three weights, 400, 500 and 600. `--fg-faint` is for placeholders, disabled
things and decoration, never for words somebody has to read.

### The title row

Always in this order: title with its line under it, earlier and later, the
views, then at the right filter, sort, layout, the rest, the ⋯, and last the
one main button. The views sit beside the title where the pane is wide enough
and on a second line, from the title's left edge, where it is not. A phone
draws at most two buttons and the ⋯. Content starts on the title's left edge:
a pane has one.

### Surfaces

Four steps, lightest last on a light theme: the frame, a card's or a field's
fill (`--bg-sunken`), the page, a raised card or menu. Words that are read are
on the page or on a raised card, never on a sunken fill. Sunken fills are for
fields, tracks and wells.

### States

| State              | How it is drawn                                                         |
| ------------------ | ----------------------------------------------------------------------- |
| Pointed at         | `--bg-hover`, 120 ms                                                    |
| Pressed            | `--bg-active`, and a button gives by 2%                                 |
| Focus, by keyboard | 2 px of accent, 2 px off                                                |
| Open, selected     | `--bg-active` in the frame, `--bg-selected` in a list                   |
| Selected, unread   | both: the neutral fill, and the row keeps its dot and its 600           |
| On (a toggle)      | a neutral fill; a switch or tick is accent; a star is gold              |
| Not yet possible   | `--fg-subtle` on `--bg-active` for a main button, 35-45% for an icon    |
| Loading            | nothing for a quarter of a second, then one quiet line; no layout shift |
| Failed             | the words in `--danger`, in plain language, with what to do beside them |

Panes and sheets move for 220 ms on `--ease`. Ticking a task off draws its ring
full and then its tick. All of it stops for somebody who asked for less motion.

### Sizes

Controls are 28, 32 or 36 (`--ctl-sm`, `--ctl`, `--ctl-lg`), and 40 or 44 to a
finger. Corners are 4, 6, 9, 12 and 16. Gaps come from `--sp-*`. Every pane's
head is `--header-h`, so titles and bars line up across the window. Reading
text and task lists stop at `--page-w`.

Writing -- notes, the journal, the brief, a book's title on a cover with no
picture -- is in the one reading face, `--font-read`. Everything else is in the
interface's.

### Themes

Paper is the default and the reference: a frame of warm grey a step darker than
the page, near-white paper, and an ink blue. Every theme keeps `--fg-subtle` at 4.5:1 or better on its cards. Glass
themes keep their character in the backdrop; the content over it is close to
plain. The assistant's button is the icon's gold on midnight in every theme,
which is also why it does not count as a second filled button.

# Custom cards: your own HTML and CSS on any page

Asked for on Dec 24 2026: "panels that can take arbitrary HTML, and CSS, and can
be used by individuals to have panels that can show quotes or artwork, basically
decorate their overview and any other apps. Assistant should be capable of
setting it up properly for the user."

On screen it is a **card**, like everything else on a page (`words.md`; "panel"
is the mini window's old name): a **custom card**, filed under **Your own** in
Add a card.

## What it is

- A custom card is a small page of HTML and CSS with a name. It is kept in the
  vault once, and placed on any page of cards as often as wanted: Home, and the
  overviews of Health, Mail, the Feed, Money and Screen time.
- It shows words, SVG, CSS art and pictures from Files. It runs no script,
  fetches nothing from the internet, and nothing in it can be pressed.
- It wears the theme: the app's colors and typefaces are given to it as CSS
  variables, in all twelve themes.
- The person writes one in an editor with a live preview, or asks Jatayu.

The plan was reviewed by a second model before any of it was written. What it
changed is marked *(review)*.

## Decisions

### D1. A record of its own, placed by reference

`CustomCard { id, name, html, heading, created_at, updated_at }`, one
sealed row a card in a new table (schema step 14). A page holds an ordinary
`BoardCard` of type `custom` whose `subject` is the card's id, the way a tracker
card names its tracker.

Not a field of the `Boards` singleton: that record is read and rewritten whole
at every drag, and an older build that rewrote it would drop a field it does not
know. Not a file in Files, as an infographic is: a card is edited in place.

Its CSS is in the HTML, in a `<style>`. It had a field and a box of its own until
Hari asked on Dec 24 whether it needed one: a card is one thing to paste, to keep
and to ask Jatayu for, and a `<style>` had to work anyway.

### D2. A frame that runs nothing and opens nothing

The card is drawn in `<iframe srcdoc>`, never in the app's own document: CSS
somebody pasted must not restyle the app, and HTML must not reach it.

- `sandbox="allow-same-origin"`, and nothing else. No `allow-scripts`, ever.
- `allow-same-origin` is there so that this window can read how tall the content
  is and hand it the theme. The danger of that flag is what is paired with it:
  with `allow-scripts` the frame could take its own sandbox off, and with
  `allow-popups-to-escape-sandbox` a link could open a window that has the app's
  origin and no sandbox at all *(review: the first version of this plan had
  both links and popups)*. Mail and the Feed withhold it because their links
  have to open; a card's do not.
- **No links.** `<a href>` loses its address and keeps its words. A link is also
  how a card written by an assistant that had read a hostile mail could ask for
  a sign-in on Home, on every device. If links are wanted later they need a
  confirmation that names the site.
- The frame never takes the pointer (`pointer-events: none`) or the focus. So the
  card's right-click menu, a press and hold on a phone, and dragging while
  arranging work anywhere on it; WebKit would hear none of them otherwise.
- Its own policy, in the document's head: `default-src 'none'; style-src
  'unsafe-inline'; img-src <this vault's files route> data:; font-src <the app's
  own faces> data:; form-action 'none'; base-uri 'none'`. It also inherits the
  window's.
- **One allow-list, in Rust** *(review)*: `jatayu_mail::custom_card`, beside the
  one for mail, since that crate has the parser (ammonia). It keeps text markup,
  inline SVG without its animation elements, and pictures; everything else goes.
  What is in each `<style>` is handed over apart from the body, to go in the
  document's head after the theme. What a page's own `<body>` or `<html>` was
  styled with becomes a rule after the rest. What a card holds is what was
  written; it is cleaned each time it is read, so a card that came from an
  import or an older build is cleaned by the same rules. The interface only
  fills in pictures and writes the head.

### D3. Pictures come from Files

`<img src="files:<id>">` and `url(files:<id>)`, the way the assistant already
names a file in a reply. The interface swaps in this device's address for it
(`fileUrl`), only where the whole value is `files:` and an id, so a card cannot
carry web access's media token into anything else. `data:image/…` works. An
address on the internet does not load: a picture fetched each time Home opens
tells somebody's server so. The editor says it, and has **Insert picture**.

A card's pictures are in use, as a note's are: `RefKind::CustomCard`, kept until
the card can no longer come back from Recently deleted. A picture has to be of a
type every webview draws (`DRAWN_TYPES`), and not in the Files trash: an iPhone's
HEIC is a picture in Files and an empty frame on Home.

### D4. Height and width

Width is the card's size on the page (Narrow, Half, Full width). Height is the
content's: when the frame has loaded, again once its typefaces have settled, and
when its width changes, this window sets it to its least height (140px), reads
`scrollHeight`, and gives it that, up to 1200px, all in one task so that nothing
jumps. A frame with no width (a page not on screen) is not measured. In a row
with a taller card the frame fills the row, so `height: 100%` artwork covers its
card.

### D5. Heading or none

`heading: false` (the default) draws the content to the card's edges with no
title over it: a picture is a picture. While the page is being arranged the
heading and handles are drawn, as on every card. With a heading, the card's name
is the title. Everywhere else a card is named (the menu, "put it before…", what
a screen reader says) it goes by its own name, not "Custom card".

### D6. One of several, by the day

An element with `data-show="daily"` shows one of its children, the next one each
day. Thirty quotes make a quote of the day with no script, no routine and no
model call. Done by the interface from the local date, again at midnight and when
the window is looked at again.

### D7. The theme

The window's own values are written as variables on `:root`: `--fg --fg-muted
--fg-subtle --fg-faint --bg --card --bg-sunken --border --accent --danger
--success --warning --info --font-ui --font-read --font-mono`, with
`color-scheme`, a transparent background, `color: var(--fg)` and the interface's
typeface. The bundled faces are declared in the frame too: a document does not
inherit its parent's, and on Linux a quote would come out in whatever the system
picks *(review)*. When the theme changes the variables are set on the document
that is already there, not by loading it again.

### D8. What Jatayu can do

In `Kit::Pages`, beside `show_board` and `arrange_board`, and like them not over
MCP:

- **`save_custom_card`** (Write). `id?` (leave out to make one), `name`, `html`,
  `heading`, and `board?` / `size?` / `place?` to put it on a page in the
  same call. What is left out on a change is kept. Answers the id, the pages it
  is on, and `problems`.
- **`read_custom_card`** (Read, `Hears::Saved`). Its HTML, to change.
- `show_board` names each custom card on the page by its own name, and lists
  `custom_cards` (id, name, the pages each is on). A name is words the assistant
  may have written after reading a stranger's, so `show_board` is `Hears::Saved`
  once there is a card, and what a write answers names cards by id.
- `arrange_board` places one: `card: "custom"`, `subject`: id or name. Everywhere
  it takes a card on the page it takes a custom card's name too, since two of
  them make "custom" ambiguous *(review)*.
- The kit's words gain quote, poem, artwork, art, decorate, "my home" and the
  rest *(review: "put a quote of the day on Home" reached none of these tools)*.

No tool deletes one: Jatayu takes a card off a page, and the person deletes it in
the editor.

`problems` is what the allow-list took out, and any `files:` id that is not a
picture a card can show. Each is a sentence that says what to do instead. The card is
saved all the same; the tool's answer asks for it to be put right. The editor
shows the same sentences under its preview.

The tool's description carries what a model needs to make a good one: the
variables, the widths, that it fills its card, no scripts and no links, pictures
from Files, `data-show`.

### D9. Deleting

Deleting a card takes it off every page and puts it in Recently deleted.
Restoring brings the card back to **Your own**; it is placed again by hand.
**Undo**, in the ten seconds after, puts it back in its places too, and leaves
whatever else was arranged since.
Removing it from a page deletes nothing. A page that still names a card that is
gone (a phone that was offline saved the page again, a backup from before) draws
"This card was deleted", with Remove. The list is read once more before it says
so: a page can arrive before the list that has its newest card.

## Interface

- **Add a card** gains a group, **Your own**, first on every page: a tile for
  each custom card, and **New custom card**.
- **The editor**: a large sheet. Name; Show the name on the card; HTML;
  Insert picture; a live preview; the problems; Save, Delete. A new one starts
  from **Quote**, **Picture** or **Blank**. **Ask Jatayu** hands it to the
  assistant instead, keeping what was written first. A card changed elsewhere
  while it was open is said once before a save goes over it.
- **On the card**: Edit card… in its menu, and a pencil while arranging.
- A phone shows the same sheet, one column.

## Contracts

- `jatayu_core::board::custom`: `CustomCard`, `validate` (name 1–80 characters,
  at most 300 KB of HTML, at most 200 cards), `pages_with`,
  `custom_card_aad` → `jatayu.custom_card.v1:<id>`.
- `jatayu_mail::custom_card::draw(html, is_picture)` → `Drawn { body, style, problems }`.
- `RecordKind::CustomCard` (`custom_card`), exported in a part `cards`;
  `TrashKind::CustomCard`. Pages are not exported, so an imported card arrives
  in Your own and on no page.
- `JournalStore::{custom_cards, put_custom_card, delete_custom_card}`, defaulting
  to unsupported.
- Commands, all `scope: All`: `custom_cards` → `CustomCardDrawn[]` (`card`,
  `body`, `style`); `save_custom_card(id?, name, html, heading)` →
  `CustomCardDrawn`;
  `delete_custom_card(id)`; `draw_custom_card(html)` → `body`, `style`,
  `problems`, for the editor. Change kind `customCard`; the interface reads the
  pages again with it, since a delete and a tool's save change them.
- Catalogue: `custom` in `WIDGETS`, `subject: 'customCard'`, `everyPage: true`,
  which `offeredOn` answers for every page.
- An older server answers `unknown_command`: the group is not offered. An older
  interface leaves the card out of what it draws and puts it back when it saves
  the page (`PageCards`). Schema 13 locks an older build out of the same
  database, as every step has.

## Not in this

- Scripts. An interactive one is `draw_infographic`'s, in a frame with an opaque
  origin; a card that ran code on Home all day would need its own permission.
- Links, `<details>`, or anything else to press (D2).
- Live figures from the vault in a card (`{{tasks_due}}`).
- Pictures from an address on the internet.
- A change each hour, a preview at three widths, a tool that deletes *(review)*.
- Sharing cards between people.

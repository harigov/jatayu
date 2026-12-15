# Making and changing documents, presentations and spreadsheets

Hari asked (Dec 14 2026) for the assistant to make and update `.docx`,
`.pptx`, `.xlsx`, `.md`, `.html` and `.pdf` files in Files, with a single
place for reading and writing each format; OpenDocument is fine too.

## The shape

- **Three families, one source each** (`jatayu_core::authoring`):
  - text: `TextDoc` (Markdown, or a whole HTML page for `.html`/`.pdf`) → `.docx`, `.odt`, `.pdf`, `.html`, `.md`;
  - slides: `Deck` (slides with a layout, title, subtitle, Markdown body and right column, a picture, notes) → `.pptx`, `.odp`, `.pdf`;
  - sheets: `Workbook` (sheets of cells: text, number, bool, date, datetime, formula; number format, bold; column widths; a header row) → `.xlsx`, `.ods`, `.csv`.
- **One module a format** in `jatayu-service/src/documents/formats/` (renamed from `parse/`): `docx.rs` + `docx/{write,load}.rs`, `pptx.rs` + `pptx/…`, `xlsx.rs` + `xlsx/…`, `csv.rs` + `csv/…`, `odf.rs` + `odf/{text,slides,sheets,formula}.rs`, `html.rs` + `html/make.rs`, `pdf.rs` + `pdf/make.rs`. Each reads (the existing `parse`, for the reader and index), **loads** (back into its family's source, to change it) and **writes**.
- `formats/markdown.rs`: the Markdown ⇄ `Block` tree every text writer draws from and every text loader builds. `formats/package.rs`: the zip writer, XML escaping, the properties parts, and the "made here" checks.
- `documents/making.rs`: the one door: `write(source, pictures, format)`, `load(format, bytes)`, `made_here(format, bytes)`, `ready_pictures`. `ToolDocuments` (the core's `Documents` trait) calls it.
- **PDF is printed by headless Chrome** (`illustrate::html::print_pdf`, the warm, locked-down browser `draw_illustration` uses): a text document through the HTML writer, a deck through its own slide pages. The source is kept inside the PDF (a compressed `/JatayuSource` stream off the catalog), so a PDF made here can be changed; one made elsewhere cannot.
- **Changing a file** = load → change the source → write in the file's own format → `Vault::keep_earlier_version` (the old bytes into the Files trash, beside it, as `name (before 2026-12-14 10.42).ext`) → `Vault::replace_file_bytes` (same id, compare-and-swap on the hash).
- **Made here** = the file's properties name `Jatayu` (`docProps/app.xml` Application, ODF `meta:generator`, PDF source present, HTML `<meta name="generator">` and nothing sanitizing would remove). Word, LibreOffice etc. overwrite that when they save, so a file the person changed elsewhere is not "made here". Writing over a file not made here loses what the source cannot hold (`Loaded::left_out`): the tool is then `Destructive` (`destructive_when`) and the person is asked.
- **Pictures** are keys: `files:<id>` (an image in Files, which the core reads and checks like `read_file`) or `picture:<n>` (one that came out of a loaded file). The service makes every picture ready (upright, ≤ 2000 px, PNG or JPEG, `width`/`height` filled) before a writer sees it. **A writer never decodes a picture and leaves out a key that is not in the map.**

## The tools (core, `agent/tools/making.rs`, Domain::Files → Files kit)

| tool | effect | what |
|---|---|---|
| `make_document` | Write (Destructive when replacing a file not made here) | `name` (extension picks docx/odt/pdf/html/md; none → .docx), `markdown` or `html` (html only for .html/.pdf), `title`, `folder`, `paper` (`a4`/`letter`, default from the time zone), `replace` (a file id: rewrite that file in its own format) |
| `make_presentation` | same | `name` (pptx/odp/pdf; none → .pptx), `title`, `theme` (`light`/`dark`), `accent` (`#RRGGBB`), `slides` [{`layout` title/section/content/two_columns/picture, `title`, `subtitle`, `body`, `right`, `picture` (`files:<id>`), `notes`, or `keep: <n>` to keep slide n of the file being replaced}], `folder`, `replace` |
| `make_spreadsheet` | same | `name` (xlsx/ods/csv; none → .xlsx), `sheets` [{`name`, `rows` [[cell…]…], `header` (default true), `columns` [{`width`, `format`}], or `keep: "<sheet name>"`}], `folder`, `replace` |
| `edit_document` | same | `id`, `edits` [{`find`, `replace`, `all`}] on the exact text `read_for_editing` shows (Markdown, or the page's HTML), `title` |
| `edit_spreadsheet` | same | `id`, `sheet` (default the first), `new_sheet`, `cells` {"B5": cell…}, `append` [[cell…]], `delete_rows` [5, "7:9"] |
| `read_for_editing` | Read (Hears::Strangers) | `id`, `start`: the editable text — a text document's Markdown/HTML, a deck's slides numbered, a workbook's cells with addresses (`5: A5="Rent" \| B5=1200 \| C5==SUM(B2:B4)`) — plus `made_here` and `left_out` |

A cell in a call: a string (text; starting with `=` a formula; `'=` for text that starts with `=`), a number, `true`/`false`, `null` (empty), or an object `{"value": …, "format": "percent" | "#,##0.00" | …, "bold": true}` / `{"date": "2026-12-14"}` / `{"datetime": "2026-12-14T09:30"}`. Formats: the names in `authoring::NAMED_FORMATS` or an Excel code.

## Rules for every agent

- **Worktree** `/home/hari/.cache/ky-worktrees/makedocs` (branch `make-office-documents`). Do not commit or touch git. Do not edit files you do not own (table below); if you need a change elsewhere, say so in your final report under **Cross-asks**.
- **Read first:** this file; `crates/jatayu-core/src/authoring.rs`; `crates/jatayu-service/src/documents/formats/{mod.rs,markdown.rs,package.rs,zipped.rs}`; `documents/making.rs`; and the existing reader of your format (`formats/<fmt>.rs`) — its doc comments record traps found in real files.
- **Building:** only through `~/.cache/ky-checks/makedocs/agent-cargo.sh`, e.g. `agent-cargo.sh check -p jatayu-service --tests` and `agent-cargo.sh test -p jatayu-service --lib documents::formats::docx`. It takes a lock (other agents may be using it: it can wait minutes) and refuses anything else. Never run cargo directly, clippy, a whole test suite, npm, node, soffice or a browser. If errors appear only in files you do not own, another agent is mid-edit: wait a minute and try again; never fix their files.
- **Style:** as the codebase: a `//!` module doc replacing the CONTRACT STUB lines, saying what the module does and why; comments in plain, full sentences about the person and the file ("why", not "what"); rustfmt width 100; clippy-clean idioms (`sort_by_key`, no needless borrows, no `type_complexity`, no `too_many_arguments` — use a struct). No `unwrap`/`expect`/indexing that can panic on anything that came from a file or a call; every loop over file content bounded (`zipped::MAX_DEPTH`, the `authoring::MAX_*` limits).
- **Escape** every piece of text that goes into XML with `package::esc` (attributes too). Use `package::{Package, ooxml_core_props, ooxml_app_props, ooxml_root_rels, odf_meta, odf_manifest, odf_package}` for what they cover.
- **Loaders** use `zipped::Archive` (it guards against zip bombs) and `roxmltree` (as the readers do); they must be **deterministic** and, for this app's own output, **exact**: `load(write(x)).source == x` (for text, `x` is the canonical Markdown `markdown::print(&blocks)`), `made_here == true`, `left_out` empty. For a file made elsewhere: `made_here == false`, and `left_out` names in a few plain words what the source cannot hold that the file has (always at least the look it was given elsewhere; then charts, comments, tracked changes, footnotes, text boxes, animations, merged cells, … as found). Picture keys from a loaded file are `picture:1`, `picture:2`, … in the order the file holds them; their bytes and mime (from the part's extension) go in `Loaded::pictures`, `width`/`height` 0.
- **Links:** `http:`, `https:`, `mailto:` become real links; `files:` and anything else become their text only.
- **Tests** in a `#[cfg(test)] mod tests` in your own files: the writer's output is a zip with the parts it needs and **the existing reader** (`super::parse`, `super::parse_text`, …) reads the words back out; `load(write(x))` gives `x` back exactly and says `made_here`; a small hand-made file "from elsewhere" loads with `made_here == false`. Build `Block`s directly in your tests rather than through `markdown::parse` (another agent is writing it). No files written outside `tempfile`.
- **Report** at the end: files changed, what works, what you left out, test names, cross-asks. Keep it short.

## Ownership

| agent | owns | depends on |
|---|---|---|
| **core** | `jatayu-core/src/agent/tools/making.rs`, `jatayu-core/src/authoring.rs` (`picture_keys` and any helpers you add; keep the contract types as they are unless you report why), new `jatayu-vault/tests/tools/making.rs` + its `mod` line in `jatayu-vault/tests/tools/mod.rs` | `Documents::{write,load,made_here}`, `Vault::{replace_file_bytes,keep_earlier_version,content_hash}` |
| **docx** | `formats/docx/write.rs`, `formats/docx/load.rs` | `markdown::Block`, `package` |
| **odt** | `formats/odf/text.rs` | same |
| **pptx** | `formats/pptx/write.rs`, `formats/pptx/load.rs` | `markdown::{parse,print,Block}` for slide bodies |
| **odp** | `formats/odf/slides.rs` | same |
| **xlsx** | `formats/xlsx/write.rs`, `formats/xlsx/load.rs`, `formats/csv/write.rs`, `formats/csv/load.rs`; in `formats/xlsx.rs` only: a formula cell with no cached value reads as its formula (`=SUM(B2:B4)`) | `package` |
| **ods** | `formats/odf/sheets.rs`, `formats/odf/formula.rs`; in `formats/odf.rs`'s spreadsheet reading only: a formula cell with no value reads as its formula | `package` |
| **html** | `formats/markdown.rs` (`parse`, `print` first — others wait on them), `formats/html/make.rs`; `ammonia = "=4.1.9"` in `jatayu-service/Cargo.toml` if you use it | `package::esc` |
| **pdf** | `formats/pdf/make.rs` and a new `formats/pdf/make/deck.rs` (`mod deck;` in `make.rs`), `illustrate/html.rs` (`print_pdf` and what it needs) | `html::make::{write,sanitize}`, `markdown::parse` |

The supervisor owns everything else (`documents/making.rs`, `documents/mod.rs`, `formats/mod.rs`, `package.rs`, the catalogue's coverage lists, snapshots, README).

## Per agent

### docx

`write(doc, blocks, pictures)`: a valid Word package — `[Content_Types].xml` (with `png`/`jpeg` Defaults when pictures are used), `_rels/.rels` (`package::ooxml_root_rels("word/document.xml")`), `docProps/{core,app}.xml`, `word/document.xml`, `word/_rels/document.xml.rels`, `word/styles.xml`, `word/numbering.xml` (when there are lists), `word/settings.xml`, `word/footer1.xml` (page number, centred: a `PAGE` field), `word/media/imageN.{png,jpeg}`. Styles: `Normal` (11 pt, 1.15 line spacing, 8 pt after), `Title`, `Heading1`–`Heading6` (with `w:outlineLvl`), `ListParagraph`, `Quote` (indented, italic, left border), `Code` (paragraph: monospace 9.5 pt, light shading, no space between lines), `CodeChar` (character: monospace), `Hyperlink` (character), `TableGrid` (table: single borders). Blocks: heading → `HeadingN`; paragraph → `Normal`; list → numbered paragraphs (`ListParagraph` + `w:numPr` with `ilvl` = depth; one `abstractNum` for bullets (•, ◦, ▪ …) and one for numbers (1., a., i. …); each numbered list its own `w:num` with a `startOverride` of its start; an item's later paragraphs indented with no number; a task item's text begins `☐ ` or `☑ `); table → `w:tbl` `TableGrid`, header row bold and `w:tblHeader`, columns of equal width across the text, each column's alignment on its paragraphs; code → one `Code` paragraph a line; quote → its blocks in `Quote`; rule → an empty paragraph with a bottom border; page break → `<w:br w:type="page"/>`; picture alone in a paragraph → a centred inline drawing scaled to the text width (and at most two thirds of the text height), keeping its shape; a picture inside text → inline at its size scaled down to fit. Runs: bold, italic, strike, code (`CodeChar`), links (`w:hyperlink` + external relationship, `Hyperlink` style), breaks (`<w:br/>`), `xml:space="preserve"` on text. Page: `doc.paper` size, 1 inch margins, the footer. Title in `core.xml`.

`load(bytes)`: the reverse into `Block`s, then `markdown::print`; title from `core.xml`; paper from `w:pgSz` (A4 by default). For a file from elsewhere: headings by style or outline level (follow `w:basedOn`, as `docx.rs` does), lists by `w:numPr` and the numbering's `numFmt` (bullet or not) and `start`/`startOverride`, tables (first row is the head; merged cells repeat nothing), pictures (`a:blip r:embed` → media part), hyperlinks, page breaks; bold/italic/strike; monospace font → code. `left_out` as the rules say (comments.xml, `w:ins`/`w:del`, footnotes, headers/footers that are not a page number, text boxes, charts `c:chart`, embedded objects, fields such as a table of contents, and always "the fonts, colours and spacing it was given").

### odt

The same as docx for an OpenDocument text: `odf_package("application/vnd.oasis.opendocument.text")`, `content.xml` (`office:automatic-styles` for list and table and picture styles; `office:text` body), `styles.xml` (`Standard`, `Heading_20_1`…`6` with `style:default-outline-level`, `Text_20_body`, `Quotations`, `Preformatted_20_Text`, `Source_20_Text` (character), `Internet_20_link`, `Table_20_Contents`, `Table_20_Heading`; page layout of `doc.paper` with 2 cm margins and a footer with `text:page-number`), `meta.xml` (`odf_meta(title)`), `META-INF/manifest.xml` (`odf_manifest`, listing `Pictures/…`), `settings.xml` optional. Headings `text:h` with `text:outline-level`; lists `text:list` with bullet and number list styles (`text:start-value` for a numbered list that does not start at 1), nested lists inside `text:list-item`; tables `table:table` with `table:table-header-rows`; code `text:p` in `Preformatted_20_Text`, one a line (spaces as `text:s`, tabs as `text:tab`); quote paragraphs in `Quotations`; rule a paragraph style with a bottom border; page break a paragraph style with `fo:break-before="page"` on the next paragraph; pictures `draw:frame` + `draw:image xlink:href="Pictures/…"` sized in cm. Load it back exactly; for LibreOffice's own files follow the parent chain into `styles.xml` for headings (see the trap in `odf.rs`), `text:list` for lists, `table:table`, `draw:image`; `left_out` as the rules say (`office:annotation`, tracked changes `text:tracked-changes`, footnotes `text:note`, frames with text, charts `draw:object`, and always the look).

### pptx

A 16:9 deck (12192000 × 6858000 EMU) PowerPoint opens without repair: `[Content_Types].xml`, `_rels/.rels`, `docProps/{core,app}.xml`, `ppt/presentation.xml` (+ rels), `ppt/presProps.xml`, `ppt/viewProps.xml`, `ppt/tableStyles.xml`, `ppt/theme/theme1.xml` (Office colour scheme with `accent1` = the deck's accent, fonts Calibri Light / Calibri), `ppt/slideMasters/slideMaster1.xml` (+ rels to every layout and the theme; background white, or `111827` when dark; text `1F2937` or `F3F4F6`), one `ppt/slideLayouts/slideLayoutN.xml` per `Layout` (types `title`, `secHead`, `obj`, `twoObj`, `picTx`, named "Title Slide", "Section Header", "Title and Content", "Two Content", "Picture with Caption"), `ppt/slides/slideN.xml` (+ rels to its layout, its notes, its pictures, its links), and when any slide has notes `ppt/notesMasters/notesMaster1.xml` (+ its own theme) and `ppt/notesSlides/notesSlideN.xml`. Each slide's shapes are placeholders (`p:ph` of the layout's types) **with their own position** (`a:xfrm`), so the slide looks right whatever reads it. Title in the text colour with a short accent bar under it (a plain rectangle, not a placeholder) on content slides; bullets in the accent colour. Body: `markdown::parse(&slide.body)` — list items → `a:p` with `lvl` = depth and `a:buChar` (`•`, `–`, `•`…) or `a:buAutoNum type="arabicPeriod" startAt`, paragraphs → `a:buNone`; bold, italic, strike, code (`Consolas`), links (`a:hlinkClick` + slide relationship); `a:bodyPr` with `<a:normAutofit/>` so long text shrinks; a table in the body → an `a:tbl` graphic frame in the body's place (text before it above it). Layouts: title (centred title + subtitle), section (title + subtitle, left), content (title; body; with a picture: body on the left half, picture on the right, fitted), two_columns (body left, right right), picture (title; picture fitted in the large area; body as a one-line caption under it). Notes into the notes slide's body placeholder.

`load`: slides in `p:sldIdLst` order; layout from the slide layout's `type`; title (`ctrTitle`/`title`), subtitle, the first and second `body`/`obj` placeholder as `body`/`right`, the first picture as `picture` (`picture:n`); paragraphs back into Markdown (`lvl` + bullet → list items; `buAutoNum` → numbered); notes from the notes slide's body placeholder; theme `dark` from the master's background, `accent` from `accent1`; title from `core.xml`. A deck from elsewhere: placeholders as above, other text boxes appended to `body` as paragraphs, a layout guessed from what the slide has; `left_out`: always "its design (backgrounds, fonts, colours and where things sit)", then charts, SmartArt, animations and transitions, audio and video, as found.

### odp

The same deck as an OpenDocument presentation: `odf_package("application/vnd.oasis.opendocument.presentation")`, `styles.xml` with a 28 cm × 15.75 cm page layout (`style:page-layout` with `fo:page-width`/`height`), a master page (`style:master-page` with the background) and the drawing/presentation styles, `content.xml` with one `draw:page` per slide (`presentation:presentation-page-layout-name` as appropriate), its shapes as `draw:frame presentation:class="title"|"subtitle"|"outline"|"graphic"` with explicit `svg:x/y/width/height`, bullets as `text:list` with list styles in the accent colour (levels by nesting), pictures as `draw:frame` + `draw:image` in `Pictures/`, notes as `presentation:notes` with a `presentation:class="notes"` frame. Keep which layout each slide is in a way the loader reads back exactly (e.g. the page's `draw:name` is not enough: use a `presentation:presentation-page-layout-name` per layout, or the frames present). Load back exactly; LibreOffice's own `.odp` (title/outline/subtitle classes; the trap in `odf.rs`: some have no title placeholder) as for pptx; `left_out` likewise.

### xlsx (and csv)

`write(book)`: `[Content_Types].xml`, `_rels/.rels`, `docProps/{core,app}.xml`, `xl/workbook.xml` (sheets; `<calcPr fullCalcOnLoad="1"/>` so formulas are worked out on opening), `xl/_rels/workbook.xml.rels`, `xl/styles.xml` (fonts regular and bold; the two required fills; one border; `numFmts` for every code that is not built in (ids from 164); `cellXfs` made for each (font, numFmt) pair used, with `applyNumberFormat`/`applyFont`), `xl/worksheets/sheetN.xml`: `sheetViews` with a frozen first row when `header`; `cols` widths (given, else from the longest value in the column, 8 to 60 characters); `sheetData` with every cell's `r`; text as inline strings (`t="inlineStr"`, `xml:space="preserve"`); numbers `<v>`; booleans `t="b"`; dates and datetimes as serial numbers (1900 system, days since 1899-12-30) with the cell's or column's code, else `yyyy-mm-dd` / `yyyy-mm-dd hh:mm`; formulas `<f>` with no cached value. Header row cells bold. Sheet names made valid (≤ 31 characters, none of `[]:*?/\`, unique, never empty) — the core refuses bad ones first, this only guards. `load`: every sheet (hidden ones too: say so in `left_out` if from elsewhere), shared and inline strings, numbers, booleans, errors as text, formulas (`<f>`; a shared formula's dependents read as their cached value, and `left_out` says "some formulas were kept as their values"), dates by the cell's number format (built-in ids 14–22, 45–47 and custom codes with date parts, as `xlsx.rs` decides), number format codes (built-in ids mapped to their codes, custom from `numFmts`), bold, column widths, `header` when the first row is frozen. Exact for this writer's own files; `left_out` for others: always "its colours, borders and fonts", then charts and pictures, pivot tables, conditional formatting, data validation, merged cells, comments, defined names, macros, as found. In `xlsx.rs` (the reader), a formula cell with no cached value reads as `=` and its formula, so the reader and `read_document` show something for a sheet this app wrote.

`csv::write`: the one sheet (more than one → a `WriteError` saying to make an `.xlsx`), RFC 4180 quoting, CRLF line ends; numbers in Rust's shortest form; booleans `TRUE`/`FALSE`; dates `YYYY-MM-DD`, datetimes `YYYY-MM-DD HH:MM[:SS]`; a formula as `=` and its text; **text that starts with `=`, `+`, `-` or `@` gets a leading `'`** so a spreadsheet program opening it does not run it. `csv::load`: the delimiter as `csv.rs` finds it (comma, semicolon, tab); a cell that is a plain number (`-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?`) → number, `TRUE`/`FALSE` → bool, `YYYY-MM-DD` → date, `YYYY-MM-DD[ T]HH:MM[:SS]` → datetime, `=…` → formula, `'` + one of `=+-@` → text without the `'`, else text; `header` when the first row is all text and there is more than one row; `made_here` always (it is plain text). One sheet named after nothing in particular: `Sheet1`.

### ods

`write(book)`: `odf_package("application/vnd.oasis.opendocument.spreadsheet")`, `content.xml` (`office:spreadsheet` with `table:table` per sheet, `table:table-column` with column styles for widths, rows and cells: `office:value-type` float/string/boolean/date (+ `office:date-value`), percentage/currency where the format says, text in `text:p`; formulas `table:formula` via `formula::to_odf` with the value type float and no value), number styles (`number:number-style`, `number:percentage-style`, `number:date-style`, `number:time-style`, `number:currency-style`) made from the format codes, a bold cell style, the header row bold; a frozen header row through `settings.xml` (`HorizontalSplitMode` 2, `VerticalSplitPosition`… as LibreOffice writes it); `styles.xml`, `meta.xml`, manifest. `formula.rs`: `to_odf` / `from_odf` between Excel's A1 spelling and OpenFormula: `B2` ↔ `[.B2]`, `B2:C9` ↔ `[.B2:.C9]`, `Sheet2!A1` ↔ `[$Sheet2.A1]`, `'My Sheet'!A1:B2` ↔ `[$'My Sheet'.A1:.B2]`, `$` kept, `,` ↔ `;` between arguments, strings (`"a,b"`) untouched, `of:=` prefix; many unit tests. `load` exactly for this writer's files (format codes come back exactly as written for the codes this understands — keep a mapping both ways), and LibreOffice's (repeated rows and columns, capped as `odf.rs` does; `msoxl:` formulas taken as Excel's spelling; `left_out` as for xlsx). In `odf.rs`'s spreadsheet reading, a formula cell with no value reads as its formula.

### html (and Markdown)

**First** `markdown::parse` and `markdown::print` (the module doc is the spec; `pulldown_cmark` with tables, strikethrough, tasklists; a paragraph that is only `<!-- page break -->` → `Block::PageBreak`; inline/ block raw HTML → text; images → `Inline::Picture`; soft breaks → a space; hard breaks → `Inline::Break`; nested lists inside items; `print(&parse(print(b))) == print(b)`, tested hard — escaping of `*`, `_`, `` ` ``, `[`, `|` in table cells, `#` at a line start, a leading `1.` that is not a list, etc.). Tell the supervisor when they are done.

Then `html/make.rs`: `write(doc, blocks, pictures)` → one whole page: `<!doctype html>`, `<meta charset="utf-8">`, viewport, `<meta name="generator" content="Jatayu">`, a CSP meta (`default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:`), `<title>` (the title, else the first heading, else nothing), one `<style>` (readable: system font stack, 46rem column, 1.6 line height, tables with borders, code blocks, quotes; `@media print` and `@page { size: A4|letter; margin: 20mm }` from `doc.paper`, so the same page prints as the PDF), the blocks inside `<main>`; pictures as `data:` URIs with their words as `alt`, `max-width: 100%`; a page break `<div class="page-break"></div>` (`break-after: page`); every piece of text escaped. `sanitize(html, title, pictures)`: a page the model designed, made safe whatever it says (it may have been written after reading a stranger's mail): keep its structure, its `<style>` elements and `style`/`class`/`id` attributes; `src="files:<id>"` / `picture:<n>` → `data:` URIs from `pictures` (missing → the `<img>` removed); drop scripts, event-handler attributes, `javascript:` and other schemes (allow `http`, `https`, `mailto`, and `data:` only for pictures), frames, objects, embeds, forms and their fields, `<base>`, `<link>`, `<meta>` (put ours back); a pictures `src` that is not `data:` is dropped; then the same head as `write` (ours replacing theirs, their `<title>` kept, else `title`). It must be idempotent: `sanitize(sanitize(x)) == sanitize(x)`. `load(bytes)`: the page as `TextBody::Html` (decoded as `formats::decode` does, sniffing the charset), title from `<title>`, `made_here` = has our generator meta and sanitizing removes nothing, `left_out` = what sanitizing would remove, in words ("scripts", "forms", "embedded frames", "pictures from the web", "links to outside style sheets"). `made_here(bytes)` the same answer, cheaply.

### pdf

`illustrate::html::print_pdf(page, print)`: as `render` does (the warm browser, a tab of its own closed afterwards, `document()` + `without_refresh`, the same waiting for fonts and pictures, capped), then `Page.printToPDF` with `printBackground`, `preferCSSPageSize`, the paper in inches, the margins, `displayHeaderFooter` with a small centred "n / total" footer (`pageNumber`/`totalPages` classes) when `page_numbers`, and `generateDocumentOutline: true` (bookmarks from headings); the browser's failure said as the browser's, as `render` does. `pdf/make.rs`: `write(source, pictures)`: a Markdown `TextDoc` → `html::make::write` → print on `doc.paper` with page numbers; an HTML `TextDoc` → `html::make::sanitize` → print with no numbers (its CSS decides); a `Deck` → `deck::page(deck, pictures)` (in `make/deck.rs`): one 16:9 page a slide (`@page { size: 13.333in 7.5in; margin: 0 }`), each laid out as the pptx agent's layouts (title/section/content/two_columns/picture, the theme's light/dark and accent, the body via `markdown::parse` drawn as HTML lists and paragraphs, notes not printed) → print with no margins and no numbers. Then keep the source in the PDF with `lopdf`: a FlateDecode stream holding `{"v":1,"source":<the Source as JSON>}` referenced from the catalog as `/JatayuSource`, the Info dictionary's `/Producer` = `Jatayu` and `/Title`. `load`: the stream back (refuse more than 16 MB unpacked) into the `Source`, `made_here` true, no pictures; a PDF without it → `ParseError` saying it was not made here, so it cannot be changed: read it with `read_document` and make a new one. `made_here`: the stream is there. Tests: the source kept and read back on a small PDF `lopdf` makes in the test (no browser); the deck page's structure; a printed PDF only when `illustrate::html::available()` (and then read back by `super::parse` — the existing PDF reader — to find the words).

### core

`authoring::picture_keys`. In `making.rs`, every tool: schemas with the codebase's helpers (`schema`, `text`, `list`, `one_of`, `flag`, `number`; nested objects as JSON Schema written out, as `calendar.rs` and `jobs.rs` do); descriptions written for the model, as the other tools' are (what it does, when to reach for it, when not — `save_file` for plain text, `create_note` for writing meant to be read in the app; that a file is linked in a reply as `[name](files:<id>)`; that changing a file made elsewhere loses its look and asks the person first; that the earlier version goes to the trash). Gates: writing needs `check_access` (the switch), reading for editing `check_may_read`; files `kept_back` from the caller are refused; a picture key `files:<id>` must be an image the caller may read, present, at most 32 MB, read through the vault; `picture:<n>` only from the loaded file being changed. Origin `Assistant`, or `Jobs` when `ctx.unattended`. A new file: format from the extension (or the family's first), `import_bytes` into `folder` (`ensure_folder`). Replacing / editing: the file must be present, of a format its family writes; load it when the call needs it (`keep`, edits), else read its bytes; write; `keep_earlier_version` (old bytes); `replace_file_bytes(id, new, content_hash(file, old))`. Answers: `done(...)` + `path`, `link` (`[name](files:<id>)`), `format`, and for a change `earlier_version` (the trashed copy's id) and `left_out` when the file was not made here. `read_for_editing`: under `untrusted_text`, paged by `start` (characters, 24 000 a page) for text and slides, by rows for sheets (`sheet`, `start_row`; a few hundred rows a page). `destructive_when`: a call that writes over an existing file `ctx.documents.made_here` says was not made here. `describe`: the file's name and "rewritten; the earlier version goes to the trash". Validation with messages a model can act on (sheet names, counts against `authoring::MAX_*`, layouts, accent `#RRGGBB`, finite numbers, a `find` that is missing or found more than once without `all`). Tests in `jatayu-vault/tests/tools/making.rs` with a fake `Documents` (writes the source as JSON bytes, loads it back, `made_here` from a flag), following `tests/tools/documents.rs`: the switch off refuses; a new file lands with the right name and origin; a non-image picture key is refused; replacing keeps the id and puts the earlier version in the trash; `edit_document` (missing, ambiguous, `all`); `edit_spreadsheet` (cells, append, delete_rows, new_sheet); `read_for_editing` shows addresses; `effect_for` is `Destructive` for a file not made here and `Write` otherwise.

## Delivered

Built on branch `make-office-documents` (Dec 14). Every writer has a loader
beside it, and for a file written here `load(write(x)) == x` holds exactly,
tested per format and end to end in `jatayu-service/tests/making_real.rs`.

What the end-to-end pass showed (LibreOffice 26.2 headless, Chrome headless):

- Every file opens. LibreOffice converts each `.docx`, `.odt`, `.html`,
  `.pptx` and `.odp` to PDF, with the right page count.
- In `.xlsx` and `.ods`, LibreOffice computes the formulas, including the
  ones across sheets and a quoted sheet name.
- The decks look as designed in both themes. Impress needed four `.odp`
  fixes to get there; see below.

Decisions made on the way:

- **Canonical forms.** A Word or OpenDocument text comes back as
  `markdown::print` of what it holds.
  - A Markdown file and a PDF keep the source exactly as given; a Markdown
    file has no title.
  - A deck's `body`, `right` and `notes` come back without a trailing
    newline.
  - A sheet drops the empty cells that end a row (`.ods`), and a formula
    loses quotes its sheet name does not need.
- **Who made it.** The overwrite gate asks unless the file says this app
  wrote it.
  - A CSV counts as written here only when writing it again gives the same
    bytes, so a semicolon or LF file is asked about.
  - A page counts only when sanitizing it changes nothing.
  - A file over 24 MB counts as not made here (`MADE_HERE_READ_CAP`), since
    the gate reads it on the turn's thread.
  - A vault error at gate time asks.
- **Replacing in place.** The file's own bytes are hashed for the
  compare-and-swap, never the catalog's hash.
  - If the replace fails, the earlier version kept in the trash is deleted
    again.
  - If the file would be written exactly as it is, nothing is written or
    trashed (`action: "unchanged"`).
  - A PDF of slides is never replaced by a document, nor the other way.
- **Pictures.** A `files:` picture that cannot be prepared is an error, not
  dropped quietly.
- **Hostile files.**
  - XML nested deeper than 128 is refused before parsing
    (`zipped::too_deep`), because roxmltree recurses and a stack overflow
    aborts the process. This covers every office reader and EPUB.
  - The HTML sanitizer's CSS filter scans strings and comments together.
    It never emits what it did not scan, pads what it removes so the pieces
    left cannot join, re-runs until stable, and drops sheets that will not
    settle or are over 1 MB.
- **Printing.** `Page.printToPDF` gets 3 minutes (`Cdp::call_within`); other
  calls keep 30 s.

Not done / known limits:

- Nothing was opened in Word, PowerPoint or Excel; Microsoft's own "repair"
  prompt is untested, though the packages follow the part, relationship and
  element-order rules.
- Function names in formulas are not translated between Excel and ODF.
- A deck's slide geometry is fixed: one 16:9 size and five layouts, with no
  templates.
- A click on a link in a made page can still send its address somewhere
  (links stay links). `position: fixed` and similar CSS are kept.

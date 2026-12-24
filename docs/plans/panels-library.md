# One library of panels, app pages of panels, Feed list + settings, a loud Outbox

Hari's asks (Dec 19 2026):

1. The Feed/podcast/newsletter settings dialog (`SourceSettings.svelte`) is far too tall: organise it.
2. Podcasts sit in a subtree of their own in the Feed sidebar while feeds and newsletters are one list. Hari wants **every followed source in one linear list**.
3. Health's dashboard panels rearrangeable like the Overview's.
4. The mail home's panels (the reading pane with no thread open) rearrangeable like the Overview's.
5. Stat panels for the Feed, like Mail's and Health's, rearrangeable.
6. **One library of panels**: every app's panels are cards in `WIDGETS` (`ui/src/lib/dashboard.ts`). An app's page offers that app's cards; the Overview offers every card, its own included.
7. Mail stuck in the Outbox is a big deal: an easily visible warning **and** a notification.
8. Mail home: clicking a noisy sender or a suggestion card shows the mail it is about, by putting a query in the search field, so the person can act on the threads one by one or all together.

## The contract (laid and type-checked before any agent started)

- `ui/src/lib/dashboard.ts`
  - New catalogue entries. Health (group `Health`, app `health`, need `healthPanels`): `healthGlance`, `healthBody`, `healthTrends`, `healthInsights`, `healthDoses`, `healthActivity`, `healthSleep`, `healthVitals`, `healthFood`, `healthGlucose`, `healthTiming`, `healthLabs`, `healthWorkouts`. Mail (group `Mail`, app `mail`, need `mailHome`): `mailCounts`, `mailArrivals`, `mailNoisy`, `mailSuggestions`, `mailWorthALook`. Feed (group `Feed`, app `feed`, need `feedHome`): `feedGlance`, `feedActivity`, `feedTopSources`, `feedBacklog`. `reading` moved to group `Feed`; `healthToday` to `Health` and marked `overviewOnly`; `Money and health` became `Money`.
  - `SELF_LOADING` = `healthPanels`, `mailHome`, `feedHome`: needs the Overview store never reads. A panel loads its own app's store when it mounts.
  - `BOARD_APPS`, `offeredOn(type, section)`, `panelHost(type)` (`'health' | 'mail' | 'feed' | 'overview'`), `defaultBoard(app)`.
- `ui/src/lib/board.svelte.ts`: the `Board` interface (`id`, `section`, `widgets`, `shownWidgets`, `editing`, `add/remove/move/reorder/resize/retarget/rewindow/restoreDefaults`, optional `mount()` returning a cleanup), `AppBoard`, and the instances `healthBoard`, `mailBoard`, `feedBoard` (localStorage `jatayu.board.<app>`). The Overview store (`overview`) satisfies `Board` too (`id = 'overview'`, `section = null`).
- `overview.borrow(key, widgets)` / `overview.release(key)`: an app page that holds Overview cards (e.g. `topSenders` on the mail home) hands them to the Overview store so it reads for them (windows included). `AppBoard.mount()` does this; `BoardGrid` must call `board.mount?.()` in an `$effect` and return its cleanup.
- Component props (fixed; do not change them):
  - `PanelBody.svelte` `{ widget: Widget; board: Board }` -- routes by `panelHost` to `HealthPanel` / `MailPanel` / `FeedPanel` / `OverviewWidget`. Written; done.
  - `HealthPanel.svelte`, `MailPanel.svelte`, `FeedPanel.svelte` `{ widget: Widget; board: Board }` -- stubs; each app agent fills its own. Draw the **body** of the card only: `WidgetCard` draws the frame and heading (`specOf(type).label`), so a panel must not repeat its title. `board.section === null` means it is on the Overview.
  - `BoardGrid.svelte` `{ board: Board; adding?: boolean ($bindable); visible?: (w: Widget) => boolean; empty?: Snippet }` -- stub; the board agent fills it.
  - `BoardTools.svelte` `{ board: Board; adding?: boolean ($bindable) }` -- stub ("Add a card" + "Arrange"/"Done" for a page with no bar of its own).
- Mail search syntax added by the search agent: `category:<name>` (quoted when it has spaces: `category:"Sign-in codes"`), matched against a mail category's name, case-insensitively, or its id. `older_than:7d`, `from:`, `in:inbox` already exist.

## Since then (Dec 21 2026)

- **Screen time's summary is a page of cards too**: `screentimeBoard`, cards `screenGlance`, `screenWhen`, `screenCategories`, `screenTop`, `screenDevices` (group `Screen time`, need `screentimeHome`), drawn by `ScreenTimePanel`. On its own page they follow the range, devices and category there; on the Overview they cover the day, week or month so far on every device (`screentimeHome`).
- **To give another app a page**: add it to `BOARD_APPS`, a self-loading need to `SELF_LOADING`, a host to `panelHost` and `PanelBody`, a default to `defaultBoard`, an `AppBoard`, how its panels are read again to `REREAD` in `panelreads.ts` (the Overview's Refresh), and the page to `BoardId` and `Boards` in `jatayu_core::board`; then `npm --prefix ui run gen:cards`. "Add a card" and "Arrange" come from `boardActions` for a page with a bar, `BoardTools` for one without.
- The grid takes six columns from **880px**, not 960: an app's page (`--page-w`, less its margins) is 912px, so at 960 a half-width card was always drawn full width there.
- On a phone the Feed's page opens from **Home** above the list, as Mail's does (`PhoneHomeRow`).

## Since then (Dec 24 2026)

- **Twelve cards are painted** and every chart was drawn again. What may be painted, and how a chart's marks look, is in [design-language.md](design-language.md), *Scenes* and *Charts*. `WidgetCard` puts `data-scene`, `data-app` and `--app` on the card, and `SceneArt` draws what a gradient cannot: stars and a moon, a sun, rain, clouds.
- **A new card needs nothing for this.** It is paper until `scenes.ts` lists it, its charts take its app's colour from `--app`, and `data-fill` on its outermost element lets it take the height of a taller card beside it.

## Rules for every agent

- Edit **only** the files in your row. If you need a change elsewhere, say so in your final report under "Cross-asks" -- do not make it.
- **No builds, tests, type checks, linters or formatters**: no `cargo`, `npm`, `npx`, `node`, `svelte-check`, `eslint`, `prettier` -- not even `node --check`. The supervisor runs all of them once everyone is done. Write tests where the row says so; the supervisor runs them.
- No git commands that change anything (no commit, stash, checkout, reset). Reading `git diff`/`git log` is fine.
- Read the signatures you code against before using them (store methods, component props, types in `ui/src/lib/types.ts`). Svelte 5 runes throughout (`$state`, `$derived`, `$props`, `$effect`); match the surrounding code's style, comments in the same voice (plain sentences on *why*).
- UI words: plain, short, sentence case, no jargon (see how existing cards and buttons are worded).
- Final report: files changed, what each change does, anything unfinished, cross-asks, and anything the supervisor should check in a browser.

## Ownership

| Agent | Owns |
|---|---|
| A board | `components/BoardGrid.svelte`, `components/BoardTools.svelte`, `components/WidgetCard.svelte`, `components/AddWidgetDialog.svelte`, `components/OverviewView.svelte`, `components/OverviewWidget.svelte` (only if needed), `lib/board.svelte.ts` (internals only; keep the public interface) |
| B health | `components/HealthPanel.svelte`, `components/HealthToday.svelte`, `components/HealthView.svelte`, `lib/health.svelte.ts` (if needed), new `lib/healthpanels.ts` + `scripts/healthpanels.test.mjs` |
| C mail home | `components/MailPanel.svelte`, `components/MailHome.svelte`, `lib/mailhome.ts`, `lib/mailhome.svelte.ts`, `scripts/mailhome.test.mjs` |
| D feed home | `components/FeedPanel.svelte`, new `components/FeedHome.svelte`, `components/FeedView.svelte`, new `lib/feedhome.svelte.ts`, new `lib/feedhome.ts` + `scripts/feedhome.test.mjs`, `lib/mock-feed.ts` (only if the mock lacks data the panels need) |
| E feed list + settings | `components/FeedNav.svelte`, `components/SourceSettings.svelte`, `lib/feed.ts`, `lib/feed.svelte.ts`, the feed `scripts/*.test.mjs` its changes break |
| F outbox | `crates/jatayu-service/src/mail/outbox.rs`, the `outbox` command in `crates/jatayu-service/src/domains/mail.rs`, new `components/OutboxAlert.svelte`, `components/MailView.svelte`, `components/MailNav.svelte`, `components/NeedsAttention.svelte`, `lib/mail.svelte.ts`, the app-bar badge component, `lib/mock-mail.ts` (**only** its `outbox` mock) |
| G search | `crates/jatayu-core/src/mailsearch.rs`, `crates/jatayu-mailindex/src/query.rs`, `crates/jatayu-service/src/domains/mailsearch.rs`, `crates/jatayu-service/tests/mailsearch.rs`, `lib/mock-mail.ts` (**only** its search mock), any UI list of search operators (help/hints) |

## A -- the board (grid, frame, catalogue)

Extract the Overview's grid into `BoardGrid.svelte` and make every piece board-agnostic.

- `BoardGrid`: everything `OverviewView.svelte` does for the grid today -- `fillRows` spans, true sizes while arranging or placing, native drag-and-drop reorder, the "choose where it goes" placing step (bar + "Put it here" targets + "At the end" ghost), `AddWidgetDialog`, Escape/phone back closing them, the blank-space context menu (Add a card…, Arrange/Stop arranging, Put the page back as it was) -- against `board`, rendering each card as `<WidgetCard widget board index count dragOver><PanelBody widget board /></WidgetCard>`. Apply `visible` only while `!board.editing` and no card is being placed. Call `board.mount?.()` in an `$effect` (return its cleanup).
  - **Columns from the grid's own width, not the viewport** (it now lives inside a reading pane too): a `ResizeObserver` on the grid element; 6 columns at >= 960px, 3 at >= 560px, else 1. Drive the CSS with a `--cols` custom property or a class rather than `@media`.
- `WidgetCard`: take `board: Board` and use it for every layout operation and for `editing`; keep its tracker/window pickers (they call `board.retarget/rewindow`).
- `AddWidgetDialog`: take `section: Section | null` and the board's widgets (for the "already on the page" counts); offer `WIDGET_TYPES` filtered by `offeredOn(t, section)` and `widgetShown(t)`; title "Add to the Overview" or "Add to <App name>" (use `APPS`/the app's label from `lib/apps.ts`).
- `OverviewView`: keep its bar (week, Log a habit, Add, Arrange, ⋯), `SetupChecklist`, `NeedsAttention`, the empty state and the areas hint; replace the grid section with `<BoardGrid board={overview} bind:adding />`.
- `BoardTools`: small, quiet, right-aligned row: "Add a card" (icon `plus`) and "Arrange" (icon `grip`; "Done" while arranging), styled like the app's other small buttons.
- `OverviewWidget` should need no change; touch it only if it reads layout state from `overview` that should come from a board.

## B -- Health's dashboard as a board

- Split `HealthToday.svelte`'s blocks into `HealthPanel.svelte`, one branch per type: `healthGlance` (the top strip of tiles), `healthBody` (`HealthBody`), `healthTrends` (`HealthTrends`), `healthInsights`, `healthDoses` (Taken/Skip), `healthActivity`, `healthSleep`, `healthVitals`, `healthFood`, `healthGlucose`, `healthTiming` (medicine timing alerts), `healthLabs`, `healthWorkouts`. Keep their look; drop each block's own `card`/`page-card` frame and eyebrow title (the `WidgetCard` frame has the title) but keep the "All medications" style links as a small link row in the body. Move the shared derivations into `lib/healthpanels.ts` (pure, testable) where sensible, including `healthPanelHasContent(type, day, dashboard, …)` used as `BoardGrid`'s `visible` so a block with nothing today stays hidden as it does now.
- `HealthPanel` must work on the Overview too: call `health.start()` on mount (check it is idempotent and cheap when already started). Health's dashboard follows `health.date`; on the Overview (`board.section === null`) say which day it shows when it is not today.
- `HealthToday.svelte` keeps the stale-sources notice, then `<BoardGrid board={healthBoard} bind:adding visible={...} />` with an empty state. `HealthView.svelte` adds "Add a card" and "Arrange this page" actions to its `ListBar` spec when the Dashboard pane is showing (and to the phone top bar via the same spec).
- Tests: `scripts/healthpanels.test.mjs` for the pure rules (copy the shape of an existing `scripts/*.test.mjs`).

## C -- the mail home as a board, and cards that show their mail

- Split `MailHome.svelte` into `MailPanel.svelte` branches: `mailCounts` (the four tiles), `mailArrivals` (the 14-day chart + sentence), `mailNoisy`, `mailSuggestions`, `mailWorthALook`; the "tidied today · Undo" line stays on the home page under the grid. Move the dialogs and actions the panels raise (remove all, unsubscribe confirm, auto-setting confirm, unsubscribe results) with them so a panel works on the Overview too. `MailPanel` asks `mailHome` to load when it mounts if it has no data (it must work while the Mail app has never been opened -- check what `mailHome.refresh` needs).
- `MailHome.svelte` becomes: `<BoardTools board={mailBoard} bind:adding />`, `<BoardGrid board={mailBoard} bind:adding />`, the tidied line, and the loading/error states.
- **Click a card to see its mail.** Clicking a noisy sender's row (not its buttons) or a suggestion's text/row (not its buttons) puts a query in Mail's search field and shows the matching threads; the existing list then lets Hari act on them one by one or select them all. Queries, built by a pure, tested function in `lib/mailhome.ts`:
  - noisy sender: `from:<email>`
  - `unsubscribe`: `from:<email>`
  - `archiveOld`: `category:"<name>" in:inbox older_than:<days>d`
  - `archiveAutomatically`: `category:"<name>" in:inbox`
  - `clearCodes`: `category:"<name>" older_than:1d` (name from the sorting list, as `runAction` does)
  - `archiveInvites`: no search operator exists; open the "Waiting on you" view as `mailHome.openInbox` does
  - `turnOnScreener`: open the Screener
  Add a `mailHome.showMail(query)` (in `lib/mailhome.svelte.ts`) that switches the Mail app to the place a search covers every account (read how `mail.searchQuery`, the search setter and "All inboxes" work in `lib/mail.svelte.ts`, and how the top bar's field reads the query via `lib/apps.ts` `AppSearch`), goes to the Mail app if on the Overview, and sets the query so the field shows it. **Do not edit `lib/mail.svelte.ts`**; compose its existing public methods. Rows get `cursor: pointer`, a hover state, a `title` like "Show this mail", and keyboard access (a button over the text, not a click handler on an `li`).
- Tests in `scripts/mailhome.test.mjs` for the query builder (quoting a name with a quote in it, a sender with a plus in it).

## D -- the Feed's home and its panels

- New `lib/feedhome.ts` (pure stats) + `lib/feedhome.svelte.ts` (store `feedHome` with `data`, `loading`, `error`, `refresh({quiet})`, `refreshSoon()`, cleared on lock like `mailhome.svelte.ts`). Build the figures from what the Feed already has -- read `lib/feed.svelte.ts`, `lib/upnext.svelte.ts`, `lib/inprogress.svelte.ts`, the history scope and `lib/api.ts`'s feed commands -- **no new backend command**; if one is truly needed, it is a cross-ask. Panels:
  - `feedGlance`: tiles -- Unread (opens All), Up next (opens Up Next), In progress (opens In progress), Read this week (opens History). Use `StatTile`.
  - `feedActivity`: last 14 days, stories read and episodes heard per day (a small bar chart in the style of the mail home's arrivals chart; follow the chart house style: no donuts, the app's colour).
  - `feedTopSources`: sources read/heard most in the last 30 days, ranked, each opening that source.
  - `feedBacklog`: sources with the most unread, with how old their oldest unread story is, each opening that source.
- `FeedPanel.svelte` draws them; loads `feedHome` on mount when it has no data (must work on the Overview with the Feed never opened).
- New `FeedHome.svelte`: `BoardTools` + `BoardGrid board={feedBoard}`, refreshed quietly as stories are read (like `MailHome`'s `$effect`). `FeedView.svelte` shows it where the reading pane says "Select a story" today.
- Tests: `scripts/feedhome.test.mjs` for the pure stats.
- Do not edit `lib/feed.svelte.ts` (agent E owns it); read its public getters.

## E -- one list in the Feed sidebar, and a shorter settings dialog

- **One linear list.** The Following list in `FeedNav.svelte` shows every followed source -- web feeds, newsletters, podcasts -- as one flat list with no folder rows, no folder subtrees and no folder menus, in the store's order (as unfiled sources are listed today). Podcasts must not be set apart in any way. The kind chips and the sidebar search keep working over the flat list. Remove what only served folders in the sidebar (fold state pref use, folder menus) and the Folder field from the settings dialog, since folders no longer appear anywhere; keep the data model and OPML import/export untouched. Update `groupFolders`/`searchNav` users and their tests accordingly (a flat `searchNav`-like filter is fine).
- **The settings dialog.** `SourceSettings.svelte` is a single very tall column (name, folder, automation, podcast, clean-up…). Reorganise it so it fits on screen without scrolling in the common case: a compact header (icon, name, kind, address), then `SubTabs` (see `components/SubTabs.svelte` and how Settings pages use it) for its sections -- e.g. General · Automation · Podcast (shows only) · Clean-up -- with the Save/Cancel footer always visible. Group related controls on one line where they read naturally, keep every existing control and its behaviour, and cap the dialog's height (`max-height` ~80vh with the tab body scrolling).

## F -- a stuck Outbox is loud

- **Service** (`mail/outbox.rs`): notify on the **first** failed attempt of a send that will be retried ("Not sent yet: <subject>", body with the reason and when it will be tried next), keep the existing permanent-failure notice, and notify again when a retried send passes the old threshold (still failing after `SEND_RETRIES_BEFORE_TELLING` tries) with wording that says it is still stuck. Same `key` per draft so notices replace each other. Update the constant's docs and any tests in that file that pin the old threshold.
- **Stuck without failing**: make the `outbox` command (`domains/mail.rs`) also list queued sends that are past due by more than 5 minutes (attempts 0, `not_before` well past) -- a send whose account task never got to it -- flagged so the UI can say "Waiting to send" rather than an error. Check how `OutboxItem` is typed (`ui/src/lib/types.ts` is generated: if you add a field to the Rust type, add it to the TS type by hand in your report as a cross-ask -- the supervisor runs `gen:api`).
- **UI**: new `OutboxAlert.svelte`: a prominent warning banner ("2 messages are stuck in the Outbox" / reason of the newest / "Open Outbox" button → the Outbox list) in the danger/warning colours of the app. Show it at the top of the Mail list pane in `MailView.svelte` (visible whether or not a thread is open) and in `NeedsAttention.svelte` on the Overview. Make the Outbox row in `MailNav.svelte` read as a warning (warning colour, count). Put a warning dot on the Mail app-bar button while anything is stuck (find the app-bar component and how badges/dots are drawn). In `lib/mail.svelte.ts`, make sure the Outbox list is loaded once the vault unlocks and kept current (draft changes, a periodic check every couple of minutes while anything is in it), even if the Mail app was never opened.
- Mock: extend only the `outbox` part of `lib/mock-mail.ts` so the browser demo can show a stuck message (e.g. the existing `@refused.example` path).

## G -- `category:` in mail search

- `MailQuery::parse` (`jatayu-core/src/mailsearch.rs`): a `category:` operator (`Op::Category(String)`), quoted values with spaces supported like the other operators, negation like the others. Tests beside the parser's own.
- The index cannot match it (categories are not indexed): make `jatayu-mailindex/src/query.rs` treat `Op::Category` as no constraint, and have `domains/mailsearch.rs` resolve it -- the name matched case-insensitively against the mail sorting list's category names (or ids), then keep only threads whose category is one of those. Find where a thread's category lives (read `jatayu-core`'s mail thread/sorting types and how the mail list filters by category tab). Keep pagination honest: if filtering empties a page while more remain, read on.
- A service test in `crates/jatayu-service/tests/mailsearch.rs` (follow the file's fixtures).
- The mock (`lib/mock-mail.ts`, its search part only): honour `category:` (and `older_than:`, `from:` if it does not already) so the browser demo works.
- If the UI has a list of search operators anywhere (hints, help sheet), add `category:`.

# Pages of cards in the vault, arranged by the assistant too

Branch `layouts-in-vault`. Asked for on Dec 20 2026: "store layouts in db",
so that the assistant can rearrange the Overview and the apps' own pages
("move the brief panel above everything else on the Overview").

## What changes

1. **The four pages of cards live in the vault**, not in each window's
   `localStorage`: the Overview (`jatayu.overview.layout`), Health's
   dashboard, the mail home and the Feed's home (`jatayu.board.<app>`).
   One sealed singleton record, `jatayu_core::board::Boards`, holds every
   page that has been arranged. A page never arranged (or put back to its
   default) is absent and follows the catalogue's default, as today.
   The Overview's "introduced" list (`jatayu.overview.introduced`) moves
   with its page.
2. **A page follows the person**: the laptop, the machine under the desk, the
   phone apps and the web app all draw the vault's page. A change made in one
   reaches the others through the usual `changed` event (new kind `board`).
3. **The assistant can see and arrange the pages** with two new tools,
   `show_board` and `arrange_board`, in a new kit `pages`.
4. **Existing layouts are carried over**: the first time a window opens a vault
   with no page stored for a board, and that window has an arranged page under
   the old key, it saves it to the vault and then forgets the old key.

## Where the catalogue comes from

The cards, which page offers which, their sizes and day windows, the default
pages and the introduced list are decided by the interface (`WIDGETS`,
`offeredOn`, `defaultLayout`, `defaultBoard`, `INTRODUCED` in
`ui/src/lib/dashboard.ts`). `npm --prefix ui run gen:cards` writes them to
`crates/jatayu-core/src/board/cards.json` (committed), and
`ui/scripts/cards.test.mjs` fails when the two disagree. Rust reads the file
with `include_str!` (`jatayu_core::board::catalogue()`). Nothing in Rust
hard-codes a card.

## Contracts

### C1. Record types (`crates/jatayu-core/src/board/mod.rs`, written)

`BoardId` (`overview | health | mail | feed | money | screentime`), `CardSize`
(`small | medium | large`), `BoardCard { id, type, size, subject, days }`
(field for field `Widget` in `dashboard.ts`; Rust field `kind` is serde
`type`), `BoardPage { cards, introduced, updatedAt }`, `Boards { overview?,
health?, mail?, feed?, money?, screentime? }` (camelCase, absent = never arranged),
`boards_aad()`, bounds `MAX_CARDS = 200`, `MAX_ID_LEN = 128`,
`MAX_DAYS = 3660`, `check_page`, the catalogue (`CardInfo`, `Catalogue`,
`catalogue()`), `current_page`, and the arranging rules `next_id`,
`new_card`, `Place`, `add_card`, `move_card`, `remove_card`, `resize_card`,
`set_card_days`. The public signatures in that file are the contract; only
the bodies are to be filled in.

### C2. Storage

- `JournalStore` (`crates/jatayu-core/src/store.rs`), beside the notice
  settings: `fn boards(&self) -> Result<Option<Boards>>` (default `Ok(None)`)
  and `fn put_boards(&self, boards: &Boards) -> Result<()>` (default
  `Err(Error::Unsupported("storing pages of cards"))`).
- SQL: schema step **8**, `boards (id {int} PRIMARY KEY CHECK (id = 1), data
  {blob} NOT NULL)`, sealed under `boards_aad()`, the `mail_home` pattern.
  `SCHEMA_VERSION` 7 → 8; the baseline gains the table too. (Written as step 7;
  `main` took 7 for removing the Matrix chat first, so it was renumbered at
  merge time.)
- `Vault` (`crates/jatayu-core/src/vault/boards.rs`):
  - `pub fn boards(&self) -> Result<Boards>` -- `Boards::default()` until saved;
  - `pub fn update_boards<T>(&self, change: impl FnOnce(&mut Boards) -> Result<T>) -> Result<(Boards, T)>`
    -- under a new `EditLocks::boards` mutex, after `self.writable()?`; saves
    only when `change` changed something; answers what is stored. Calls no
    `wrote()` (no `RecordKind`; the commands declare their own change, as the
    notices row does).
- Conformance: a round trip of `Boards` (empty, one page, two pages, a page
  removed again) in `crates/jatayu-core/src/store/conformance/`.
- `jatayu_core::schema::bundle` lists `BoardPage` and `Boards`.

### C3. Commands (`crates/jatayu-service/src/domains/boards.rs`)

| name | scope | effect | change | args | returns |
|---|---|---|---|---|---|
| `boards` | All | Read | -- | none | `Boards` |
| `save_board` | All | Write | `Board / Updated` | `board: BoardId`, `cards: BoardCard[]`, `introduced?: string[] \| null` | `BoardPage` |
| `reset_board` | All | Write | `Board / Updated` | `board: BoardId` | `void` |

`save_board` runs `check_page`, stamps `updatedAt` with the service clock,
and keeps the stored page's `introduced` when the argument is omitted (empty
when there was none). `reset_board` stores `None` for that page.

`Kind::Board` (wire `board`) joins `crates/jatayu-service/src/events.rs`;
it has no `RecordKind`, like `Kind::Settings`. In `agent/turn.rs`'s
`written`, the tool `arrange_board` reports `Kind::Board`.

### C4. Tools (`crates/jatayu-core/src/agent/tools/boards.rs`)

Both are `NOT_OVER_MCP`, `Domain::Agent`, in the new `Kit::Pages`.

- **`show_board`** (Read). Args: `board` (optional; default `overview`;
  aliases per `BoardId::parse`). Answers
  `{ board, name, arranged, cards: [{ id, card, label, size, sizes, days, windows, subject }], can_add: [{ card, label, note, asks_for }] }`
  -- `cards` in drawn order; `can_add` is every card the page offers, in
  catalogue order (`asks_for` is the catalogue's `subject`, e.g. `tracker`).
- **`arrange_board`** (Write, `Keeps::No`). Args: `board` (required),
  `action` (`add | move | remove | resize | set_days | restore_default`),
  `card` (a card type for `add`; a card id from `show_board` otherwise -- a
  card type is accepted when exactly one card of that type is on the page),
  `place` (`top | bottom | before | after`; `add` defaults to `bottom`,
  `move` requires it), `relative_to` (card id or unique type, for
  `before`/`after`), `size`, `days`, `subject` (a tracker's id, for a card
  that asks for one). Runs inside `vault.update_boards`, starting from
  `current_page`; refuses a card the page does not offer, naming
  `show_board`; `restore_default` sets the page to `None`. Answers
  `{ ok, action, board, cards: [{ id, label, size }] }`.
- `Kit::Pages`: "the Overview and the apps' own pages of cards (Health's
  dashboard, the mail home, the Feed's home): what is on them, and adding,
  moving, removing and resizing cards". Pointed at by words such as overview,
  dashboard, panel, card, widget, layout, rearrange, home page, and by the
  Overview screen.

### C5. Interface

- `ui/src/lib/types.ts`: `BoardId`, `BoardCard` (`type: string`, `size:
  'small' | 'medium' | 'large'`, `subject: string | null`, `days: number |
  null`), `BoardPage`, `Boards`.
- `ui/src/lib/api.ts`: `boards()`, `saveBoard(board, cards, introduced?)`,
  `resetBoard(board)` (the generated client is regenerated by the
  supervisor).
- New `ui/src/lib/boards.svelte.ts`: loads the pages after unlock (`ready`),
  migrates old `localStorage` pages once (C6), saves one board at a time with
  only the latest pending change sent after an in-flight save, reloads on a
  `board` change unless that board has a save in flight or queued, clears on
  lock.
- `overview.svelte.ts` and `board.svelte.ts` keep their arranging methods
  and pure rules; only where a page is read from and written to changes.
  `restoreDefaults` calls `resetBoard`. Cards from the vault go through the
  same forgiving parse as before (`parseLayout`'s rules; app boards keep the
  `offeredOn` filter). After a reload the Overview refreshes what its cards
  need and the app boards re-borrow.
- Nothing is drawn on a board until its pages are loaded: no flash of the
  default page.
- `live`: `board` routes to `boards.reload()`; `ui/scripts/live.test.mjs`
  lists the kind.

### C6. Carrying over existing pages

On load, for each board the vault has no page for: if this window has an
arranged page under the old key (`parseLayout` not `null`; app boards
filtered by `offeredOn`), save it (the Overview with `introduced` from
`jatayu.overview.introduced`), and remove the old keys once their save
succeeded. A failed save keeps the key and uses the local page for this
session. A second device that finds a page already stored uses the vault's
and drops its own old keys: the first device to open the vault wins.

## Who does what

| Part | Agent | Files |
|---|---|---|
| A. Record rules, storage, vault | opencode (DeepSeek) | `jatayu-core`: `board/mod.rs` bodies + tests, `store.rs`, `testing.rs`, `vault/boards.rs`, `vault/mod.rs`, `store/conformance/*`, `schema.rs`; `jatayu-store-sql`: `boards.rs`, `lib.rs`, `schema.rs`, `journals.rs` |
| B. Commands, change kind | opencode (DeepSeek) | `jatayu-service`: `domains/boards.rs`, `domains/mod.rs`, `events.rs`, `agent/turn.rs`, `domains/meta.rs` if it maps tools to kinds, `tests/boards.rs` |
| C. Assistant tools, kit | opencode (DeepSeek) | `jatayu-core/src/agent/tools/boards.rs`, `tools/mod.rs`, `tools/kits.rs`, `agent/onscreen.rs` if needed, test lists of tool names outside `jatayu-service` |
| D. Interface | Sonnet | everything under `ui/` listed in C5, plus tests |
| Foundation, generated files, builds, tests, review, ship | supervisor | `board/mod.rs` contract, `cards.json` + scripts, `surface.json`, `mcp.json`, generated client, schema goldens, `record-schema.json` |

Agents do not build, test or commit; the supervisor compiles and tests
everything once they are done, reviews the whole diff, and ships with
`/ship`.

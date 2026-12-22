// The card catalogue as the Rust side reads it.
//
// The pages of cards are kept in the vault now (`jatayu_core::board`), and
// the assistant arranges them with `show_board` and `arrange_board`. Those
// run in Rust, which has to know what cards exist, which page offers which,
// the sizes and windows each may take, and the page each starts as. All of
// that is decided here, in `dashboard.ts`, and nowhere else: this module
// turns it into plain data, `gen-cards.mjs` writes that data to
// `crates/jatayu-core/src/board/cards.json`, and `cards.test.mjs` fails when
// the committed file no longer matches what `dashboard.ts` says. The same
// arrangement as `gen:api` and the generated command client, the other way
// round.

/** Every page of cards, as `jatayu_core::board::BoardId` spells them. */
export const BOARDS = ['overview', 'health', 'mail', 'feed', 'money', 'screentime']

/**
 * The catalogue, the default pages and the introduced cards, from a loaded
 * `dashboard.ts` module.
 */
export function catalogue(dashboard) {
  const { WIDGETS, BOARD_APPS, INTRODUCED, offeredOn, defaultLayout, defaultBoard } = dashboard
  const apps = [...BOARD_APPS]
  if (JSON.stringify(['overview', ...apps]) !== JSON.stringify(BOARDS)) {
    throw new Error(
      `BOARD_APPS changed (${apps.join(', ')}): update BOARDS here and BoardId in Rust`,
    )
  }
  const cards = Object.entries(WIDGETS).map(([key, spec]) => ({
    key,
    label: spec.label,
    note: spec.note,
    app: spec.app,
    size: spec.size,
    sizes: [...spec.sizes],
    windows: spec.windows ? [...spec.windows] : [],
    window: spec.window ?? null,
    subject: spec.subject ?? null,
    boards: BOARDS.filter((board) => offeredOn(key, board === 'overview' ? null : board)),
  }))
  const defaults = { overview: defaultLayout() }
  for (const app of apps) defaults[app] = defaultBoard(app)
  return { cards, defaults, introduced: [...INTRODUCED] }
}

/** The file's text: what `gen-cards.mjs` writes and `cards.test.mjs` compares. */
export function render(dashboard) {
  return JSON.stringify(catalogue(dashboard), null, 2) + '\n'
}

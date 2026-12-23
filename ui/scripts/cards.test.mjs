// The committed card catalogue must say what `dashboard.ts` says.
//
// `crates/jatayu-core/src/board/cards.json` is how the Rust side -- the
// assistant's `show_board` and `arrange_board` -- knows which cards exist,
// where each may go and what a page starts as. A card added here and not
// regenerated there is a card the assistant says does not exist; a default
// page changed here and not there is a page the assistant rearranges from the
// wrong starting point. See `cards.mjs`. To fix a failure:
//
//   npm --prefix ui run gen:cards

import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { load, makeCheck } from './harness.mjs'
import { BOARDS, catalogue, render } from './cards.mjs'

const here = dirname(fileURLToPath(import.meta.url))
const file = join(here, '..', '..', 'crates', 'jatayu-core', 'src', 'board', 'cards.json')

const { module: dashboard, close } = await load('/src/lib/boards/dashboard.ts')
const { check, ok, finish } = makeCheck()

const committed = readFileSync(file, 'utf8')
ok(
  'cards.json matches dashboard.ts (run `npm --prefix ui run gen:cards`)',
  committed === render(dashboard),
)

const cat = catalogue(dashboard)
const keys = new Set(cat.cards.map((c) => c.key))
for (const board of BOARDS) {
  for (const card of cat.defaults[board]) {
    ok(`${board}'s default ${card.id} is a card in the catalogue`, keys.has(card.type))
    const spec = cat.cards.find((c) => c.key === card.type)
    ok(`${board}'s default ${card.id} is offered on ${board}`, spec?.boards.includes(board))
  }
}
for (const type of cat.introduced) ok(`introduced ${type} is in the catalogue`, keys.has(type))
check(
  'every card is offered on the Overview',
  cat.cards.filter((c) => !c.boards.includes('overview')).map((c) => c.key),
  [],
)

await close()
finish('cards')

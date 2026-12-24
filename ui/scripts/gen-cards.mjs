// Write the card catalogue for the Rust side: see `cards.mjs`.
//
//   npm --prefix ui run gen:cards
//
// The output is committed, so a card added, renamed or moved to another page
// shows up in review on both sides.

import { writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { load } from './harness.mjs'
import { render } from './cards.mjs'

const here = dirname(fileURLToPath(import.meta.url))
const out = join(here, '..', '..', 'crates', 'jatayu-core', 'src', 'board', 'cards.json')

const { module: dashboard, close } = await load('/src/lib/boards/dashboard.ts')
try {
  writeFileSync(out, render(dashboard))
} finally {
  await close()
}

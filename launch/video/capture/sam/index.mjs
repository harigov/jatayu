// Sam's life, gathered: each part gives code for the end of the demo's
// modules (`append`), answers to commands (`answers`) and text to swap
// (`rewrites`). A lesson passes a part its options as `open.sam.<part>`, or
// `false` to leave the demo's own in its place. What is true of Sam is in
// README.md.

import { part as mail } from './mail.mjs'
import { part as plans } from './plans.mjs'
import { part as calendar } from './calendar.mjs'
import { part as notes } from './notes.mjs'
import { part as assistant } from './assistant.mjs'
import { part as home } from './home.mjs'
import { part as feed } from './feed.mjs'
import { part as files } from './files.mjs'
import { part as body } from './body.mjs'

const PARTS = { mail, plans, calendar, notes, assistant, home, feed, files, body }

export function sam(o = {}) {
  const out = { append: {}, answers: {}, rewrites: [] }
  for (const [name, part] of Object.entries(PARTS)) {
    if (o[name] === false) continue
    const p = part(o[name] ?? {})
    for (const [file, code] of Object.entries(p.append ?? {})) out.append[file] = (out.append[file] ?? '') + '\n' + code
    Object.assign(out.answers, p.answers ?? {})
    out.rewrites.push(...(p.rewrites ?? []))
  }
  return out
}

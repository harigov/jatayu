#!/usr/bin/env node
// Lay the score to the timeline as it is now: scripts/music.py `fit`, told
// where the scenes begin. Run it after any change of a scene's length;
// scripts/render.mjs does, before it renders.
//
//   node scripts/music-fit.mjs [film] [social]     → public/audio/music/{film,social}.wav
//
// Nothing is asked of ElevenLabs: it works from the takes already picked, in
// ~/.cache/jatayu-launch/music.

import { execFileSync } from 'node:child_process'
import { mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { build } from 'esbuild'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..')
const outfile = join(ROOT, 'out/.timeline-music.mjs')
mkdirSync(join(ROOT, 'out'), { recursive: true })
await build({ entryPoints: [join(ROOT, 'src/timeline.ts')], bundle: true, format: 'esm', platform: 'node', outfile, logLevel: 'silent' })
const t = await import(`${outfile}?t=${Date.now()}`)

/** The scenes the score's own sections were written to begin on (music.py TAKES.starts). */
const ON = { film: ['roll', 'turn', 'sunday', 'health', 'home'], social: ['roll', 'turn', 'monday'] }
/** Frames after the end card begins that the logo is there to be landed on. */
const LAND = 5

const which = process.argv.slice(2).filter((a) => ON[a])
const spec = {}
for (const cut of which.length ? which : Object.keys(ON)) {
  const specs = cut === 'film' ? t.FILM : t.SOCIAL
  const at = t.starts(specs)
  const close = specs.find((s) => s.id === 'close')
  spec[cut] = { scenes: ON[cut].map((id) => at[id] / 30), hit: (at.close + close.marks.cardIn + LAND) / 30, total: t.total(specs) / 30 }
}
execFileSync('python3', [join(ROOT, 'scripts/music.py'), 'fit'], { input: JSON.stringify(spec), stdio: ['pipe', 'inherit', 'inherit'], env: { OMP_NUM_THREADS: '2', ...process.env } })

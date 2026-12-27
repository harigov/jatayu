// What the pages say Jatayu can do at a computer is only what that computer
// reports it can.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: desk, close } = await load('/src/lib/assistant/desk.ts')
const { deskInfo, computerStepWords } = desk

const linux = {
  apps: true,
  files: true,
  sections: true,
  media: true,
  volume: true,
  settings: ['do_not_disturb', 'dark_mode', 'night_light'],
  lock: true,
  copy: true,
  see: true,
  act: true,
}
const windows = { ...linux, apps: false, media: false, volume: false, settings: [], lock: false }
const mac = { ...linux, settings: ['dark_mode'] }

const said = (a) => `${deskInfo(a)} ${computerStepWords(a).label} ${computerStepWords(a).also}`

assert.ok(!/apps,|Open apps|music|volume|lock|Disturb/.test(said(windows)))
assert.equal(
  deskInfo(windows),
  'Opens files and links, searches sites, copies text and sets timers.',
)
assert.ok(deskInfo(linux).includes('switches Do Not Disturb, dark mode and Night Light'))
assert.ok(deskInfo(mac).includes('switches dark mode'))
assert.ok(!/Disturb|Night Light|display modes/.test(said(mac)))
assert.equal(deskInfo(null), 'Opens links, searches sites and sets timers.')
assert.ok(!/apps|files|music|volume|lock|clipboard/.test(said(null)))

await close()
console.log('desk: all checks passed')

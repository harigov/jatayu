// The Friday scene on the desktop: the three proposals, the request typed in
// the rail beside them, and the routine it makes. The phone is
// friday-phone.mjs. Run from launch/video:
//   PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH node capture/scenes/friday.mjs [folder|rail]
//
// `rail` is the only part shot closer than the rest, the same 1440x900 window
// at 3.5x (5040x3150), because the film moves in until Jatayu's panel fills
// the frame, and the request and the reply have to be sharp there.

import { settle } from '../lib.mjs'
import { openStaged, stageProposals, filmClock, still, frames, box, union, pad, closeBrowser, writeManifest } from './friday-stage.mjs'
import { ASK, REPLY, ROUTINE } from './friday-words.mjs'

const manifest = []
const add = (entry) => {
  manifest.push(entry)
  console.log(`  ${entry.kind} ${entry.scene}/${entry.name}`)
}

// ── friday ──────────────────────────────────────────────────────────────

const RAIL = 'aside[aria-label="Jatayu"]'
const COMPOSER = `${RAIL} textarea`
const SEND = `${RAIL} button[aria-label="Send"]`
const row = (name) => `.list-row:has-text("${name}")`

const scene = 'friday'

/** Files, open on the Proposals folder. */
async function openFolder(opts = {}) {
  const opened = await openStaged({ day: 'friday', section: 'files', ticking: true, ...opts })
  const { page } = opened
  await stageProposals(page)
  // No next event in the top bar: no calendar of the film has one this evening.
  await page.evaluate(async () => {
    const { api } = await window.__jl.mod('/src/lib/api.ts')
    const { glance } = await window.__jl.mod('/src/lib/shell/glance.svelte.ts')
    api.glance = async () => ({ tasksToday: 2, unreadMail: 2 })
    await glance.refresh()
    if (glance.data?.nextEvent) throw new Error('the top bar kept a next event')
  })
  await page.locator(row('Northlight')).first().waitFor()
  await settle(page, 1500)
  return opened
}

const folderMarks = async (page) => {
  const rows = {
    fileAtelier: await box(page, row('Atelier Mar')),
    fileCasaVerde: await box(page, row('Casa Verde Studio')),
    fileNorthlight: await box(page, row('Northlight')),
  }
  const head = union(await box(page, 'nav.crumbs[aria-label="Folder"]'), await box(page, '.listbar .pane-title'))
  return { ...rows, head, files: union(...Object.values(rows)), folder: pad(union(head, ...Object.values(rows)), 12) }
}

/** The folder, which floats beside the phone while Jatayu reports. */
async function folderPart() {
  const { page, errors, close } = await openFolder()
  await still(page, scene, 'files-proposals', {
    marks: await folderMarks(page),
    note: 'Files → Documents → Proposals, as a list, A to Z. Three fictional PDFs.',
  })
  add({
    scene,
    name: 'files-proposals',
    kind: 'still',
    shows: 'Files, the folder Documents › Proposals: Atelier Mar, Casa Verde Studio and Northlight, a proposal PDF each',
    beat: 'Friday: what Jatayu read, beside the phone',
    notes: '`folder` is the title and the three rows; `files` the rows alone.',
  })
  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
  await close()
}

/** The rail beside the folder. Files' own sidebar is folded, so that the folder keeps its room. */
async function railPart() {
  const dpr = 3.5
  const { page, errors, close } = await openFolder({ dpr })
  await page.evaluate(async () => {
    const { sidebar } = await window.__jl.mod('/src/lib/shell/sidebar.svelte.ts')
    if (!sidebar.folded('files')) sidebar.toggle('files')
    const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
    if (!agent.open) await agent.toggle()
    await agent.startThread()
    window.__agent = agent
  })
  await page.locator(COMPOSER).waitFor()
  await settle(page, 4000) // the bird is built in a quiet moment
  await page.locator(COMPOSER).click()
  const clock = await filmClock(page, '2026-12-11T11:31:00Z')
  await settle(page, 300)

  // The scene shows only the end of the typing, a character a frame, which the
  // film plays at its own typing speed.
  const before = ASK.slice(0, -24)
  await page.locator(COMPOSER).fill(before)
  const chunks = [...ASK.slice(before.length)]
  const LEAD = 6
  const TAIL = 10
  const typed = LEAD + chunks.length
  const exchange = { rail: RAIL, composer: COMPOSER, send: SEND, ...(await folderMarks(page)) }
  await frames(
    page,
    scene,
    'rail-typing',
    typed + TAIL,
    async (i) => {
      const c = i - LEAD
      if (c >= 0 && c < chunks.length) await page.keyboard.type(chunks[c])
    },
    { clock, dpr, ms: 4000 / 30, marks: exchange, caret: 'initial', extra: { beats: { typed: typed - 1 } }, note: `Typed over frames ${LEAD}-${typed - 1}, one character each, after the rest of the request; held at both ends; not sent.` },
  )
  add({
    scene,
    name: 'rail-typing',
    kind: 'sequence',
    shows: 'Jatayu’s rail beside the Proposals folder; the request typed into the message box',
    beat: 'Friday: typed in the rail before leaving',
    notes: `Typing is frames ${LEAD}-${typed - 1}, a character a frame.`,
  })

  // The reply: the request as a sent turn, then create_routine, then the words.
  await page.locator(COMPOSER).fill('')
  const T = { prepare: 8, start: 14, finish: 30, words: 36 }
  const words = REPLY.split(/(?<= )/)
  const end = T.words + words.length * 2 + 2
  // It runs on past the last word until the desk has gone (scenes/Friday.tsx),
  // so the bird comes back to rest instead of stopping in the air.
  await frames(
    page,
    scene,
    'rail-reply',
    end + 150,
    async (i) => {
      const tell = (...events) => page.evaluate((list) => list.forEach((e) => window.__agent.applySpoken(e)), events)
      if (i === 0) {
        await page.evaluate((ask) => window.__agent.beginSpoken(ask), ASK)
        await tell({ type: 'started', messageId: 'film-fri-1' })
      }
      if (i === T.prepare) await tell({ type: 'toolPreparing', name: 'create_routine' })
      if (i === T.start) await tell({ type: 'toolStarted', callId: 'film-routine', name: 'create_routine', arguments: ROUTINE })
      // What the service says of a tool that changed something: "{action} {kind} {name}".
      if (i === T.finish)
        await tell({ type: 'toolFinished', callId: 'film-routine', name: 'create_routine', ok: true, summary: `created routine ${ROUTINE.name}`, mailLink: null, files: [] })
      const w = i - T.words
      if (w >= 0 && w % 2 === 0 && w / 2 < words.length) await tell({ type: 'delta', text: words[w / 2] })
      if (i === end) await tell({ type: 'finished', messageId: 'film-fri-1' })
    },
    {
      clock,
      dpr,
      ms: 1000 / 30,
      extra: { beats: { made: T.finish, words: T.words, said: end - 3 } },
      marks: { rail: RAIL, userTurn: `${RAIL} article.turn.user`, toolCard: `${RAIL} article.turn.assistant .card`, reply: `${RAIL} article.turn.assistant .reply`, composer: COMPOSER, ...(await folderMarks(page)) },
      note: `Sent at 0; create_routine from ${T.start}, done at ${T.finish}; the words from ${T.words}, all there at ${T.words + words.length * 2 - 1}.`,
    },
  )
  add({
    scene,
    name: 'rail-reply',
    kind: 'sequence',
    shows: `The request as a sent turn; Jatayu makes the routine (“Created routine”, “${ROUTINE.name}”) and says “${REPLY}”`,
    beat: `Friday: “${REPLY}” (create_routine, call_me)`,
    notes: `Sent at 0, the routine done at ${T.finish}, the words finished at ${T.words + words.length * 2 - 1}; then it is held.`,
  })
  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
  await close()
}

// ── run ─────────────────────────────────────────────────────────────────

const only = process.argv[2]
try {
  if (!only || only === 'folder') await folderPart()
  if (!only || only === 'rail') await railPart()
} finally {
  await closeBrowser()
}
writeManifest('friday', manifest)

// Scene `home`: one chat on four screens, and the lock screen each shows once
// the vault is locked. The chat is the run of friday-phone.mjs as it ends:
// the same question, the same yes, the same last words. Run from launch/video:
//
//   node capture/scenes/home-screens.mjs [laptop] [tablet] [browser] [phone]
//
// Writes public/shots/home/<screen>-{chat,lock}.png with sidecars (the phone's
// chat is friday-phone/sent.png, and the browser has left the film before the
// lock), and laptop-hover.png: the pointer on Lock.

import { mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { BASE, FILM_CSS, SHOTS, rects, settle, writeJson } from '../lib.mjs'
import { mobileBrowser, closeMobile, openPhone, MOBILE_CSS, PHONE_DPR } from './mobile-stage.mjs'
import { checkStage, quietShell, stageWorld } from './rollcall-stage.mjs'
import { ROUTINE } from './friday-words.mjs'

const DIR = join(SHOTS, 'home')
const WHEN = '2026-12-11T15:02:00Z'
const RESULT =
  'I’ve read all three. The second fits the budget, but its timeline clashes with your trip in March.\n\n' +
  'Want me to ask them for April, and copy Ana?'
const YES = 'Yes, do that.'
const SUBJECT =
  'to Inês Duarte <ines@casaverde.example.com>, Cc Ana Ferreira <ana@ferreira.example.com> — Re: Your proposal\n\n' +
  'Hi Inês,\n\nYour proposal fits our budget, but I’m away in March. Could we start in April instead?\n\nBest,\nSam'
const SENT = 'Sent, with Ana copied.'

const SIZES = {
  laptop: { width: 1440, height: 900 },
  tablet: { width: 1194, height: 834 },
  browser: { width: 1280, height: 800 },
}

async function openScreen(name) {
  const b = await mobileBrowser()
  const viewport = SIZES[name]
  const tablet = name === 'tablet'
  const context = await b.newContext({
    viewport,
    deviceScaleFactor: 2,
    ...(tablet ? { isMobile: true, hasTouch: true } : {}),
    timezoneId: 'Europe/Lisbon',
    locale: 'en-GB',
    colorScheme: 'dark',
  })
  await context.clock.setFixedTime(new Date(WHEN))
  await context.addInitScript(() => localStorage.setItem('jatayu.theme', 'dusk'))
  await stageWorld(context, {})
  const page = await context.newPage()
  page.setDefaultTimeout(60_000)
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto(`${BASE}/?theme=dusk&section=assistant&unlocked${tablet ? '&mobile' : ''}`, { waitUntil: 'domcontentloaded', timeout: 120_000 })
  // No unseen dots or counts: nothing on screen that is not the story's.
  await page.addStyleTag({ content: (tablet ? MOBILE_CSS : FILM_CSS) + ' .fresh, .new-dot, .pin .dot, .badge { display: none !important; }' + (name === 'browser' ? ' .controls { display: none !important; }' : '') })
  await page.locator('.shell').first().waitFor({ timeout: 180_000 })
  checkStage(context)
  await quietShell(page)
  await settle(page, 800)
  return { page, errors, close: () => context.close() }
}

/** The run's chat, told to the page as friday-phone.mjs tells it, without the voice bar. */
async function stageChat(page) {
  await page.evaluate(
    async ({ ROUTINE, RESULT }) => {
      const db = await window.__jl.mod('/src/lib/mock/mock-db.ts')
      const { agentMessages } = await window.__jl.mod('/src/lib/mock/mock-assistant.ts')
      const { api } = await window.__jl.mod('/src/lib/api.ts')
      const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
      const { assistant } = await window.__jl.mod('/src/lib/assistant/assistant.svelte.ts')
      const id = 'c-run-proposals'
      const at = new Date().toISOString()
      db.conversations.push({ id, title: '', createdAt: at, updatedAt: at, runId: 'run-proposals' })
      db.runs.unshift({
        id: 'run-proposals', routineId: 'ro-proposals', routineName: ROUTINE.name, slot: at, startedAt: at, finishedAt: at,
        outcome: 'done', reason: '', summary: RESULT, conversationId: id, seen: true, steps: 4,
        delivered: [{ to: 'phone', ok: true, detail: '' }],
      })
      let n = 0
      const say = (role, content, extra = {}) =>
        agentMessages.push({ id: `film-m${++n}`, conversationId: id, role, content, toolCalls: [], toolCallId: null, failed: false, createdAt: at, ...extra })
      say('user', ROUTINE.instructions)
      const calls = ['Atelier Mar', 'Casa Verde Studio', 'Northlight'].map((n) => ['read_document', { file: `${n} — proposal.pdf` }, `${n} — proposal.pdf`])
      calls.push(['list_events', { from: '2027-03-01', to: '2027-04-30' }, '9 results'])
      say('assistant', '', { toolCalls: calls.map(([name, args], i) => ({ id: `film-c${i}`, name, arguments: args })) })
      calls.forEach(([, , r], i) => say('tool', JSON.stringify({ summary: r }), { toolCallId: `film-c${i}` }))
      say('assistant', RESULT)
      api.confirmToolCall = async () => true
      // The demo's own chats and questions are a programmer's: not Sam's.
      api.listNotices = async () => []
      const other = { 'Plan a week in Porto': 'Ideas for the picture book', 'Tell me when CI on PR 412 finishes': 'Vera’s birthday' }
      const list = api.conversations.bind(api)
      api.conversations = async (...args) =>
        (await list(...args)).filter((c) => !c.title.startsWith('Which outboard')).map((c) => ({ ...c, title: other[c.title] ?? c.title }))
      const { notices } = await window.__jl.mod('/src/lib/notices/notices.svelte.ts')
      await notices.refresh?.()
      notices.awayCount = 0
      await assistant.refresh()
      await agent.refreshThreads()
      await agent.openThread(id)
      window.__agent = agent
    },
    { ROUTINE, RESULT },
  )
  await page.locator('.turn .reply', { hasText: 'copy Ana?' }).first().waitFor()
  const tell = (...events) => page.evaluate((list) => list.forEach((e) => window.__agent.applySpoken(e)), events)
  await page.evaluate((text) => window.__agent.beginSpoken(text), YES)
  await tell(
    { type: 'started', messageId: 'film-v1' },
    { type: 'toolStarted', callId: 'k1', name: 'draft_reply', arguments: {} },
    { type: 'toolFinished', callId: 'k1', name: 'draft_reply', ok: true, summary: '', mailLink: null, files: [] },
    { type: 'confirmationRequired', callId: 'k2', name: 'send_draft', subject: SUBJECT, arguments: { draft_id: 'd1' }, kind: 'outward', canPark: false },
  )
  await page.locator('.card.waiting .yes').first().click()
  await page.locator('.card.waiting').waitFor({ state: 'detached' })
  await tell(
    { type: 'toolFinished', callId: 'k2', name: 'send_draft', ok: true, summary: '', mailLink: null, files: [] },
    { type: 'delta', text: SENT },
    { type: 'finished', messageId: 'film-v1' },
  )
  await page.locator('.turn .reply', { hasText: SENT }).first().waitFor()
  await page.mouse.move(700, 5)
  await settle(page, 5000) // the bird is built in a quiet moment
}

async function still(page, name, marks = {}, dpr = 2) {
  mkdirSync(DIR, { recursive: true })
  await page.screenshot({ path: join(DIR, `${name}.png`), animations: 'disabled', caret: 'hide' })
  const v = page.viewportSize()
  writeJson(join(DIR, `${name}.json`), { width: v.width * dpr, height: v.height * dpr, dpr, rects: await rects(page, marks, dpr) })
  console.log(`  home/${name}`)
}

async function lock(page) {
  await page.evaluate(async () => {
    const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
    await app.lockNow()
  })
  await page.locator('.lock input[type=password]').waitFor()
  await page.mouse.move(5, 5)
  await settle(page, 2500)
}

const only = process.argv.slice(2)
const want = (s) => only.length === 0 || only.includes(s)

try {
  for (const name of ['laptop', 'tablet', 'browser']) {
    if (!want(name)) continue
    const { page, errors, close } = await openScreen(name)
    await stageChat(page)
    const LOCK = 'button.barbtn[data-shortcut="vault:lock-all"]'
    await still(page, `${name}-chat`, name === 'laptop' ? { lock: LOCK } : {})
    if (name === 'laptop') {
      // Solid, so that "Settings" under it does not show through.
      await page.addStyleTag({ content: '[role=tooltip] { background: #2b2c4a !important; backdrop-filter: none !important; }' })
      await page.locator(LOCK).hover()
      await page.waitForTimeout(1500)
      const tip = await page.evaluate(() =>
        [...document.querySelectorAll('[role=tooltip], .tooltip, .tip')].map((e) => [e.className, e.textContent]),
      )
      console.log('  tooltip:', JSON.stringify(tip))
      await still(page, 'laptop-hover', { lock: LOCK, tip: '[role=tooltip]' })
    }
    if (name !== 'browser') {
      await lock(page)
      await still(page, `${name}-lock`)
    }
    if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
    await close()
  }
  if (want('phone')) {
    const { page, errors, close } = await openPhone({ day: WHEN, section: 'assistant' })
    await lock(page)
    await still(page, 'phone-lock', {}, PHONE_DPR)
    if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
    await close()
  }
} finally {
  await closeMobile()
}

// Scene `friday`, the phone: the call answered into Jatayu's phone app. The
// ring before it is the phone's own screen and is drawn in the film
// (components/Phone.tsx `IncomingCall`); from Answer on, everything is the
// app, captured here in the phone layout at 3x (1170x2532). Run from
// launch/video:
//
//   PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH node capture/scenes/friday-phone.mjs [listening] [speaking] [yes] [send]
//
// Writes public/shots/friday-phone/ and friday-phone.manifest.json:
//   listening  loop, one breath of the light: the run's chat, "Listening"
//   speaking   loop, one turn of the bars: the same, "Speaking"
//   yes        film time from the start of Sam's line: heard, the reply
//              drafted, the approval card on frame CARD, "Waiting for your
//              tap", running on until after the tap in either cut
//   card       still, with the rects `card` and `send`
//   send       film time from the finger on Send: pressed, sending, sent, and
//              the reply, running on to the end of the scene in either cut
//   sent       still: the end of it
//
// Time is the film's: the page's clock is stopped and moved a thirtieth of a
// second a frame (the bird, the seconds beside "Thinking..."), and every CSS
// animation is held at the same moment, however long a frame takes to shoot.

import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { SHOTS, rects as rectsAt, settle, writeJson } from '../lib.mjs'
import { openPhone, closeMobile, PHONE, PHONE_DPR, EDGES } from './mobile-stage.mjs'
import { ROUTINE } from './friday-words.mjs'

const SCENE = 'friday-phone'
const DIR = join(SHOTS, SCENE)
const MANIFEST = join(SHOTS, `${SCENE}.manifest.json`)
const BEAT = 'Friday, out on a walk: the call'
const W = PHONE.width * PHONE_DPR
const H = PHONE.height * PHONE_DPR
const FPS = 30
/** A film frame in ms, whole, adding up to the film's own time. */
const msAt = (i) => Math.round((i * 1000) / FPS)

const only = new Set(process.argv.slice(2))
const want = (s) => only.size === 0 || only.has(s)

// ── What is said, asked and written ──────────────────────────────────────

/** What the run found: the call reads it aloud, so it is J's line, word for word. */
const RESULT =
  'I’ve read all three. The second fits the budget, but its timeline clashes with your trip in March.\n\n' +
  'Want me to ask them for April, and copy Ana?'
const YES = 'Yes, do that.'
const TO = 'to Inês Duarte <ines@casaverde.example.com>, Cc Ana Ferreira <ana@ferreira.example.com> — Re: Your proposal'
const BODY =
  'Hi Inês,\n\nYour proposal fits our budget, but I’m away in March. Could we start in April instead?\n\nBest,\nSam'
/** As send_draft_card writes it (jatayu-assistant tools/mail.rs): one line of who and what, then the message. */
const SUBJECT = `${TO}\n\n${BODY}`
const SENT = 'Sent, with Ana copied.'

// `yes`, in film frames from the start of s04_yes (1.55 s): "that." ends at 45,
// J's "Drafted." begins at 60 and her "You'll need to approve" at 92.
// Sam's words appear once the phone has come close and stopped (frame 52).
const HEARD = 70
const DRAFTING = 74
const DRAFTED = 82
const CARD = 92
const YES_FRAMES = 230 // past the tap: 223 frames in the film, 195 in the social cut
// `send`, from the finger landing
const LIFT = 4
const GONE = 15
const REPLY = 24
const SEND_FRAMES = 106 // past the end of the scene in either cut
// one breath of the listening light (2.4 s), one turn of the speaking bars (0.9 s)
const LISTENING = 72
const SPEAKING = 27

// ── Film time ────────────────────────────────────────────────────────────

/** Hold every CSS animation at film time `t` ms (since the page's clock was stopped). */
const hold = (page, t) =>
  page.evaluate((t) => {
    const seen = (window.__filmSeen ??= new WeakMap())
    for (const a of document.getAnimations()) {
      const end = Number(a.effect?.getComputedTiming().endTime ?? 0)
      // One that goes on for ever is well into its round, whenever it is met.
      if (!seen.has(a)) seen.set(a, end === Infinity ? t - 36_000 : t)
      const at = t - seen.get(a)
      if (end !== Infinity && at >= end) a.finish()
      else {
        a.pause()
        a.currentTime = at
      }
    }
  }, t)

const shootFrame = (page, dir, i) =>
  page.screenshot({ path: join(dir, `${String(i).padStart(4, '0')}.jpg`), type: 'jpeg', quality: 92, animations: 'allow', caret: 'hide' })

let now = 0 // film ms since the clock was stopped
/** `n` frames of film time; `step(i)` changes the screen as frame i begins. `still`: the page's clock stands (a loop). */
async function take(page, name, n, step, { clock = true, note = '' } = {}) {
  const dir = join(DIR, name)
  const shoot = want(name)
  if (shoot) {
    rmSync(dir, { recursive: true, force: true })
    mkdirSync(dir, { recursive: true })
  }
  const from = now
  for (let i = 0; i < n; i++) {
    now = from + msAt(i)
    if (clock && i > 0) await page.clock.runFor(msAt(i) - msAt(i - 1))
    await step(i)
    await hold(page, now)
    if (shoot) await shootFrame(page, dir, i)
  }
  now = from + msAt(n)
  if (clock) await page.clock.runFor(msAt(n) - msAt(n - 1))
  if (shoot) writeFileSync(join(dir, 'index.json'), JSON.stringify({ frames: n, fps: FPS, ext: 'jpg', width: W, height: H, dpr: PHONE_DPR, edges: EDGES, rects: await rectsAt(page, { bar: '.voice' }, PHONE_DPR), note }, null, 2))
}

/** One still, as the screen stands. */
async function still(page, name, marks, note) {
  mkdirSync(DIR, { recursive: true })
  await page.screenshot({ path: join(DIR, `${name}.png`), animations: 'allow', caret: 'hide' })
  const rects = await rectsAt(page, marks, PHONE_DPR)
  const lost = Object.keys(rects).filter((k) => !rects[k])
  if (lost.length) throw new Error(`${name}: no rect for ${lost.join(', ')}`)
  writeFileSync(join(DIR, `${name}.json`), JSON.stringify({ width: W, height: H, dpr: PHONE_DPR, edges: EDGES, rects, note }, null, 2))
}

// ── The stage ────────────────────────────────────────────────────────────

/** The run the routine made at three, and its chat: what answering the call opens. */
async function stageRun(page) {
  await page.evaluate(
    async ({ ROUTINE, RESULT }) => {
      const db = await window.__jl.mod('/src/lib/mock/mock-db.ts')
      const { agentMessages } = await window.__jl.mod('/src/lib/mock/mock-assistant.ts')
      const { api } = await window.__jl.mod('/src/lib/api.ts')
      const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
      const { assistant } = await window.__jl.mod('/src/lib/assistant/assistant.svelte.ts')
      const { voice } = await window.__jl.mod('/src/lib/voice/voice.svelte.ts')
      const id = 'c-run-proposals'
      const at = new Date().toISOString()
      db.conversations.push({ id, title: '', createdAt: at, updatedAt: at, runId: 'run-proposals' })
      db.runs.unshift({
        id: 'run-proposals',
        routineId: 'ro-proposals',
        routineName: ROUTINE.name,
        slot: at,
        startedAt: at,
        finishedAt: at,
        outcome: 'done',
        reason: '',
        summary: RESULT,
        conversationId: id,
        seen: true,
        steps: 4,
        delivered: [{ to: 'phone', ok: true, detail: '' }],
      })
      let n = 0
      const say = (role, content, extra = {}) =>
        agentMessages.push({ id: `film-m${++n}`, conversationId: id, role, content, toolCalls: [], toolCallId: null, failed: false, createdAt: at, ...extra })
      say('user', ROUTINE.instructions)
      const calls = [
        ['read_document', { file: 'Atelier Mar — proposal.pdf' }, 'Atelier Mar — proposal.pdf, pages 1–6'],
        ['read_document', { file: 'Casa Verde Studio — proposal.pdf' }, 'Casa Verde Studio — proposal.pdf, pages 1–8'],
        ['read_document', { file: 'Northlight — proposal.pdf' }, 'Northlight — proposal.pdf, pages 1–5'],
        ['list_events', { from: '2027-03-01', to: '2027-04-30' }, '9 results'],
      ]
      say('assistant', '', { toolCalls: calls.map(([name, args], i) => ({ id: `film-c${i}`, name, arguments: args })) })
      calls.forEach(([, , r], i) => say('tool', JSON.stringify({ summary: r }), { toolCallId: `film-c${i}` }))
      say('assistant', RESULT)
      // The turn on the screen is told to the page event by event, below: the
      // tap on Send answers that turn, which the mock has never heard of.
      api.confirmToolCall = async () => true
      await assistant.refresh()
      await agent.openThread(id)
      // As `phone/calls.svelte.ts` does when the phone says it was answered.
      if (!voice.adopt(id)) throw new Error('voice was not adopted')
      Object.assign(window, { __agent: agent, __voice: voice })
    },
    { ROUTINE, RESULT },
  )
}

const bar = (page, state) => page.evaluate((s) => void (window.__voice.state = s), state)
const tell = (page, ...events) => page.evaluate((list) => list.forEach((e) => window.__agent.applySpoken(e)), events)

const manifest = []
const add = (entry) => manifest.push({ beat: BEAT, scene: SCENE, ...entry })

const { page, errors, close } = await openPhone({ day: '2026-12-11T15:00:05Z', section: 'assistant', ticking: true })
try {
  await stageRun(page)
  await page.locator('.turn .reply', { hasText: 'copy Ana?' }).waitFor()
  await page.locator('.voice[aria-label="Talking to Jatayu"]').waitFor()
  // The bird is built in a quiet moment, and settles before the clock stops.
  await settle(page, 6000)
  const title = await page.locator('.topbar, header').first().innerText().catch(() => '')
  console.log('  bar:', title.replace(/\s+/g, ' ').trim())
  await page.clock.pauseAt(new Date('2026-12-11T15:00:40Z'))
  await page.clock.runFor(200)
  await settle(page, 300)
  const running = await page.evaluate(() => document.getAnimations().map((a) => [a.animationName ?? a.transitionProperty, a.effect?.target?.className?.baseVal ?? a.effect?.target?.className]))
  console.log('  moving:', JSON.stringify(running))

  await bar(page, 'listening')
  await take(page, 'listening', LISTENING, async () => {}, { clock: false, note: 'A loop: one breath of the listening light, 2.4 s.' })
  await bar(page, 'speaking')
  await take(page, 'speaking', SPEAKING, async () => {}, { clock: false, note: 'A loop: one turn of the speaking bars, 0.9 s.' })
  add({ name: 'listening', kind: 'sequence', frames: LISTENING, shows: 'The run’s chat in the phone app: what it was asked, 4 steps, what it found; the voice bar “Listening”', rects: ['bar'], notes: 'Loops without a jump.' })
  add({ name: 'speaking', kind: 'sequence', frames: SPEAKING, shows: 'The same, the voice bar “Speaking”', rects: ['bar'], notes: 'Loops without a jump.' })

  if (want('yes') || want('send')) {
    // Sam is heard; the reply is drafted; sending it stops on the card.
    await take(
      page,
      'yes',
      YES_FRAMES,
      async (i) => {
        if (i === 0) await bar(page, 'hearing')
        if (i === HEARD) {
          await page.evaluate((text) => window.__agent.beginSpoken(text), YES)
          await tell(page, { type: 'started', messageId: 'film-v1' })
          await bar(page, 'thinking')
        }
        if (i === DRAFTING) await tell(page, { type: 'toolStarted', callId: 'k1', name: 'draft_reply', arguments: {} })
        if (i === DRAFTED - 2) await bar(page, 'speaking')
        if (i === DRAFTED) await tell(page, { type: 'toolFinished', callId: 'k1', name: 'draft_reply', ok: true, summary: '', mailLink: null, files: [] })
        if (i === CARD) {
          // Only the question, with no toolStarted for the same call: the app keys its cards by call.
          await tell(page, { type: 'confirmationRequired', callId: 'k2', name: 'send_draft', subject: SUBJECT, arguments: { draft_id: 'd1' }, kind: 'outward', canPark: false })
          await bar(page, 'waitingForClick')
          await page.locator('.card.waiting .yes').waitFor()
        }
      },
      { note: `Heard at ${HEARD}, drafting ${DRAFTING}-${DRAFTED}, the approval card on ${CARD}, held for the tap.` },
    )
    const card = { card: '.card.waiting', send: '.card.waiting .yes', dont: '.card.waiting .no', message: '.card.waiting .long', ask: '.card.waiting .ask', bar: '.voice' }
    if (want('yes')) await still(page, 'card', card, 'The approval at rest: who it goes to, the whole message, Don’t and Send; the bar “Waiting for your tap”.')
    add({ name: 'yes', kind: 'sequence', frames: YES_FRAMES, shows: '“Yes, do that.” is heard, the reply is drafted, and the approval card lands', rects: ['bar'], notes: `Film time from the start of s04_yes; the card on frame ${CARD}.` })
    add({ name: 'card', kind: 'still', shows: 'The approval card whole: to Inês Duarte, Cc Ana Ferreira, the message, “This sends something to someone else.”, Don’t and Send', rects: Object.keys(card), notes: '`send` is where the finger goes.' })

    const at = await page.locator('.card.waiting .yes').boundingBox()
    await take(
      page,
      'send',
      SEND_FRAMES,
      async (i) => {
        if (i === 0) {
          await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2)
          await page.mouse.down()
        }
        if (i === LIFT) {
          await page.mouse.up()
          await page.locator('.card.waiting').waitFor({ state: 'detached' })
          await bar(page, 'thinking')
        }
        if (i === GONE) await tell(page, { type: 'toolFinished', callId: 'k2', name: 'send_draft', ok: true, summary: '', mailLink: null, files: [] })
        if (i === REPLY) {
          await tell(page, { type: 'delta', text: SENT }, { type: 'finished', messageId: 'film-v1' })
          await bar(page, 'listening')
        }
      },
      { note: `Send pressed at 0, let go at ${LIFT}, sent at ${GONE}, “${SENT}” at ${REPLY}.` },
    )
    if (want('send')) await still(page, 'sent', { bar: '.voice', reply: '.turn:last-child .reply' }, 'The end of it: the card is the line that says it was sent.')
    add({ name: 'send', kind: 'sequence', frames: SEND_FRAMES, shows: 'Send pressed under the finger, the card closes to its line, “Sent draft to Inês Duarte…”, and “Sent, with Ana copied.”', rects: ['bar'], notes: 'Film time from the finger landing.' })
    add({ name: 'sent', kind: 'still', shows: 'The end state', rects: ['bar', 'reply'], notes: '' })
  }
  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`)
} finally {
  await close()
  await closeMobile()
}

const old = existsSync(MANIFEST) ? JSON.parse(readFileSync(MANIFEST, 'utf8')) : []
const names = new Set(manifest.map((e) => e.name))
writeJson(MANIFEST, [...old.filter((e) => !names.has(e.name)), ...manifest])
console.log(`  ${MANIFEST}`)

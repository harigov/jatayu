// What the lesson on briefs (lessons/briefs.mjs) stages of its own, over Sam's
// life in capture/sam/. Everything on screen is the app's own; only what the
// demo has no answer for is made here.

const S = JSON.stringify

/** The line added in Settings, and what it brings. */
export const ASKED = 'End with what I wrote in my journal on this day last year.'
const YEAR_AGO = {
  section: null,
  title: 'A year ago today',
  body: 'On December 7, 2025, you wrote: “Drew a girl with a lantern on the back of a ferry ticket. **There might be a book in her.**”',
}

/** The evening's, with what was done on Monday in the lesson's own words. */
const EVENING = {
  headline: 'The title is up and the spine is done. **Tomorrow is a holiday.**',
  parts: [
    { section: 'review', title: 'How today went', body: `- You **raised the title**, left 12 mm for the spine and answered Marcus.
- Lunch with Tom, and chapter five’s dates with Yuki.` },
    { section: 'schedule', title: 'Tomorrow', body: `- **9:30** Focus: spread 16, until 12:30
- **5:30** Life drawing, until 7

Spread 16 is the one thing due. The next hard date is the cover, on Thursday at noon.` },
    { section: 'mail', title: 'Waiting on you', body: '**Sofia Alonso** needs the license terms signed before Friday.' },
  ],
}

const BRIEF = `
;(() => {
  const made = mockBrief
  mockBrief = function (kind, now = new Date()) {
    const b = made(kind, now)
    // Sunday's, with the week ahead first.
    if (kind === 'weekly') b.parts = [...b.parts].sort((x, y) => (y.section === 'week') - (x.section === 'week'))
    // Long enough to take two lines, as the others do: one long line runs out
    // of the picture.
    if (kind === 'weekly' && b.day === '2026-11-29') b.headline = 'A steady week: **chapter four** to sketch, and ideas for the cover by Thursday.'
    if (kind === 'evening') {
      const e = ${S(EVENING)}
      b.headline = e.headline
      b.parts = e.parts
      b.digest.done = [
        { id: 'task-title', title: 'Raise the title on the cover', priority: 'high', purpose: 'Finish The Lantern Keeper' },
        { id: 'task-spine', title: 'Leave 12 mm for the spine', priority: 'high', purpose: 'Finish The Lantern Keeper' },
        { id: 'task-stall-answer', title: 'Tell Marcus about stall 14', priority: 'medium', purpose: 'Market stall, December 19' },
      ]
    }
    return b
  }
})();
`

/** A brief asked for takes a minute or two: it is on its way until the lesson
 *  says `window.__jlBriefReady()`. It then has the sections as they were
 *  saved, in that order, and the part asked for in words. */
const MAKING = {
  run_routine: `async (args, was) => {
    if (!String(args.id).startsWith('ro-brief')) return was()
    const wait = { id: 'run-wait', routineId: args.id, routineName: 'Morning brief', startedAt: new Date().toISOString(), finishedAt: null, outcome: 'running', reason: '', summary: '', seen: true, steps: 0, brief: null }
    window.__jlWait = wait
    window.__jlBriefReady = async () => {
      const made = await was()
      made.seen = true
      made.brief.digest.madeAt = made.startedAt
      const order = made.brief.digest.sections
      made.brief.parts.sort((a, b) => order.indexOf(a.section) - order.indexOf(b.section))
      made.brief.parts.push(${S(YEAR_AGO)})
      window.__jlMade = made
    }
    return wait
  }`,
  get_run: `async (args, was) => (args.id === 'run-wait' ? (window.__jlMade ?? window.__jlWait) : was())`,
}

const PHONE = { id: 'phone-app', label: 'Phone', added: '2026-10-12T09:00:00Z', lastOk: '2026-12-07T07:00:00Z', kind: 'app', reachable: true, relayed: false, newPass: false, preview: 'careful' }
const PHONES = { list_push_phones: `async () => (${S({ phones: [PHONE], this: null })})` }

/** Monday morning, on the computer. */
export const MORNING = {
  section: 'overview',
  wait: 5000,
  // The calendar at its widest, so that what is on it can be read.
  init: `try { localStorage.setItem('jatayu.calendar.rail.folded', 'on') } catch {}`,
  append: { 'mock-brief.ts': BRIEF },
  answers: { ...MAKING, ...PHONES },
}

/** The evening brief on, and what was changed in the morning kept. */
const NIGHT = `
;(() => {
  const at = new Date(day(0) + 'T20:00:00')
  runs.push({ ...mockBriefRun('run-brief-evening', 'ro-brief-evening', mockBrief('evening', at), at), seen: true })
  runs.sort((a, b) => b.startedAt.localeCompare(a.startedAt))
  routines.push({ ...mockBriefRoutine('ro-brief-evening', 'evening'), enabled: true, lastRunAt: at.toISOString() })
  const own = routines.find((r) => r.id === 'ro-brief')
  if (own) own.instructions = ${S(ASKED)}
  for (const t of tasks) if (['task-title', 'task-spine', 'task-stall-answer'].includes(t.id)) { t.status = 'done'; t.completedAt = at.toISOString() }
})();
`

/** Every suggestion answered by then. */
const ANSWERED = 'proposals.length = 0;'
const CONFIRMED = `;for (const m of memories) if (m.origin === 'inferred') m.origin = 'confirmed';`

/** Monday evening, five past eight. */
export const EVENING_AT = {
  section: 'overview',
  now: '2026-12-07T20:05:00Z',
  append: { 'mock-brief.ts': BRIEF, 'mock-db.ts': NIGHT + CONFIRMED, 'mock-proposals.ts': ANSWERED },
  answers: PHONES,
}

/** What is said when the call is picked up (service/src/delivery.rs `spoken`),
 *  with the line that was asked for on Monday. */
const CALL = `
;(() => {
  const at = new Date().toISOString()
  conversations.unshift({ id: 'c-call', title: 'Morning brief', createdAt: at, updatedAt: at })
  agentMessages.push({ id: 'm-call', conversationId: 'c-call', role: 'assistant', toolCalls: [], toolCallId: null, failed: false, createdAt: at,
    content: 'This is your Morning brief.\\n\\nGood morning, Sam. It’s a holiday. Spread 16 this morning, and life drawing at half past five. Sofia needs the license terms signed before Friday. It should stay dry all day.\\n\\nA year ago today, you wrote: “Rain. Drew lanterns until the pen ran dry.”\\n\\nAsk me anything about it, or say goodbye to hang up.' })
})();
`

/** Tuesday, a minute past eight, on the phone. */
export const TUESDAY = {
  kind: 'phone',
  section: 'overview',
  now: '2026-12-08T08:01:00Z',
  append: { 'mock-brief.ts': BRIEF, 'mock-db.ts': CONFIRMED, 'mock-proposals.ts': ANSWERED, 'mock-assistant.ts': CALL },
  answers: { answer_call: `async () => ({ conversation: 'c-call' })` },
}

/** Ring the phone, as the computer does (`onRing`). */
export const ring = async () => {
  const { voice } = await window.__jl.mod('/src/lib/voice/voice.svelte.ts')
  // There is no microphone here: Answer shows the call as already talking.
  voice.start = async () => {
    voice.adopt('c-call')
    voice.state = 'speaking'
  }
  const { calls } = await window.__jl.mod('/src/lib/phone/calls.svelte.ts')
  calls.ringing = { id: 'call-1', title: 'Morning brief', conversation: 'c-call', ringing: true }
  // Answer takes the focus, and a finger draws no ring round it.
  await new Promise((r) => setTimeout(r, 250))
  document.activeElement?.blur()
}

/** The switch for the tray is drawn where there is a shell; the demo has none. */
export const withTray = async () => {
  const { tray } = await window.__jl.mod('/src/lib/shell/tray.svelte.ts')
  Object.defineProperty(tray, 'supported', { get: () => true })
  tray.showing = true
}

// The app never marks an organizer here (`person_of` in card.rs).
const yuki = { name: 'Yuki Tanaka', email: 'yuki.tanaka@example.com', status: 'accepted', organizer: false, you: false }

/** The card a minute before the call: PanelCard's JSON, as
 *  crates/jatayu-app/src/offers/card.rs lays it out. */
export const callCard = (done = false) => ({
  id: 'event:ev-call-yuki',
  owner: 'meeting',
  kind: 'meeting',
  tone: 'neutral',
  kicker: 'Meeting · in 1 min',
  title: 'Call with Yuki',
  meter: false,
  busy: false,
  blocks: [
    { type: 'event', title: 'Call with Yuki', when: '16:00–16:30', date: 'Today', calendar: 'Studio', people: [yuki] },
    { type: 'people', heading: 'Who’s coming', folded: false, people: [{ ...yuki, detail: 'Book designer at Tidewick Press. Keeps the schedule for The Lantern Keeper.' }] },
    { type: 'text', text: 'Confirm the dates for chapter five.', folded: false },
    { type: 'list', heading: 'To raise', folded: false, items: [{ text: 'Ask if spread 18 can go without words', detail: 'with Yuki Tanaka', check: { action: 'done:task-words', done } }] },
    { type: 'list', heading: 'Worth covering', folded: false, items: [{ text: 'You said chapter five starts next week. Yuki says there’s no rush before the holidays.' }] },
    { type: 'list', heading: 'Context', folded: true, items: [{ text: 'Chapter four is sketched.' }] },
  ],
  actions: [
    { id: 'take', label: 'Start recording', primary: true, danger: false, icon: 'mic' },
    { id: 'notNow', label: 'Not now', primary: false, danger: false, icon: 'close' },
  ],
})

/** What Sam is at when the card comes. */
export const NOTES = `<h1>Chapter five</h1>
<p><b>Spread 17.</b> The harbor before dawn. Every boat has its lamp lit but one.</p>
<p><b>Spread 18.</b> The girl on the quay, seen from behind, the lantern at her feet. No words?</p>
<p><b>Spread 19.</b> She rows out. The page is all water, and one warm light.</p>
<p><b>Spread 20.</b> The lamp at the end of the pier goes on by itself.</p>`

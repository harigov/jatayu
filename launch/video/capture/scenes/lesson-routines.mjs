// What the lesson on routines (lessons/routines.mjs) stages of its own, over
// Sam's life in capture/sam/: a week in which only the morning brief runs by
// itself, the two routines made in the lesson, and what they find
// (`window.__ro`). Everything on screen is the app's own.

const S = JSON.stringify

/** The first one, as Jatayu writes it from the sentence said in the chat. */
export const FRIDAY = {
  id: 'ro-finished',
  name: 'What I finished',
  at: '16:00',
  days: ['fri'],
  instructions: 'Look back over the last seven days. List what got finished, and what was due and didn’t get done. Put it in a note.',
}
/** The second, written by hand. */
export const UNPAID = {
  name: 'Unpaid invoices',
  words: 'Find invoices I sent that are past due. Ask me how the reminder should sound, then draft it.',
}

const TITLE = 'What I finished, November 30 to December 6'
const DONE = ['Inked spreads 14 and 15', 'Sent Petra covers A, B and C', 'Asked Rita for paper samples', 'Picked a date for the stall', 'Ran 8 km on Saturday']
const ERRANDS = ['Bought a bulb for the hall', 'Took the coat to the cleaner']
const SLIPPED = 'Asking Nadia about invoice 0142. It was due on December 1, and it’s still not paid.'

const REMINDER = ['Hi Nadia,', 'I hope the maps are treating you well. A small reminder that invoice 0142 was due on December 1. If it’s already on its way, thank you, and forget I wrote.', 'Sam']

/** `mock-routines.ts`: only the morning brief, until the lesson adds more. */
const ROUTINES = `
;(() => {
  for (let i = routines.length - 1; i >= 0; i--) if (routines[i].id !== 'ro-brief') routines.splice(i, 1)
  for (let i = runs.length - 1; i >= 0; i--) if (runs[i].routineId !== 'ro-brief') runs.splice(i, 1)
  Object.assign((window.__ro ??= {}), { routines, runs })
})();
`
const CHATS = `
;(() => { Object.assign((window.__ro ??= {}), { conversations, agentMessages }) })();
`
const NOTES = `
;(() => {
  // Web access is on, so a new chat has nothing to say about it.
  Object.assign(agentSettings, { web: true })
  Object.assign((window.__ro ??= {}), { notes })
})();
`
const MAIL = `
;(() => { Object.assign((window.__ro ??= {}), { drafts, seed }) })();
`
/** Nobody is asking for anything else. */
const QUIET = `
;(() => {
  const all = seed
  seed = function () {
    const s = all()
    s.log = s.log.filter((n) => !['notice-job', 'notice-stall'].includes(n.id))
    return s
  }
})();
`

const PHONE = { id: 'phone-app', label: 'Phone', added: '2026-10-12T09:00:00Z', lastOk: '2026-12-07T07:00:00Z', kind: 'app', reachable: true, relayed: false, newPass: false, preview: 'careful' }
const ANSWERS = {
  poll_auto_lock: 'async () => false',
  list_push_phones: `async () => (${S({ phones: [PHONE], this: null })})`,
  confirm_tool_call: 'async () => true',
  // A run takes a minute or two: it is on its way until the lesson says it
  // is done (window.__ro.finish).
  run_routine: `async (args) => {
    const r = window.__ro.routines.find((x) => x.id === args.id)
    const run = { id: 'run-first', routineId: r.id, routineName: r.name, startedAt: new Date().toISOString(), finishedAt: null, outcome: 'running', reason: '', summary: '', seen: true, steps: 0 }
    window.__ro.runs.unshift(run)
    return run
  }`,
}

/** Monday morning, on the computer. */
export const MORNING = {
  section: 'assistant',
  wait: 3500,
  append: { 'mock-routines.ts': ROUTINES, 'mock-assistant.ts': CHATS, 'mock-db.ts': NOTES, 'mock-mail.ts': MAIL, 'mock-notices.ts': QUIET },
  answers: ANSWERS,
}

/** Put the lesson's own hands in the page: called once a surface is open. */
export const hands = (d) => {
  const mod = (p) => window.__jl.mod('/src/lib/' + p + '.svelte.ts')
  const text = (t) => ({ type: 'text', text: t })
  const p = (t) => ({ type: 'paragraph', content: [text(t)] })
  const h = (t) => ({ type: 'heading', attrs: { level: 2 }, content: [text(t)] })
  const list = (items) => ({ type: 'bulletList', content: items.map((t) => ({ type: 'listItem', content: [p(t)] })) })
  const now = () => new Date().toISOString()
  const body = (done) => ({ type: 'doc', content: [h('Finished'), list(done), h('Slipped'), list([d.SLIPPED])] })
  Object.assign((window.__ro ??= {}), {
    async ready() {
      const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
      app.status = { ...app.status, autoLockSeconds: 0 }
      const { agent } = await mod('assistant/agent')
      await agent.load()
      await (await mod('assistant/assistant')).assistant.start()
      await agent.startThread()
    },
    async refresh() {
      await (await mod('assistant/assistant')).assistant.refresh()
    },
    /** The routine Jatayu makes from the sentence in the chat. */
    async make() {
      const f = d.FRIDAY
      this.routines.push({ id: f.id, name: f.name, instructions: f.instructions, trigger: { type: 'schedule', at: f.at, days: f.days }, graceMinutes: 60, enabled: true, delivery: { ask: false }, createdAt: now(), updatedAt: now() })
      await this.refresh()
    },
    /** The run is done: its note written, and each step kept. */
    async finish() {
      const id = 'c-run-first'
      this.conversations.push({ id, title: d.FRIDAY.name, createdAt: now(), updatedAt: now() })
      let n = 0
      const add = (role, content, more = {}) => this.agentMessages.push({ id: 'm-ro-' + ++n, conversationId: id, role, content, toolCalls: [], toolCallId: null, failed: false, createdAt: now(), ...more })
      const step = (name, args, result) => {
        const callId = 'call-ro-' + n
        add('assistant', '', { toolCalls: [{ id: callId, name, arguments: args }] })
        add('tool', result, { toolCallId: callId })
      }
      add('user', d.FRIDAY.instructions)
      step('list_tasks', { status: 'done' }, '7 results')
      step('list_events', {}, '9 results')
      step('search_mail', { query: 'invoice 0142' }, '1 result')
      step('create_note', { title: d.TITLE }, 'created note ' + d.TITLE)
      add('assistant', 'It’s in your notes: **' + d.TITLE + '**.\n\nSeven things got finished. One slipped: asking Nadia about invoice 0142.')
      this.notes.push({ id: 'n-finished', title: d.TITLE, body: body([...d.DONE, ...d.ERRANDS]), tags: [], pinned: false, attachments: [], origin: 'assistant', purpose: null, createdAt: now(), updatedAt: now() })
      Object.assign(this.runs.find((r) => r.id === 'run-first'), { finishedAt: now(), outcome: 'done', conversationId: id, steps: 4, summary: 'Seven things got finished. One slipped: asking Nadia about invoice 0142.' })
      // The card goes on saying “not run yet”: a run asked for with Run now
      // has no slot, and only a slot is stamped (scheduler/run.rs, `resume`).
      await this.refresh()
    },
    /** What was said under the run, done. */
    async lighter() {
      this.routines.find((r) => r.id === d.FRIDAY.id).instructions = d.CHANGED
      Object.assign(this.notes.find((n) => n.id === 'n-finished'), { body: body(d.DONE), updatedAt: now() })
      await (await mod('notes/notes')).notes.refresh()
    },
    /** The reminder the routine drafts, once it knows how it should sound. */
    reminder() {
      const to = this.seed.messages.get('msg-invoice-1')
      const quote = '<p>On November 29, Sam Weatherby wrote:</p><blockquote type="cite">' + (this.seed.bodies.get('msg-invoice-1') ?? '') + '</blockquote>'
      this.drafts.push({
        id: 'draft-reminder', accountId: to.accountId, identity: 'sam@studio.weatherby.example.com', inReplyTo: to.id, to: to.to, cc: [], bcc: [],
        subject: 'Re: ' + to.subject, bodyHtml: d.REMINDER.map((t) => '<p>' + t + '</p>').join('\n') + quote, attachments: [],
        origin: { type: 'routine', run: 'run-monday' }, state: { type: 'editing' }, createdAt: now(), updatedAt: now(),
      })
    },
  })
}
export const CHANGED = FRIDAY.instructions + ' Leave out the errands.'
/** What the card asks before the routine is changed: the run read mail, so
 *  the service shows the whole of what would be saved (agent/gate.rs,
 *  `keep_subject`). */
export const KEEP = { name: 'update_routine', kind: 'keep', canPark: true, subject: 'a change to a routine that runs on its own\ninstructions: ' + CHANGED }
export const HANDS = { FRIDAY, CHANGED, TITLE, DONE, ERRANDS, SLIPPED, REMINDER }

/** One minute past nine, on the phone: the question, just in. */
const ASKED = `
;(() => {
  const all = seed
  seed = function () {
    const s = all()
    const at = new Date(Date.now() - 20_000).toISOString()
    s.log = [{
      id: 'notice-reminder', source: 'questions', about: 'Unpaid invoices', title: 'Unpaid invoices',
      text: 'Nadia’s invoice 0142 is 6 days late. How should the reminder sound?', urgency: 'high',
      answers: [{ label: 'Friendly', value: 'Friendly' }, { label: 'Firm', value: 'Firm' }, { label: 'Don’t send one', value: 'Don’t send one' }],
      reply: { type: 'ask', id: 'ask-1', words: true }, key: 'question:ask-1', state: 'open', createdAt: at, updatedAt: at,
      deliveries: [{ channel: 'push', at, ok: true }], seen: false,
    }]
    return s
  }
})();
`
export const NINE = {
  kind: 'phone',
  // A small phone: its words are larger in the picture.
  viewport: { width: 360, height: 640 },
  section: 'overview',
  now: '2026-12-07T09:01:00Z',
  append: { 'mock-notices.ts': ASKED },
  answers: {
    poll_auto_lock: 'async () => false',
    // What the service says of a question a routine asked (`answer_notice`).
    answer_notice: `async (args, was) => (await was(), 'Passed on to what asked.')`,
  },
}

/** What a routine that sums up the Feed comes back with. */
const FIVE = [
  '**The Harbour Review:** a ferry that waits for the tide',
  '**The Workbench Review:** two inks can carry a whole picture',
  '**Maker Weekly:** price a print so the second one pays',
  '**The Morning Sketch:** draw a hand from what it holds',
  '**The Short List:** why old maps are wrong on purpose',
]
/** A week later: four routines, and what they did. */
const WEEK = `
;(() => {
  const make = (id, name, at, days, instructions, last) => ({ id, name, instructions, trigger: { type: 'schedule', at, days }, graceMinutes: 60, enabled: true, delivery: { ask: false }, createdAt: '2026-12-07T08:40:00Z', updatedAt: '2026-12-07T08:40:00Z', lastRunAt: last })
  const phone = { phone: true, ask: true, call: false }
  for (let i = routines.length - 1; i >= 0; i--) if (routines[i].id !== 'ro-brief') routines.splice(i, 1)
  routines.push(
    { ...make('ro-unpaid', ${S(UNPAID.name)}, '09:00', ['mon'], ${S(UNPAID.words)}, '2026-12-14T09:00:00Z'), delivery: phone },
    make('ro-ahead', 'The week ahead', '18:00', ['sun'], 'Look at my calendar and what’s due next week. Tell me what to get ready, and which day is too full.', '2026-12-13T18:00:00Z'),
    make('ro-feed', 'New in my Feed', '08:00', ['mon', 'tue', 'wed', 'thu', 'fri'], 'Sum up the new issues of what I follow, in five lines. Skip the ads.', '2026-12-14T08:00:00Z'),
    make(${S(FRIDAY.id)}, ${S(FRIDAY.name)}, '16:00', ['fri'], ${S(CHANGED)}, '2026-12-11T16:00:00Z'),
  )
  runs.length = 0
  const told = [{ to: 'phone', ok: true, detail: 'a notification on your phone' }]
  const run = (id, routineId, routineName, at, more) => ({ id, routineId, routineName, slot: at, startedAt: at, finishedAt: at, outcome: 'done', reason: '', summary: '', seen: true, steps: 0, ...more })
  runs.push(
    run('w1', 'ro-unpaid', ${S(UNPAID.name)}, '2026-12-14T09:00:00Z', { summary: 'Nothing to chase. **Nadia paid on Thursday**, and thanked you for the note.', conversationId: 'c-w1', steps: 3, delivered: told }),
    run('w2', 'ro-feed', 'New in my Feed', '2026-12-14T08:00:00Z', { summary: ${S(FIVE.map((l) => `- ${l}`).join('\n'))}, conversationId: 'c-w2', steps: 2 }),
    run('w3', 'ro-ahead', 'The week ahead', '2026-12-13T18:00:00Z', { summary: 'The stall is on **Saturday**. Print the 40 cards by Tuesday, and ask Harold for the folding table.\\n\\n**Thursday is too full.** Move one of its two calls.', conversationId: 'c-w3', steps: 5 }),
    run('w4', ${S(FRIDAY.id)}, ${S(FRIDAY.name)}, '2026-12-11T16:00:00Z', { summary: 'Your note is ready. Eight things got finished, the cover first. Nothing slipped.', conversationId: 'c-w4', steps: 4 }),
    run('w5', 'ro-feed', 'New in my Feed', '2026-12-11T10:04:00Z', { outcome: 'skipped', reason: 'its 08:00 was 2 hours ago, past the 60 minutes it allows' }),
    run('w6', 'ro-unpaid', ${S(UNPAID.name)}, '2026-12-07T09:00:00Z', { summary: 'Drafted a friendly reminder to Nadia about invoice 0142. It’s ready for you to send.', conversationId: 'c-w6', steps: 4, delivered: told }),
    run('w7', ${S(FRIDAY.id)}, ${S(FRIDAY.name)}, '2026-12-07T08:21:00Z', { summary: 'Your note is ready. One thing slipped: asking Nadia about invoice 0142.', conversationId: 'c-w7', steps: 4 }),
  )
})();
`
export const NEXT_WEEK = {
  section: 'assistant',
  now: '2026-12-14T09:12:00Z',
  wait: 3500,
  append: { 'mock-routines.ts': WEEK, 'mock-notices.ts': QUIET, 'mock-jobs.ts': `;(() => { const init = mockJobsInit; mockJobsInit = function (lend) { init(lend); jobs.length = 0 } })();` },
  answers: { poll_auto_lock: 'async () => false', list_push_phones: ANSWERS.list_push_phones },
}

/** The switch for the tray is drawn where there is a shell; the demo has none. */
export const withTray = async () => {
  const { tray } = await window.__jl.mod('/src/lib/shell/tray.svelte.ts')
  Object.defineProperty(tray, 'supported', { get: () => true })
  tray.showing = true
}

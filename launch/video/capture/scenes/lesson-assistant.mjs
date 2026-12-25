// The staging of lesson "assistant": Sam's week with the research and the
// watch not asked for yet, and the few things that happen in it when the
// lesson says so (`window.__as`): the event moves, the printer is found, the
// stall map goes up, the night changes two things.

import { openDesk } from '../desk.mjs'

const QUESTION = 'A printer for 40 cards'
const WATCHED = 'the market’s stall map'
const FOUND = 'Oficina Mendes suits you best: 40 cards for **34 euros**, ready in three working days, with a proof you can see on Friday.'
const TOLD = 'The map is up. Stall 14 is the corner by the café, second from the main gate. I’ve stopped watching.'

export const cards = {
  question: QUESTION,
  watching: WATCHED,
  ready: 'The market is **Saturday the 19th**, stall 14. What’s left:\n\n- **Tonight:** Marcus needs your yes\n- **Thursday:** see Harold, borrow his table\n- **By the 15th:** print 40 cards\n\nThe price list was missing a time, so I set aside **tomorrow at 10**.',
  // The real card's first line ends with a fingerprint of the draft as well.
  send: {
    name: 'send_draft', kind: 'outward', canPark: true,
    subject: 'to Marcus Webb <marcus@riversidemarket.example.com> — Re: Can you confirm the market stall by tonight?\n\nHi Marcus,\n\nYes please, I’ll take stall 14 on Saturday the 19th. What time can I set up in the morning?\n\nSam',
  },
  type: {
    name: 'browser_type', kind: 'type', canPark: false,
    subject: '“Weatherby Prints” into the field “Name on your sign” on riversidemarket.example.com',
  },
}

const NOTE = [
  ['p', 'Oficina Mendes. It isn’t the cheapest, but it’s the fastest, and you can see a proof at your print test on Friday.'],
  ['h', 'Side by side, for 40 cards'],
  ['table', [
    ['Printer', 'Price', 'Ready in', 'Proof'],
    ['Oficina Mendes', '34 euros', '3 working days', 'Yes, on paper'],
    ['Tipografia do Largo', '29 euros', '6 working days', 'No'],
    ['Cardwell Press', '41 euros', '8 working days', 'By email'],
  ]],
  ['h', 'Before you order'],
  ['ul', 'Order this week to have the cards by the 15th.', 'Send the file with 3 mm of bleed.'],
  ['h', 'Sources'],
  ['links', ['Oficina Mendes: card prices', 'https://oficinamendes.example.com/cards'], ['Tipografia do Largo: price list', 'https://tipografiadolargo.example.com/prices'], ['Cardwell Press: postcards', 'https://cardwellpress.example.com/postcards']],
]

const db = `
;(() => {
  Object.assign(agentSettings, { web: true, browser: false, dreaming: false })
  Object.assign((window.__as ??= {}), { events, tasks, blocks, blockAt })
})()`

const night = `
;(() => {
  Object.assign((window.__as ??= {}), { setChanges: (list) => { changes = list } })
})()`

const notices = `
;(() => {
  const all = seed
  seed = function () {
    const s = all()
    s.log = s.log.filter((n) => n.id !== 'notice-job' && n.id !== 'notice-stall')
    return s
  }
})()`

// What it has understood of the week, once Marcus has his answer.
const picture = `
;(() => {
  const all = view
  view = function (on) {
    const v = all(on)
    v.picture.markdown = '## This week\\n- The cover is due Thursday at noon. The title sits higher, with 12 mm for the spine.\\n- Stall 14 at the winter market is yours, on Saturday the 19th.\\n\\n## Plan for today\\n- The price list at 10, then the cover.\\n- Life drawing at 5:30.'
    // Written in the night, with the two changes.
    const t = new Date()
    t.setHours(3, 12, 0, 0)
    v.picture.updatedAt = t.toISOString()
    return v
  }
})()`

const work = `
;((d) => {
  const init = mockJobsInit
  const gone = ['c-job-cards', 'c-job-1', 'c-job-watch']
  const said = []
  mockJobsInit = function (lend) {
    if (sink) return
    init({
      ...lend,
      putNote: () => {},
      putConversation: (c) => { if (!gone.includes(c.id)) lend.putConversation(c) },
      addMessage: (m) => { if (!gone.includes(m.conversationId)) lend.addMessage(m) },
    })
    sink = lend
    jobs.length = 0
    written.clear()
    delete window.__samResearch
  }
  const later = (minutes) => new Date(Date.now() + minutes * 60_000).toISOString()
  const mod = (p) => window.__jl.mod('/src/lib/' + p + '.svelte.ts')
  const chat = async () => (await mod('assistant/agent')).agent
  const redraw = async () => (await mod('calendar/calendar')).calendar.refresh()
  const cell = (type) => (text) => ({ type, content: [paragraph(text)] })
  const rich = ([kind, ...rest]) =>
    kind === 'h' ? heading(rest[0]) : kind === 'p' ? paragraph(rest[0]) : kind === 'ul' ? bullets(rest)
    : kind === 'table' ? { type: 'table', content: rest[0].map((row, i) => ({ type: 'tableRow', content: row.map(cell(i ? 'tableCell' : 'tableHeader')) })) }
    : sourceList(rest)
  const base = { reason: '', progress: '', steps: 0, outputs: [], summary: '', conversationId: null, answered: false, attempts: 1, seen: true }
  const day = (n) => { const t = new Date(); t.setDate(t.getDate() + n); return t }
  const at = (n, h, m = 0) => { const t = day(n); t.setHours(h, m, 0, 0); return t.toISOString() }
  const ymd = (iso) => { const t = new Date(iso); return t.getFullYear() + '-' + String(t.getMonth() + 1).padStart(2, '0') + '-' + String(t.getDate()).padStart(2, '0') }

  Object.assign((window.__as ??= {}), {
    /** An empty chat, the rail closed, the bird already fetched. */
    async ready() {
      // Nothing locks however far the clock is moved.
      const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
      app.status = { ...app.status, autoLockSeconds: 0 }
      const a = await chat()
      await a.load()
      await (await mod('assistant/jobs')).jobs.start()
      await a.startThread()
    },
    /** What reads the clock once a minute reads it now. */
    async clock() {
      await (await mod('shell/glance')).glance.refresh()
      await (await mod('assistant/assistant-day')).assistantDay.refresh()
    },
    async shut() {
      const a = await chat()
      if (a.open) await a.toggle()
    },
    /** The next chat is a new one. Once a chat has read mail or a page,
     *  Jatayu asks before it starts research or a watch in it, or clicks on
     *  a site; an invitation or a mail on screen counts as well. So each of
     *  those is asked for in a chat of its own, over a task list or a note. */
    async fresh() {
      await (await chat()).startThread()
    },
    /** A new chat beside the packing list. */
    async open() {
      ;(await mod('ui/panels')).panels.closeSettings()
      await (await window.__jl.mod('/src/lib/state.svelte.ts')).app.goTo('notes')
      await (await mod('notes/notes')).notes.openNote('note-packing')
      await window.__as.fresh()
      const a = await chat()
      if (!a.open) await a.toggle()
    },
    /** The chat as wide as somebody who dragged its edge would have it. It
     *  reads its width when it opens. */
    async widen(px) {
      localStorage.setItem('jatayu:assistant-width', String(px))
      const a = await chat()
      await a.toggle()
      await new Promise((r) => setTimeout(r, 400))
      await a.toggle()
    },
    async fold() {
      ;(await mod('calendar/calendar')).calendar.setRailFolded(true)
    },
    async move() {
      const e = window.__as.events.find((x) => x.id === 'ev-focus-16')
      Object.assign(e, { start: at(3, 14), end: at(3, 17), localDate: ymd(at(3, 14)), endDate: ymd(at(3, 14)) })
      await redraw()
    },
    async ink() {
      window.__as.tasks.find((x) => x.id === 'task-ink16').dueDate = ymd(at(3, 12))
      await redraw()
    },
    async plan() {
      window.__as.blocks.push({ ...window.__as.blockAt('b-prices', 'task-prices', -1, 10, 45, 'planned'), title: 'Write the price list' })
      await redraw()
    },
    async answered() {
      Object.assign(window.__as.tasks.find((x) => x.id === 'task-stall-answer'), { status: 'done', completedAt: later(0) })
      emit('task', 'updated', 'task-stall-answer')
      await redraw()
    },
    /** The chat at its newest line. */
    async end() {
      const box = [...document.querySelectorAll('.thread *')].find((el) => el.scrollHeight > el.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(el).overflowY))
      if (box) box.scrollTop = box.scrollHeight
      await new Promise((r) => setTimeout(r, 200))
    },
    async research() {
      jobs.push({ ...base, id: 'job-1', kind: { type: 'research', question: d.QUESTION, brief: '' }, askedIn: (await chat()).conversationId, conversationId: 'c-reading', status: 'running', progress: 'Reading oficinamendes.example.com', steps: 3, createdAt: later(0), startedAt: later(0), finishedAt: null })
      emit('job', 'created', 'job-1')
    },
    step([progress, steps]) {
      Object.assign(jobs[0], { progress, steps })
      emit('job', 'updated', 'job-1')
    },
    /** What was asked for and what came of it, kept as the chat keeps it:
     *  the call, its result, and what was said after. */
    keep([name, args, result]) {
      const list = window.__as.messages
      const i = list.length - 1
      const id = 'call-kept-' + name
      list[i].toolCalls = [{ id, name, arguments: args }]
      list.push(message(list[i].conversationId, 'tool', result, { toolCallId: id }))
    },
    async found() {
      const a = await chat()
      const done = later(-2)
      const note = { id: 'n-cards', title: 'A printer for the 40 cards', body: { type: 'doc', content: d.NOTE.map(rich) }, tags: ['research'], pinned: false, attachments: [], origin: 'assistant', createdAt: done, updatedAt: done }
      save(note)
      emit('note', 'created', note.id)
      Object.assign(jobs[0], { status: 'done', progress: '', steps: 14, outputs: [{ type: 'note', noteId: note.id }], summary: d.FOUND, finishedAt: done, answered: true })
      emit('job', 'updated', 'job-1')
      // The application's own line, as jobs/answer.rs writes it.
      sink.addMessage(message(a.conversationId, 'system', 'Research finished: «' + d.QUESTION + '». The write-up is in the note «' + note.title + '» (note 0b5e6f0a-7c41-4d5e-9a43-52c1f2a7d9e8). Read it and answer the question they asked.', { createdAt: done }))
      sink.addMessage(message(a.conversationId, 'assistant', d.FOUND, { createdAt: done }))
      await a.openThread(a.conversationId)
    },
    async watch() {
      jobs.push({ ...base, id: 'job-2', kind: { type: 'watch', what: d.WATCHED, probe: { type: 'assistant', how: 'Look at the market’s page for the map of the stalls.' } }, askedIn: (await chat()).conversationId, conversationId: 'c-looks', status: 'waiting', createdAt: later(0), startedAt: later(0), finishedAt: null, updates: [],
        rules: { notifyWhen: 'when the map is up', act: '', everyMinutes: 15, until: at(4, 18), callMe: false },
        wakeAt: later(15), observed: { fingerprint: 'e1', last: 'No map yet.', checkedAt: later(0), checks: 1, failures: 0, trouble: '' } })
      emit('job', 'created', 'job-2')
    },
    async told() {
      const a = await chat()
      const done = later(-3)
      Object.assign(jobs[1], { status: 'done', answered: true, finishedAt: done, wakeAt: null, updates: [{ at: done, text: d.TOLD, delivered: true, sentTo: ['thread', 'notification'] }] })
      jobs[1].observed.checks = 16
      emit('job', 'updated', 'job-2')
      sink.addMessage(message(a.conversationId, 'system', 'Watch: ' + d.WATCHED + ': ' + d.TOLD, { createdAt: done }))
      await a.openThread(a.conversationId)
      await window.__as.end()
    },
    /** Whose model answers is nobody's to say in a film. */
    nameless() {
      for (const el of document.querySelectorAll('main *, .settings *')) if (!el.children.length && / at (OpenAI|Anthropic|Google)/.test(el.textContent)) el.style.visibility = 'hidden'
    },
    /** What the nightly review did, at ten past three the next morning. */
    overnight() {
      const c = (id, tool, summary, why, m) => ({ id, at: at(0, 3, m), runId: null, tool, area: 'schedule', summary, why, before: [], after: [], undoneAt: null })
      window.__as.setChanges([
        c('chg-table', 'update_task', 'Moved “Borrow a folding table from Harold” from Thursday 17 December to Thursday 10 December', 'You see Harold at the boat club dinner on Thursday.', 12),
        c('chg-planters', 'update_task', 'Set “Order two planters” due Saturday 12 December', 'It had no date, and Saturday afternoon is free.', 10),
      ])
      emit('task', 'updated', 'task-table')
    },
  })
})(${JSON.stringify({ QUESTION, WATCHED, FOUND, TOLD, NOTE })})`

export const staging = {
  answers: { poll_auto_lock: 'async () => false', confirm_tool_call: 'async () => true' },
  // The month and the calendars folded away, so the week has the room.
  init: `try { localStorage.setItem('jatayu.sidebar.folded', '["calendar"]'); localStorage.setItem('jatayu.calendar.rail.folded', 'on') } catch {}`,
  append: {
    'mock-db.ts': db,
    'mock-jobs.ts': work,
    'mock-notices.ts': notices,
    'mock-memory-topics.ts': night,
    'mock-assistant-day.ts': picture,
    'mock.ts': ';Object.assign((window.__as ??= {}), { messages: agentMessages });',
  },
}

/** Somebody else's app, and the notification over it: on Linux and Windows
 *  and a Mac alike it is the system's own, and it says who and what. */
export async function deskWithNotice() {
  const d = await openDesk({ now: '2026-12-07T12:30:00Z' })
  await d.win('prices', {
    title: 'Price list', x: 500, y: 136, w: 700, h: 600,
    html: '<h1>Weatherby Prints</h1><p>Riverside winter market, December 19</p><p>Small print: 15 euros</p><p>Large print: 35 euros</p><p>Card: 3 euros</p><p class="caret">Four cards: </p>',
  })
  d.notice = () => d.page.evaluate((title) => {
    const n = document.createElement('div')
    n.style.cssText = 'position:absolute;right:20px;top:44px;width:372px;padding:14px 16px;border-radius:16px;background:rgba(255,255,255,.97);box-shadow:0 18px 44px -12px rgba(40,34,24,.4),0 0 0 1px rgba(40,34,24,.08);display:flex;gap:13px;align-items:center;z-index:4000'
    n.innerHTML = '<img src="/icon-192.png" style="width:40px;height:40px;border-radius:10px"><div><div style="font-size:12.5px;color:#7a746b">Jatayu · now</div><div class="t" style="font-size:15.5px;font-weight:600"></div></div>'
    n.querySelector('.t').textContent = title
    document.body.append(n)
    return new Promise((r) => setTimeout(r, 400))
  }, 'Watch: ' + WATCHED)
  return d
}

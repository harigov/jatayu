// The staging of lesson "goals": Sam's running goal as it was left in January,
// with nothing under it, and how it stands on the four days the lesson visits.
// One piece of code for every day: it looks at the page's clock.
//
//   Friday, December 11     the goal is empty; the lesson gives it a target and a plan
//   Thursday, December 17   Wednesday's run was missed, and moved in the night
//   Monday, December 21     four nights of magnesium: too early to say
//   Friday, January 8       three weeks of it: an answer
//
// What the lesson does to the goal itself (the plan being written, a minute
// logged) is in `window.__go`.

export const DAYS = {
  start: '2026-12-11T08:20:00Z',
  missed: '2026-12-17T08:20:00Z',
  early: '2026-12-21T08:20:00Z',
  answer: '2027-01-08T08:20:00Z',
}

const PLAN = {
  prose:
    'Three runs a week: Monday and Wednesday at 6:30 in the evening, and a longer one at the weekend.\n\n' +
    'The long run grows by 1 km a month: 8 km now, 10 km by mid-February.',
  guardrails: 'Three runs a week. Stop if the left knee hurts.',
}

/** [id, day, time, minutes, title, item, target] */
const SESSIONS = [
  ['go-long-12', '2026-12-12', '10:00', 55, 'Long run', '8 km, slow'],
  ['go-easy-14', '2026-12-14', '18:30', 35, 'Easy run', '5 km, easy'],
  ['go-easy-16', '2026-12-16', '18:30', 35, 'Easy run', '5 km, easy'],
  ['go-long-20', '2026-12-20', '10:00', 55, 'Long run', '8 km, slow'],
  ['go-easy-21', '2026-12-21', '18:30', 35, 'Easy run', '5 km, easy'],
]

/** How Sam slept, out of ten, each morning from December 1: the fourteen days
 *  before the magnesium, and the twenty-two with it. The morning of the 17th,
 *  before the first of it, is not rated, so four nights are four days. */
const SLEPT = [
  6, 5, // December 1 and 2
  5, 7, 4, 6, 6, 3, 7, 5, 6, 4, 7, 5, 6, 6, // 3 to 16: 5.5
  null, 6, 6, 4, 6, 7, 5, 6, 3, 7, 6, 5, 7, 6, 4, 6, 7, null, 6, 6, 5, 6, // 17 to January 7: 5.7, two of them not rated
  6,
]
/** The nights the magnesium was forgotten. */
const FORGOTTEN = ['2026-12-19', '2027-01-01']

const MAGNESIUM = {
  id: 'x5e2b8d31',
  question: 'Does magnesium help my sleep?',
  measures: ['t-slept'], deciding: 't-slept',
  exposure: { kind: 'medication', id: 'med-magnesium' },
  baseline: { kind: 'window', from: '2026-12-03', to: '2026-12-16' },
  created: '2026-12-17', started: '2026-12-17', checkBy: '2027-01-07',
  changes: [{ kind: 'medication', id: 'med-magnesium' }],
  status: 'running', verdict: null, decision: null,
}
const VERDICT = {
  outcome: 'didNot',
  text: 'Your nights went from 5.5 to 5.7 out of 10, which is no more than they move by themselves. You took it on 20 of 22 nights, so this was a fair try.',
  on: '2027-01-08',
}

const db = (d) => `
;(() => {
  const D = ${JSON.stringify(d)}
  const today = day(0)
  const from = (date) => today >= date
  const stampAt = (date, time) => new Date(date + 'T' + time + ':00').toISOString()

  // Dates stay where they are, whatever week the page is in.
  const by = { 'goal-lantern': '2027-01-29', 'goal-run': '2027-03-28' }
  for (const g of goals) if (by[g.id]) g.horizon = by[g.id]

  // The goal as it was left: what it is, and nothing else.
  const run = goals.find((g) => g.id === 'goal-run')
  Object.assign(run, { targets: [], plan: null, reviews: [], experiments: [], attention: 'nudge', createdAt: '2026-01-04T10:00:00Z', updatedAt: '2026-01-04T10:00:00Z' })
  const drop = (list, gone) => { for (let i = list.length - 1; i >= 0; i--) if (gone(list[i])) list.splice(i, 1) }
  drop(tasks, (t) => t.session?.goalId === 'goal-run' || t.purpose?.id === 'goal-run')
  drop(trackers, (t) => t.id === 't-run-km')
  for (const j of journals) j.shownTrackers = (j.shownTrackers ?? []).filter((id) => id !== 't-run-km')
  // The cover went to the printer on Thursday, so it is not in next week.
  if (from('2026-12-11')) {
    const late = (id) => { const t = tasks.find((t) => t.id === id); if (t && t.dueDate >= '2026-12-11') { t.status = 'done'; t.completedAt = '2026-12-10T11:40:00Z'; t.dueDate = '2026-12-10' } }
    late('task-export')
    late('task-send-cover')
    late('task-title')
    late('task-spine')
    drop(blocks, (b) => ['task-export', 'task-send-cover', 'task-title', 'task-spine'].includes(b.subject?.id) && b.localDate >= '2026-12-11')
  }
  // The runs in the calendar from here on are the ones the plan writes.
  drop(events, (e) => /run/i.test(e.title) && e.localDate >= '2026-12-11')

  // The one thing ever done for it, on the day it was set.
  tasks.push(seedTask({ id: 'go-first', title: 'Find a way round the river', status: 'done', purpose: { type: 'goal', id: 'goal-run' },
    createdAt: '2026-01-04T10:00:00Z', completedAt: '2026-01-04T16:00:00Z', updatedAt: '2026-01-04T16:00:00Z' }))

  // Sleep is rated by hand each morning, and the goal counts that.
  const sleep = goals.find((g) => g.id === 'goal-sleep')
  trackers.push(tracker('t-slept', 'How I slept', 'scale', 'moon', '#7c3aed', { scaleMax: 10, sortOrder: 20, purpose: { type: 'goal', id: 'goal-sleep' } }))
  sleep.targets = [{ metric: 't-slept', target: { min: 7, max: null, per: 'day', tally: 'value' } }]
  sleep.attention = 'nudge'
  // On time and sleeping badly: last week's review was of the other thing.
  sleep.reviews = []
  if (sleep.plan) sleep.plan.versions = sleep.plan.versions.map((v) => ({ ...v, on: '2026-11-23' }))
  // Screens away at eleven was tried before, and kept.
  sleep.experiments = sleep.experiments.map((x) => ({ ...x, created: '2026-11-23', started: '2026-11-23', checkBy: '2026-12-14',
    baseline: { kind: 'window', from: '2026-11-09', to: '2026-11-22' }, changes: [{ kind: 'planVersion', on: '2026-11-23' }],
    ...(from('2026-12-14') ? { status: 'concluded', decision: 'keep', verdict: { outcome: 'helped', on: '2026-12-14', text: 'You were asleep 20 minutes sooner on average, and kept it up on 16 nights of 21.' } } : {}) }))
  if (from('2026-12-18')) sleep.experiments.push({ ...D.MAGNESIUM, ...(from('2027-01-08') ? { status: 'concluded', verdict: D.VERDICT } : {}) })

  const session = ([id, date, time, minutes, title, target], done) => {
    tasks.push(seedTask({ id, title, origin: 'plan', pins: {}, dueDate: date, dueTime: time + ':00', estimateMinutes: minutes,
      session: { goalId: 'goal-run', items: [{ what: title, target }], activity: 'running' },
      createdAt: '2026-12-11T08:25:00Z', updatedAt: '2026-12-11T08:25:00Z',
      ...(done ? { status: 'done', completedAt: stampAt(date, '19:10') } : {}) }))
    const start = stampAt(date, time)
    blocks.push({ id: 'b-' + id, subject: { type: 'task', id }, title, start, end: new Date(Date.parse(start) + minutes * 60000).toISOString(), localDate: date,
      tz: Intl.DateTimeFormat().resolvedOptions().timeZone, allDay: false, kind: done ? 'actual' : 'planned', notes: '', tags: [],
      purpose: { type: 'goal', id: 'goal-run' }, createdAt: '2026-12-11T08:25:00Z', updatedAt: '2026-12-11T08:25:00Z' })
  }
  // Writing the plan plans no days: only its sessions do.
  const writePlan = (plannedThrough = null) => {
    // Saving a target puts a new goal in the place of the old one.
    const run = goals.find((g) => g.id === 'goal-run')
    run.plan = { prose: D.PLAN.prose, guardrails: D.PLAN.guardrails, facts: [], factLog: [], versions: [], plannedThrough }
    run.updatedAt = new Date().toISOString()
  }

  if (from('2026-12-12')) {
    const kept = { karma: null }
    trackers.push(tracker('t-runs', 'Running from Health', 'amount', 'run', '#0284c7', { sortOrder: 21, purpose: { type: 'goal', id: 'goal-run' }, source: { type: 'workouts', activity: 'running', measure: 'sessions' } }))
    trackers.push(tracker('t-stretch', 'Stretching', 'amount', 'target', '#0f766e', { unit: 'min', sortOrder: 22, purpose: { type: 'goal', id: 'goal-run' } }))
    run.targets = [
      { metric: 't-runs', target: { min: 3, max: null, per: 'week', tally: 'value' }, ...kept },
      { metric: 't-stretch', target: { min: 10, max: null, per: 'day', tally: 'value', tiny: 2 }, ...kept },
    ]
    run.attention = 'push'
    writePlan(from('2027-01-08') ? '2027-01-17' : '2026-12-21')
    // Wednesday's was missed, and moved to Thursday in the night.
    for (const s of D.SESSIONS) session(s[0] === 'go-easy-16' ? [s[0], '2026-12-17', ...s.slice(2)] : s, s[1] < today && s[0] !== 'go-easy-16')
    // By January the plan has gone on: the last run was on Wednesday.
    if (from('2027-01-08')) session(['go-easy-06', '2027-01-06', '18:30', 35, 'Easy run', '5 km, easy'], true)
    agentSettings.dreaming = true
  }

  const store = async (p) => window.__jl.mod('/src/lib/' + p + '.svelte.ts')
  const redraw = async () => {
    await (await store('goals/purpose')).purpose.load(true)
    await (await store('todo/todo')).todo.refresh()
    await (await store('goals/targets')).targets.refresh()
  }
  Object.assign((window.__go ??= {}), {
    async open(id, tab) {
      await (await window.__jl.mod('/src/components/goals/goalpage.svelte.ts')).openGoalPage(id, tab)
    },
    /** The list of goals again, with no goal open. */
    async list() { (await store('goals/purpose')).purpose.selected = null },
    async ready() {
      const { views } = await window.__jl.mod('/src/lib/views.svelte.ts')
      for (const k of ['calendar', 'assistant']) await views.ensure(k).catch(() => {})
      const { agent } = await store('assistant/agent')
      await agent.ensureLoaded()
      await agent.startThread()
    },
    async plan() { writePlan(); await redraw() },
    async sessions() {
      for (const s of D.SESSIONS) session(s)
      goals.find((g) => g.id === 'goal-run').plan.plannedThrough = '2026-12-21'
      await redraw()
    },
    /** The week the sessions are in, Monday first, with the chat put away. */
    async week() {
      const { agent } = await store('assistant/agent')
      if (agent.open) await agent.toggle()
      const { calendar } = await store('calendar/calendar')
      calendar.weekStart = 1
      calendar.setRailFolded(true)
      ;(await store('state')).app.goTo('calendar')
      calendar.goto('2026-12-14')
    },
    async tasks() { (await store('state')).app.goTo('todo') },
    async settings(...at) { (await store('ui/panels')).panels.openSettings(...at) },
    async closeSettings() { (await store('ui/panels')).panels.closeSettings() },
    async log(name, value) {
      const t = trackers.find((x) => x.name === name)
      window.__go.keep({ id: 'r-go-' + name, journalId: null, trackerId: t.id, entryId: null, localDate: today, at: new Date().toISOString(),
        tz: 'Europe/Lisbon', value, note: '', createdAt: new Date().toISOString(), updatedAt: new Date().toISOString() })
      await (await store('trackers/tracking')).tracking.refresh()
      await (await store('goals/targets')).targets.refresh()
      await (await store('goals/purpose')).purpose.refreshActivity()
    },
  })
})()`

/** Time for the cover was one of the suggestions; the cover is done. */
const ideas = `
;(() => {
  if (new Date().toISOString() < '2026-12-11') return
  const i = proposals.findIndex((p) => p.id === 'prop-export')
  if (i >= 0) proposals.splice(i, 1)
})()`

const tracking = (d) => `
;Object.assign((window.__go ??= {}), { keep: (r) => readings.push(r), readings: () => readings })
;queueMicrotask(() => queueMicrotask(() => {
  for (let i = readings.length - 1; i >= 0; i--) if (readings[i].trackerId === 't-run-km') readings.splice(i, 1)
  ;${JSON.stringify(d.SLEPT)}.forEach((value, i) => {
    const t = new Date(2026, 11, 1 + i, 7, 40)
    const date = t.getFullYear() + '-' + String(t.getMonth() + 1).padStart(2, '0') + '-' + String(t.getDate()).padStart(2, '0')
    if (value === null || t.getTime() > Date.now()) return
    readings.push({ id: 'r-slept-' + i, journalId: null, trackerId: 't-slept', entryId: null, localDate: date, at: t.toISOString(),
      tz: 'Europe/Lisbon', value, note: '', createdAt: t.toISOString(), updatedAt: t.toISOString() })
  })
}))`

/** The demo leaves readings out of what a goal was last touched by; the app
 *  counts them. */
const activity = `
;(() => {
  const plain = goalActivity
  goalActivity = (id) => {
    const out = plain(id)
    const mine = new Set(trackers.filter((t) => t.purpose?.type === 'goal' && t.purpose.id === id).map((t) => t.id))
    for (const r of window.__go?.readings?.() ?? []) {
      if (!mine.has(r.trackerId)) continue
      out.readings += 1
      if (!out.lastTouched || r.createdAt > out.lastTouched) out.lastTouched = r.createdAt
    }
    return out
  }
})()`

const health = (d) => `
;(() => {
  const meds0 = buildMedications
  buildMedications = () => {
    meds0()
    if (TODAY < '2026-12-17') return
    const stamp = '2026-12-17T08:10:00.000Z'
    medications.push({ ...medications[0], id: 'med-magnesium', name: 'Magnesium', strength: '200 mg', doseUnit: 'tablet', form: 'tablet',
      schedule: { type: 'daily', times: ['22:00:00'] }, rules: [], contents: { kcal: 0, proteinG: 0, carbsG: 0, fatG: 0, extra: { magnesium_mg: 200 } },
      started: '2026-12-17', history: [{ on: '2026-12-17', dose: 1, strength: '200 mg', note: '' }], conditionIds: [], prescriber: '', supply: null,
      notes: '', sortOrder: 1, createdAt: stamp, updatedAt: stamp })
  }
  const doses0 = buildDoses
  buildDoses = () => {
    doses0()
    const med = medications.find((m) => m.id === 'med-magnesium')
    if (med) for (const day of seedDays()) for (const due of dueTimes(med, day)) {
      if (due > NOW) continue
      const missed = ${JSON.stringify(FORGOTTEN)}.includes(day)
      const when = iso(due + (missed ? 0 : 5 * MIN))
      doses.push({ id: nextId('dose'), medicationId: med.id, scheduledAt: iso(due), at: when, status: missed ? 'missed' : 'taken', amount: null, origin: missed ? 'reminder' : 'manual', note: '', key: '', hidden: false, createdAt: when, updatedAt: when })
    }
  }
  // The run that was missed.
  const workouts0 = buildWorkouts
  buildWorkouts = () => {
    workouts0()
    workouts = workouts.filter((w) => !w.start.startsWith('2026-12-16'))
  }
})()`

const night = `
;(() => {
  if (new Date().toISOString() < '2026-12-17') return
  changes = [{ id: 'chg-run', at: '2026-12-17T03:12:00.000Z', tool: 'update_task', area: 'schedule',
    summary: 'Moved “Easy run” from Wednesday 16 December to Thursday 17 December',
    why: 'No run was recorded on Wednesday, and this evening is free.', runId: null, before: [], after: [], undoneAt: null }]
})()`

/** What the card asks before the plan is saved: Jatayu has read the calendar,
 *  where other people write, so the service shows the whole of what would be
 *  kept, field by field (agent/gate.rs, `keep_subject`). */
export const KEEP = {
  name: 'write_plan', kind: 'keep', canPark: false,
  subject: [
    'a goal’s plan, its sessions or an experiment, read into every chat',
    'goal: Run 10 km by March',
    'guardrails: ' + PLAN.guardrails,
    'prose: ' + PLAN.prose,
    'reason: The first plan, made together in this chat.',
  ].join('\n'),
}

const D = { PLAN, SESSIONS, SLEPT, MAGNESIUM, VERDICT }
export const world = {
  section: 'todo',
  // A goal's panel is a quarter of the window: the camera goes closer than
  // usual, and the pictures have what that needs.
  dpr: 3,
  // The bird in the chat's header is drawn once and held still.
  // The goal's panel is as wide as the app makes it in a large window, so a
  // close picture holds the panel and nothing else.
  init: `(() => {
    const wide = () => document.documentElement.style.setProperty('--detail-w', '400px')
    document.documentElement ? wide() : document.addEventListener('DOMContentLoaded', wide)
    const was = window.matchMedia.bind(window)
    window.matchMedia = (q) => was(q.includes('prefers-reduced-motion') ? 'all' : q)
    try { localStorage.setItem('jatayu.sidebar.folded', '["calendar"]'); localStorage.setItem('jatayu.calendar.rail.folded', 'on') } catch {}
  })()`,
  answers: { quick_goal_backfill: 'async () => []', quick_goal_wording: 'async () => null', confirm_tool_call: 'async () => true' },
  append: {
    'mock-db.ts': db(D),
    'mock-goals.ts': activity,
    'mock-tracking.ts': tracking(D),
    'mock-health.ts': health(D),
    'mock-memory-topics.ts': night,
    'mock-proposals.ts': ideas,
  },
}

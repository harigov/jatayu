// Behaviour checks for goal plans in the mock backend and their wording.
//
// The Rust is `jatayu_core::vault::plans` and `vault::experiments`; the mock
// stands in for it, so these pin what the screens rely on: that the owner's
// whole-goal save never reaches the plan, that a plan edit keeps a version,
// that an experiment starts, changes and is numbered the way the core does,
// and the words and small rules the plan screens share.

import { load, makeCheck } from './harness.mjs'

const {
  modules: [d, g],
  close,
} = await load(['/src/lib/mock/mock-plans.ts', '/src/lib/goals/goal-plan.ts'])
const { connectMockGoals, mockPlanCommands, mockMeasureDays } = d
const {
  ATTENTIONS,
  FORECAST_LABELS,
  attentionHelp,
  attentionLabel,
  experimentStatusLabel,
  formatEffect,
  kickoffMessage,
  latestForecast,
  outcomeLabel,
  planNeedsRefresh,
  repeatLabel,
  sessionSummary,
  shelfOf,
  upcomingSessions,
} = g
const { check, ok, finish } = makeCheck()

const local = (n) => {
  const t = new Date()
  t.setDate(t.getDate() + n)
  const p = (x) => String(x).padStart(2, '0')
  return `${t.getFullYear()}-${p(t.getMonth() + 1)}-${p(t.getDate())}`
}
const TODAY = local(0)
const ago = (n) => new Date(Date.now() - n * 864e5).toISOString()

const goals = [
  { id: 'a', title: 'Run a marathon', status: 'active', horizon: local(90), attention: 'push' },
  {
    id: 'b',
    title: 'Read more',
    status: 'active',
    reviews: [
      { on: '2026-11-08', forecast: 'onTrack', summary: 'good', next: 'x' },
      { on: '2026-11-15', forecast: 'atRisk', summary: 'slipped', next: 'y' },
    ],
    plan: { prose: 'Twenty pages a day.', guardrails: '', versions: [] },
    targets: [{ metric: 'pages', target: { min: 100, per: 'week', tally: 'value' } }],
  },
]
const tasks = [
  { id: 't1', status: 'done', completedAt: ago(0), purpose: { type: 'goal', id: 'b' } },
  { id: 't2', status: 'todo', purpose: { type: 'goal', id: 'b' } },
  { id: 't3', status: 'done', completedAt: ago(40), purpose: { type: 'goal', id: 'b' } },
  // A session is not a to-do: the done-counts leave it out.
  {
    id: 't4',
    status: 'done',
    completedAt: ago(0),
    purpose: { type: 'goal', id: 'b' },
    session: { goalId: 'b' },
  },
]
const trackers = [
  { id: 'pages', name: 'Pages', kind: 'amount', unit: 'pages' },
  { id: 'mood', name: 'Mood', kind: 'scale', unit: '' },
]
// A run of days with a value each: before the change is lower than during.
const rows = new Map()
for (let i = 0; i < 40; i++) {
  const day = local(-i)
  const recent = i < 10
  rows.set(day, {
    trackerId: 'pages',
    date: day,
    count: 1,
    sum: recent ? 30 + (i % 3) : 20 + (i % 3),
    max: 0,
  })
}
connectMockGoals({
  all: () => goals,
  put: (goal) => void (goals[goals.findIndex((x) => x.id === goal.id)] = goal),
  tasks: (id) => tasks.filter((t) => !id || t.purpose?.id === id),
  sessions: (id) => tasks.filter((t) => t.session?.goalId === id),
  blocks: () => [],
  measures: () => [],
  tracker: (id) => trackers.find((t) => t.id === id),
  trackerDays: (id, from, to) =>
    id === 'pages' ? [...rows.values()].filter((r) => r.date >= from && r.date <= to) : [],
})

// ── the owner's plan edit ──
let a = mockPlanCommands('save_goal_plan', {
  id: 'a',
  prose: 'Three runs a week.',
  reason: 'First plan',
})
check('a first plan is written', a.plan.prose, 'Three runs a week.')
check('a first plan has no past to keep', a.plan.versions.length, 0)
a = mockPlanCommands('save_goal_plan', {
  id: 'a',
  prose: 'Four runs a week.',
  guardrails: 'Never two hard days in a row.',
  reason: 'Added a day',
})
check('an edit changes the prose', a.plan.prose, 'Four runs a week.')
check('and the guardrails', a.plan.guardrails, 'Never two hard days in a row.')
check('the version keeps what the plan was', a.plan.versions[0].prose, 'Three runs a week.')
check('with the reason', a.plan.versions[0].reason, 'Added a day')
check('and its day', a.plan.versions[0].on, TODAY)
const same = mockPlanCommands('save_goal_plan', {
  id: 'a',
  prose: 'Four runs a week.',
  reason: 'No change',
})
check('saving the same words writes no version', same.plan.versions.length, 1)
let refused = ''
try {
  mockPlanCommands('save_goal_plan', { id: 'a', prose: 'x', reason: '  ' })
} catch (e) {
  refused = e.message
}
ok('a plan edit needs a reason', refused.length > 0)
try {
  mockPlanCommands('save_goal_plan', { id: 'a', prose: 'x'.repeat(8001), reason: 'long' })
  refused = ''
} catch (e) {
  refused = e.message
}
ok('a plan is held to its length', refused.length > 0)
try {
  mockPlanCommands('save_goal_plan', { id: 'zzz', prose: 'x', reason: 'gone' })
  refused = ''
} catch (e) {
  refused = e.message
}
ok('a goal that is gone is refused', refused.length > 0)

// ── progress ──
const p = mockPlanCommands('goal_progress', { id: 'b' })
check('this week finished to-dos leave sessions out', p.tasksDoneThisWeek, 1)
check('open tasks', p.openTasks, 1)
check('the plan prose comes with it', p.plan, 'Twenty pages a day.')
check('last review is the newest', p.lastReview.summary, 'slipped')
check(
  'the plan prose is what progress carries',
  mockPlanCommands('goal_progress', { id: 'a' }).plan,
  'Four runs a week.',
)

// ── experiments ──
const draft = {
  question: 'Does reading in the morning help?',
  measures: ['pages'],
  exposure: null,
  baseline: { kind: 'window', from: local(-30), to: local(-11) },
  checkBy: local(14),
  changes: [],
}
const x = mockPlanCommands('start_experiment', { goal: 'b', draft })
ok('an experiment gets an id of x and eight hex characters', /^x[0-9a-f]{8}$/.test(x.id))
check('a baseline window starts it running today', [x.status, x.started], ['running', TODAY])
const collecting = mockPlanCommands('start_experiment', {
  goal: 'b',
  draft: { ...draft, baseline: { kind: 'collect', days: 10 } },
})
check(
  'collecting a baseline waits to start',
  [collecting.status, collecting.started],
  ['collecting', null],
)
check('both are on the goal', goals[1].experiments.length, 2)
const rowsOut = mockPlanCommands('list_experiments', {})
check('the list spans goals, with the goal named', rowsOut[0].goalTitle, 'Read more')
check('and carries every experiment', rowsOut.length, 2)
for (const bad of [
  { ...draft, question: '   ' },
  { ...draft, question: 'q'.repeat(301) },
  { ...draft, checkBy: local(-1) },
  { ...draft, measures: ['nothing'] },
]) {
  try {
    mockPlanCommands('start_experiment', { goal: 'b', draft: bad })
    refused = ''
  } catch (e) {
    refused = e.message
  }
  ok('a bad draft is refused', refused.length > 0)
}

const n = mockPlanCommands('experiment_numbers', { goal: 'b', experiment: x.id })
check('the numbers name their experiment', n.experimentId, x.id)
check('before is the window', n.before, { from: local(-30), to: local(-11) })
check('during starts when the change did', n.during.from, TODAY)
check('one measure', n.measures.length, 1)
const m = n.measures[0]
check('the measure is the tracker', [m.name, m.unit], ['Pages', 'pages'])
check('twenty days before', m.before.days, 20)
ok('before averages about 21', Math.abs(m.before.mean - 21) < 0.5)
ok('during is one day of today', m.during.days === 1)
ok(
  'a change is the difference of means',
  Math.abs(m.change - (m.during.mean - m.before.mean)) < 1e-9,
)
ok('the change is up', m.change > 0)
check('one day during is too few for an effect', m.effect, null)
check('too little during is said so', n.inconclusiveBecause, 'fewer than 7 days during')
const none = mockPlanCommands('experiment_numbers', { goal: 'b', experiment: collecting.id })
check('an experiment still collecting has nothing during', none.measures[0]?.during.days, 0)

const updated = mockPlanCommands('update_experiment', {
  goal: 'b',
  experiment: x.id,
  change: { verdict: { outcome: 'helped', text: 'More pages.', on: TODAY } },
})
check('a verdict concludes it', updated.status, 'concluded')
check('and is kept', updated.verdict.outcome, 'helped')
const decided = mockPlanCommands('update_experiment', {
  goal: 'b',
  experiment: x.id,
  change: { decision: 'keep' },
})
check('the owner decides after', decided.decision, 'keep')
try {
  mockPlanCommands('update_experiment', {
    goal: 'b',
    experiment: collecting.id,
    change: { decision: 'drop' },
  })
  refused = ''
} catch (e) {
  refused = e.message
}
ok('no decision before a verdict', refused.length > 0)
try {
  mockPlanCommands('update_experiment', {
    goal: 'b',
    experiment: x.id,
    change: { status: 'running' },
  })
  refused = ''
} catch (e) {
  refused = e.message
}
ok('a concluded experiment cannot start again', refused.length > 0)

// ── measures from tasks ──
const days = mockMeasureDays({
  id: 'm',
  source: { type: 'tasksDone' },
  purpose: { type: 'goal', id: 'b' },
})
check(
  'tasks done count on the day they finished, sessions apart',
  [...days.values()].reduce((x, y) => x + y, 0),
  2,
)
check(
  'a manual tracker counts nothing here',
  mockMeasureDays({ source: { type: 'manual' } }).size,
  0,
)

// ── words ──
check('latest forecast is the last review', latestForecast(goals[1]), 'atRisk')
check('no review, no forecast', latestForecast({ id: 'x' }), null)
check('forecast word', FORECAST_LABELS.offTrack, 'Off track')
check(
  'the kickoff message names the goal',
  kickoffMessage(goals[0]),
  'Let’s make a plan for my goal \u201cRun a marathon\u201d.',
)
check('the dial has three levels', ATTENTIONS, ['quiet', 'nudge', 'push'])
check('the dial words', ATTENTIONS.map(attentionLabel), ['Quiet', 'Nudge', 'Push'])
check('a goal that says nothing is Quiet', attentionLabel(undefined), 'Quiet')
check('quiet help', attentionHelp('quiet'), 'Jatayu only counts. No sessions, no reminders.')
check(
  'nudge help',
  attentionHelp('nudge'),
  'Jatayu schedules sessions from your plan, reminds you and suggests changes.',
)
check(
  'push help',
  attentionHelp('push'),
  'Also moves missed sessions without asking, and follows up.',
)
check('a date puts a goal on Reaching for', shelfOf({ horizon: '2027-01-01' }), 'reaching')
check('no date, Keeping up', shelfOf({}), 'keeping')
check('a null date, Keeping up', shelfOf({ horizon: null }), 'keeping')

// ── the plan's clock ──
check(
  'no sessions written yet needs a refresh',
  planNeedsRefresh({ prose: 'x' }, '2026-12-19'),
  true,
)
check(
  'planned through yesterday needs one',
  planNeedsRefresh({ prose: 'x', plannedThrough: '2026-12-18' }, '2026-12-19'),
  true,
)
check(
  'planned through today does not',
  planNeedsRefresh({ prose: 'x', plannedThrough: '2026-12-19' }, '2026-12-19'),
  false,
)
check('a goal with no plan has nothing to refresh', planNeedsRefresh(null, '2026-12-19'), false)

const session = (id, dueDate, dueTime, extra = {}) => ({
  id,
  status: 'todo',
  dueDate,
  dueTime,
  sortOrder: 0,
  session: { goalId: 'a', items: [] },
  ...extra,
})
const list = [
  session('late', '2026-12-21', '07:00:00'),
  session('early', '2026-12-20', '18:00:00'),
  session('untimed', '2026-12-20', null),
  session('morning', '2026-12-20', '07:00:00'),
  session('past', '2026-12-18', '07:00:00'),
  session('done', '2026-12-20', '08:00:00', { status: 'done' }),
  session('other', '2026-12-20', '09:00:00', { session: { goalId: 'b' } }),
  { id: 'plain', status: 'todo', dueDate: '2026-12-20', sortOrder: 0 },
]
check(
  'upcoming sessions are this goal\u2019s open ones from today, by day then time',
  upcomingSessions(list, 'a', '2026-12-19').map((t) => t.id),
  ['morning', 'early', 'untimed', 'late'],
)
check(
  'a session summarised',
  sessionSummary({
    session: {
      goalId: 'a',
      items: [
        { what: 'Squat', target: '5\u00d75 @ 140 kg' },
        { what: 'Stretch', target: '' },
        { what: 'Bench', target: '5\u00d75 @ 90 kg' },
      ],
    },
  }),
  'Squat 5\u00d75 @ 140 kg \u00b7 Stretch \u00b7 Bench 5\u00d75 @ 90 kg',
)
check('a to-do with no items summarises to nothing', sessionSummary({}), '')

// ── experiment words ──
check(
  'status words',
  ['collecting', 'running', 'concluded', 'abandoned'].map(experimentStatusLabel),
  ['Collecting days before', 'Running', 'Finished', 'Stopped'],
)
check('outcome words', ['helped', 'didNot', 'inconclusive'].map(outcomeLabel), [
  'It helped',
  'It did not help',
  'Inconclusive',
])
check('a large effect', formatEffect(0.9), 'large effect (0.9)')
check('a medium effect', formatEffect(0.5), 'medium effect (0.5)')
check('a small effect', formatEffect(0.2), 'small effect (0.2)')
check('a fall reads as large too, with a minus', formatEffect(-0.85), 'large effect (\u22120.9)')
check('under the smallest is no clear effect', formatEffect(0.1), 'no clear effect (0.1)')
check('no number, no words', [formatEffect(null), formatEffect(undefined)], ['', ''])

// ── repeats ──
check('nothing repeats to nothing', repeatLabel(null), '')
check(
  'a weekly day',
  repeatLabel({
    every: { kind: 'calendar', rule: { frequency: 'weekly', interval: 1, weekdays: ['monday'] } },
  }),
  'Every Monday',
)
check('after done', repeatLabel({ every: { kind: 'sinceLastDone', days: 3 } }), '3 days after done')
check(
  'one day after done',
  repeatLabel({ every: { kind: 'sinceLastDone', days: 1 } }),
  '1 day after done',
)
check(
  'a monthly rule keeps the shared wording',
  repeatLabel({ every: { kind: 'calendar', rule: { frequency: 'monthly', interval: 1 } } }),
  'Every month',
)

// ── an experiment on a measured tracker ──
{
  const day = (n) => {
    const at = new Date()
    at.setDate(at.getDate() - n)
    const p = (x) => String(x).padStart(2, '0')
    return `${at.getFullYear()}-${p(at.getMonth() + 1)}-${p(at.getDate())}`
  }
  const pace = {
    id: 't-pace',
    name: 'Speaking pace',
    kind: 'amount',
    unit: 'wpm',
    source: { type: 'measure', measure: 'meetings.pace' },
  }
  let goal = {
    id: 'g-slow',
    title: 'Slow down',
    experiments: [
      {
        id: 'x00000001',
        question: 'Does a pause help?',
        measures: ['t-pace'],
        deciding: 't-pace',
        baseline: { kind: 'window', from: day(35), to: day(15) },
        created: day(14),
        started: day(14),
        checkBy: day(-7),
        status: 'running',
      },
    ],
  }
  connectMockGoals({ all: () => [goal], put: (g) => (goal = g), tracker: () => pace })
  const n = mockPlanCommands('experiment_numbers', { goal: 'g-slow', experiment: 'x00000001' })
  const [measure] = n.measures
  ok('the deciding measure is marked', measure.decides)
  ok('every meeting is there, one by one', measure.events.before.points.length > 0)
  ok(
    'and each is on the side of the change it happened on',
    measure.events.before.points.every((p) => p.date <= day(15)) &&
      measure.events.during.points.every((p) => p.date >= day(14)),
  )
  ok('the usual movement is counted', measure.events.usual.asBig <= measure.events.usual.stretches)

  const begin = (baseline) =>
    mockPlanCommands('start_experiment', {
      goal: 'g-slow',
      draft: { question: 'Again?', measures: ['t-pace'], baseline, checkBy: day(-40), changes: [] },
    })
  for (const short of [
    { kind: 'collect', days: 7 },
    { kind: 'window', from: day(9), to: day(1) },
  ]) {
    let refused = ''
    try {
      begin(short)
    } catch (e) {
      refused = e.message
    }
    ok('a measure compared by the meeting needs 10 days before', /10 different days/.test(refused))
  }
  check(
    '10 days are enough',
    begin({ kind: 'window', from: day(10), to: day(1) }).deciding,
    't-pace',
  )
}

// ── workouts are compared by the day ──
{
  let goal = { id: 'g-run', title: 'Run', experiments: [] }
  const runs = {
    id: 't-run',
    name: 'Runs',
    kind: 'amount',
    unit: 'min',
    source: { type: 'workouts' },
  }
  connectMockGoals({ all: () => [goal], put: (g) => (goal = g), tracker: () => runs })
  const made = mockPlanCommands('start_experiment', {
    goal: 'g-run',
    draft: {
      question: 'Do mornings help?',
      measures: ['t-run'],
      baseline: { kind: 'collect', days: 7 },
      checkBy: local(30),
      changes: [],
    },
  })
  const n = mockPlanCommands('experiment_numbers', { goal: 'g-run', experiment: made.id })
  check('a week before will do, and no point an event', n.measures[0].events, null)
}

check('a week before, unless decided by the meeting', g.baselineDays(false), { usual: 7, least: 3 })
check('three weeks before, and never under 10 days', g.baselineDays(true), { usual: 21, least: 10 })

await close()
finish('goal-plan')

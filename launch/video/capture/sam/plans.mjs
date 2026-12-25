// Sam's areas, goals, projects, tasks, time and trackers. See README.md.
//
// A day here is a number counted from the Monday of the week the page's clock
// is in: 0 is that Monday, 3 its Thursday, -7 the Monday before. So a lesson
// set on Wednesday shows Monday's work finished and Thursday's still to come.

// ── Areas ────────────────────────────────────────────────────────────────

const AREAS = [
  { id: 'area-studio', name: 'Studio', color: '#b45309', icon: '🎨' },
  { id: 'area-health', name: 'Health', color: '#15803d', icon: '🌱' },
  { id: 'area-people', name: 'People', color: '#a21caf', icon: '👥' },
  { id: 'area-home', name: 'Home', color: '#0369a1', icon: '🏠' },
]

// ── Trackers, and what was recorded on them ──────────────────────────────

const TRACKERS = [
  { id: 't-spreads', name: 'Spreads inked', kind: 'amount', icon: 'pen', color: '#b45309', goal: 'goal-lantern' },
  { id: 't-book-time', name: 'Time on the book', kind: 'amount', icon: 'clock', color: '#0369a1', unit: 'min', goal: 'goal-lantern', source: { type: 'time' } },
  { id: 't-prints', name: 'Prints in the shop', kind: 'amount', icon: 'palette', color: '#be123c', goal: 'goal-prints' },
  { id: 't-run-km', name: 'Run', kind: 'amount', icon: 'run', color: '#0284c7', unit: 'km', defaultValue: 5, goal: 'goal-run', onCalendar: false },
  { id: 't-asleep', name: 'Asleep by 11:30', kind: 'check', icon: 'bed', color: '#4f46e5', goal: 'goal-sleep' },
  { id: 't-late', name: 'Minutes past 11:30', kind: 'amount', icon: 'moon', color: '#7c3aed', unit: 'min', goal: 'goal-sleep' },
  { id: 't-screens', name: 'No screens after 11', kind: 'check', icon: 'phone', color: '#0f766e', goal: 'goal-sleep' },
  { id: 't-friend', name: 'Saw a friend', kind: 'check', icon: 'heart', color: '#db2777', goal: 'goal-friends' },
  { id: 't-flat', name: 'Something for the flat', kind: 'check', icon: 'plant', color: '#0d9488', goal: 'goal-flat' },
]

/** [day, note] for each spread inked: fifteen. */
const SPREADS = [-91, -84, -78, -72, -66, -59, -53, -46, -40, -33, -27, -21, -11, -7, -3].map((d, i) => [d, `Spread ${i + 1}`])
const PRINTS = [
  [-168, 'Tram 28 at dusk'], [-133, 'Laundry lines, Graça'], [-105, 'Sardine boats'], [-77, 'The blue door'],
  [-49, 'Rain on the steps'], [-25, 'Harbor at six'], [-9, 'Lantern, study 3'],
]
/** A week of runs each: Monday, Wednesday, Saturday in km; 0 is one missed.
 *  The long runs are the ones Health holds: half a kilometer more a week to 8. */
const RUNS = [[5, 5, 5.5], [5, 0, 5.5], [5, 5, 5.5], [5, 5, 5.5], [5, 5, 5.5], [5, 5, 6], [5, 0, 6.5], [5, 5, 7], [5, 5, 7.5], [5, 5, 8]]
/** One day a week somebody was seen, oldest week first. */
const FRIENDS = [
  [-68, 'Coffee with Ana'], [-58, 'Walk with Tom'], [-52, 'Supper at Ana’s'], [-44, 'Boat club'], [-37, 'Lunch with Ana'],
  [-29, 'Tom came to draw'], [-23, 'Market with Ana'], [-16, 'Film with Tom'], [-9, 'Supper at Ana’s'], [-2, 'Ferry with Tom'],
]
const FLAT = [
  [-57, 'Hung the two maps'], [-43, 'Painted the hall'], [-36, 'Lamp for the reading corner'], [-22, 'Shelf in the kitchen'],
  [-15, 'Measured the balcony'], [-8, 'Washed the curtains'], [-1, 'Cleared the balcony'],
]
/** Minutes past 11:30, a night each, from day -28: two weeks before the change, two after. */
const LATE = [35, 50, 0, 40, 50, 30, 20, 45, 0, 55, 30, 25, 0, 40, 30, 0, 35, 0, 0, 0, 30, 0, 0, 15, 0, 30, 0, 0]
/** Which of the fourteen nights since the change had no screens after 11. */
const NO_SCREENS = [1, 1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 0, 1, 1]

// ── Goals ────────────────────────────────────────────────────────────────

const week = (min, tally = 'value') => ({ min, per: 'week', tally })
const review = (day, forecast, summary, next) => ({ day, forecast, summary, next })

const GOALS = [
  {
    id: 'goal-lantern', area: 'area-studio', title: 'Finish The Lantern Keeper', horizon: 53, attention: 'nudge',
    why: 'The first book that is all mine to draw.',
    notes: 'All 24 spreads and the cover with Tidewick Press by January 29.',
    targets: [['t-spreads', week(1)], ['t-book-time', week(600)]],
    prose:
      'Finished by January 29: 24 spreads, inked and colored, and the cover.\n\n' +
      '**The cover comes first.** It is due Thursday, December 10, at noon.\n\n' +
      'After that, about one and a half spreads a week. Mornings are for inks, afternoons for color and mail. ' +
      'No new studio work is taken on for January.\n\n' +
      '- Chapter four: sketched\n- Chapter five: sketching starts next week',
    guardrails: 'No drawing after 10 at night. Keep Sundays free.',
    facts: [['Spreads inked', '15 of 24', -6], ['Cover', 'B, the girl with the lantern, no foil', 0], ['Chapter four', 'Sketched', -5], ['Spine', '12 mm', 0]],
    factLog: [
      [-11, 'Spreads inked', '13', '14', 'Spread 14 scanned and sent to Yuki.'],
      [-6, 'Spreads inked', '14 of 24', '15 of 24', 'Spread 15 is done.'],
      [0, 'Cover', 'Three ideas with Tidewick Press', 'B, the girl with the lantern, no foil', 'Petra wrote this morning.'],
    ],
    versions: [[-24, 'Two spreads a week until the holidays, then the cover.', '', 'The cover moved up: the printer needs it in December.']],
    reviews: [
      review(-15, 'atRisk', 'One spread of two. The maps for Nadia took most of Wednesday and Thursday.', 'Ink in the mornings before opening mail.'),
      review(-8, 'onTrack', 'Spread 13 done and 11 hours on the book. Cover sketches are started.', 'Ink spreads 14 and 15, and keep Friday for the cover.'),
      review(-1, 'onTrack', 'Spreads 14 and 15 are inked, 15 of 24. Eight weeks left for nine spreads.', 'The cover by Thursday noon, then spread 16.'),
    ],
  },
  {
    id: 'goal-prints', area: 'area-studio', title: 'Twelve prints in the shop', horizon: null, attention: 'quiet',
    why: 'Prints pay for the slow months.',
    targets: [['t-prints', { min: 12, per: 'year', tally: 'value' }]],
    notes: 'Seven up so far. The stall on December 19 is a good test of which ones sell.',
  },
  {
    id: 'goal-run', area: 'area-health', title: 'Run 10 km by March', horizon: 112, attention: 'nudge',
    why: 'Something in the week with no screen and no deadline.',
    notes: '10 km without stopping, at an easy pace.',
    targets: [['t-run-km', week(3, 'days')], ['t-run-km', week(15)]],
    prose:
      'Three runs a week: Monday and Wednesday at 6:30 in the evening, and a longer one on Saturday morning.\n\n' +
      'The long run grows by about 1 km every other week: 8 km now, 9 km in January, 10 km by mid-February. ' +
      'The weeks before March stay easy.\n\n' +
      'A missed run is not made up. The next one is simply the next one.\n\n' +
      'Over Christmas in Bristol, two short runs a week are enough.',
    guardrails: 'Three runs a week. Stop if the left knee hurts.',
    facts: [['Longest run', '8 km', -2], ['Easy run', '5 km', -7], ['Week', '18 km', -2], ['Pace', 'About 6:40 a km', -9]],
    factLog: [
      [-23, 'Longest run', '6 km', '7 km', '6 km felt easy twice.'],
      [-2, 'Longest run', '7 km', '8 km', 'Saturday, along the river.'],
    ],
    versions: [[-37, 'Four short runs a week, adding half a kilometer each time.', '', 'Four days left no rest, and the knee complained.']],
    reviews: [
      review(-15, 'atRisk', 'Two runs of three. Wednesday was lost to the maps.', 'Put Wednesday’s run straight after the studio.'),
      review(-8, 'onTrack', 'Three of three, 17 km. The knee was quiet.', 'Keep the weekday runs at 5 km.'),
      review(-1, 'onTrack', 'Three of three and 18 km, with 8 km on Saturday. The longest yet.', 'The same again: 5, 5 and 8.'),
    ],
  },
  {
    id: 'goal-sleep', area: 'area-health', title: 'Asleep by 11:30 on weeknights', horizon: null, attention: 'quiet',
    why: 'The mornings are when the drawing is good.',
    notes: 'Lights out by 11:30 on four nights, Sunday to Thursday.',
    targets: [['t-asleep', week(4, 'days')]],
    prose:
      'Lights out by 11:30, Sunday to Thursday. Four nights of five is a good week.\n\n' +
      'The phone charges in the hall. The last hour is for reading.',
    guardrails: 'No reminders after 11 at night.',
    facts: [['Usual bedtime', 'About 11:40', -1]],
    versions: [[-14, 'Lights out by 11:30, Sunday to Thursday.', '', 'Trying no screens after 11.']],
    reviews: [review(-1, 'onTrack', 'Four nights of five. The late one was after working on the cover.', 'Stop at 10 on the nights before the cover is due.')],
    experiment: true,
  },
  {
    id: 'goal-friends', area: 'area-people', title: 'See a friend every week', horizon: null, attention: 'quiet',
    why: 'Working alone, a week can go by without a real conversation.',
    targets: [['t-friend', week(1, 'days')]],
    notes: 'A walk or a coffee counts. Ana is downstairs; Tom likes a plan a few days ahead.',
  },
  {
    id: 'goal-flat', area: 'area-home', title: 'A flat that feels like ours', horizon: null, attention: 'quiet',
    why: 'We live here now. It should look like it.',
    targets: [['t-flat', week(1, 'days')]],
    notes: 'One small thing a week. The balcony is next.',
  },
]

// ── Projects and tasks ───────────────────────────────────────────────────

const PROJECTS = [
  { id: 'proj-lantern', name: 'The Lantern Keeper', icon: '🏮', color: '#b45309', goal: 'goal-lantern', priority: 'high', due: 53,
    notes: 'A picture book about a girl who looks after a harbor lantern, for Tidewick Press.' },
  { id: 'proj-stall', name: 'Market stall, December 19', icon: '🧺', color: '#be123c', goal: 'goal-prints', priority: 'medium', due: 12,
    notes: 'Riverside winter market. Stall 14, the corner one by the café.' },
  { id: 'proj-balcony', name: 'The balcony', icon: '🌿', color: '#0d9488', goal: 'goal-flat', priority: 'none', due: null,
    notes: 'Somewhere to sit with coffee by spring.' },
]

const mail = (threadId, subject, from) => ({ type: 'mail', accountId: 'acct-google', threadId, messageId: `msg-${threadId.slice(3)}-1`, subject, from })

/** `due` is the day; a task whose day has gone is shown done that day. */
const TASKS = [
  { id: 'task-title', title: 'Raise the title on the cover', in: 'proj-lantern', due: 0, est: 60, priority: 'high', status: 'doing',
    notes: 'Petra: the title needs to sit a little higher. Try it above the lantern’s glow, not through it.' },
  { id: 'task-spine', title: 'Leave 12 mm for the spine', in: 'proj-lantern', due: 0, est: 30, priority: 'high',
    notes: 'Check the girl’s elbow does not cross the fold.' },
  { id: 'task-stall-answer', title: 'Tell Marcus about stall 14', in: 'proj-stall', due: 0, time: '20:00:00', est: 10, priority: 'medium',
    notes: '40 euros for the day. Marcus needs a yes or a no by tonight.', source: mail('th-stall', 'Can you confirm the market stall by tonight?', 'Marcus Webb') },
  { id: 'task-export', title: 'Export the cover for the printer', in: 'proj-lantern', due: 2, est: 45,
    notes: 'Rita’s settings: CMYK, 3 mm bleed, fonts embedded.' },
  { id: 'task-send-cover', title: 'Send the finished cover to Petra', in: 'proj-lantern', due: 3, time: '12:00:00', est: 15, priority: 'urgent', sensitive: true,
    notes: 'The printer locks the file on Friday.', source: mail('th-cover', 'The cover: which one do we take forward?', 'Petra Raman') },
  { id: 'task-license', title: 'Sign the license terms for Sofia', goal: 'goal-prints', due: 4, est: 20,
    notes: 'Two years, Europe only, and I keep the originals.', source: mail('th-licence', 'License terms need your sign-off before Friday', 'Sofia Alonso') },
  { id: 'task-ink16', title: 'Ink spread 16', in: 'proj-lantern', due: 1, est: 180,
    notes: 'The night crossing. Keep the sea flat so the lantern reads.' },
  { id: 'task-rough5', title: 'Rough chapter five', in: 'proj-lantern', due: 7, est: 240 },
  { id: 'task-cards', title: 'Print 40 cards', in: 'proj-stall', due: 8, est: 60, notes: 'Harbor at six and the blue door, 20 of each.' },
  { id: 'task-prices', title: 'Write the price list', in: 'proj-stall', due: 9, est: 30 },
  { id: 'task-table', title: 'Borrow a folding table from Harold', in: 'proj-stall', due: 10 },
  { id: 'task-invoice', title: 'Ask Nadia about invoice 0142', area: 'area-studio', due: 4, est: 10, notes: 'It was due on December 1.' },
  { id: 'task-tax', title: 'Pay the quarterly tax estimate', area: 'area-studio', due: 8, est: 20, sensitive: true },
  { id: 'task-ana', title: 'Something for Ana’s birthday', goal: 'goal-friends', due: 11, notes: 'It’s on the 20th. The good pencils, or a print of the steps.' },
  { id: 'task-balcony', title: 'Fix the balcony door', in: 'proj-balcony', est: 60, notes: 'It catches at the bottom corner.' },
  { id: 'task-planters', title: 'Order two planters', in: 'proj-balcony' },
  { id: 'task-passport', title: 'Renew my passport', area: 'area-home', due: 39 },
  { id: 'task-dentist', title: 'Book the dentist', area: 'area-health', done: -3 },
]

const SUBTASKS = {
  'task-export': [['Set 3 mm bleed', 2], ['Embed the fonts', 2], ['Look over a proof at full size', 2]],
  'task-title': [['Try two heights', -1], ['Check it at thumbnail size', 0]],
  'task-table': [['Ask about a cloth too', 10]],
}

/** Finished work: [day, title, project or null, goal]. */
const DONE = [
  [-38, 'Scan the chapter three inks', 'proj-lantern'], [-31, 'Send Yuki the spread 11 and 12 files', 'proj-lantern'],
  [-27, 'Sketch three cover ideas', 'proj-lantern'], [-21, 'Color spreads 9 to 12', 'proj-lantern'],
  [-13, 'Sketch chapter four', 'proj-lantern'], [-7, 'Ink spread 14', 'proj-lantern'], [-3, 'Ink spread 15', 'proj-lantern'],
  [-3, 'Send Petra covers A, B and C', 'proj-lantern'], [-10, 'List “Lantern, study 3” in the shop', null, 'goal-prints'],
  [-5, 'Ask Rita for paper samples', null, 'goal-prints'], [-8, 'Measure the balcony', 'proj-balcony'],
  [-3, 'Pick a date for the stall', 'proj-stall'], [-9, 'Replace my running shoes', null, 'goal-run'],
  [-14, 'Move the phone charger to the hall', null, 'goal-sleep'],
]

/** Sessions written from a plan: [id, goal, day, time, minutes, title, target]. */
const SESSIONS = [
  ['s-pencil', 'goal-lantern', 2, '13:30:00', 90, 'Spread 17 pencils', 'Both pages, loose'],
  ['s-color', 'goal-lantern', 4, '15:30:00', 60, 'Color tests', 'Night blues for spread 16'],
  ['s-color16', 'goal-lantern', 8, '09:30:00', 180, 'Spread 16 color', 'Sea and sky first'],
  ['s-thumbs', 'goal-lantern', 9, '13:30:00', 90, 'Chapter five thumbnails', 'Six small pages'],
  ['s-run-last', 'goal-run', -2, '10:00:00', 55, 'Long run', '8 km, slow'],
  ['s-run-mon', 'goal-run', 0, '18:30:00', 35, 'Easy run', '5 km, easy'],
  ['s-run-wed', 'goal-run', 2, '18:30:00', 35, 'Easy run', '5 km, easy'],
  ['s-run-sat', 'goal-run', 5, '10:00:00', 55, 'Long run', '8 km, slow'],
  ['s-run-mon2', 'goal-run', 7, '18:30:00', 35, 'Easy run', '5 km, easy'],
  ['s-run-wed2', 'goal-run', 9, '18:30:00', 35, 'Easy run', '5 km, easy'],
  ['s-run-sat2', 'goal-run', 12, '10:00:00', 55, 'Long run', '8 km, slow'],
]

/** Time already tracked: [day, 'HH:MM', minutes, task title or words, goal]. Weeks before this one. */
const TIME = []
for (const w of [-42, -35, -28, -21, -14, -7]) {
  const book = w === -21 ? [150, 0, 120, 150] : [180, 165, 180, 150]
  ;[0, 1, 3, 4].forEach((d, i) => book[i] && TIME.push([w + d, '09:30', book[i], ['Inks', 'Inks', 'Color', 'Cover and layout'][i], 'goal-lantern']))
  TIME.push([w + 2, '15:30', 90, 'Prints for the shop', 'goal-prints'])
}
TIME.push([-1, '16:00', 75, 'Balcony clear-out', 'goal-flat'])

// ── Glue ─────────────────────────────────────────────────────────────────

/** Counting days from this week's Monday, put at the top of each module's code. */
const DAYS = `
  const dow = (new Date().getDay() + 6) % 7;
  const at = (k) => day(dow - k);
  const stamp = (k, time = '17:00') => new Date(at(k) + 'T' + (time.length === 5 ? time + ':00' : time)).toISOString();
`

const db = () => `
;(() => {${DAYS}
  const D = ${JSON.stringify({ TRACKERS, GOALS, PROJECTS, TASKS, SUBTASKS, DONE, SESSIONS, TIME })};
  const today = day(0);

  trackers.length = 0;
  D.TRACKERS.forEach((t, i) => {
    const { id, name, kind, icon, color, goal: g, ...rest } = t;
    trackers.push(tracker(id, name, kind, icon, color, { sortOrder: i, purpose: { type: 'goal', id: g }, createdAt: stamp(-180), ...rest }));
  });
  // The body part adds a 'Run' of its own, in minutes, after this. One is enough.
  queueMicrotask(() => {
    const i = trackers.findIndex((t) => t.id === 't-run');
    if (i >= 0) trackers.splice(i, 1);
  });
  for (const j of journals) j.shownTrackers = j.id === 'j-daily' ? ['t-run-km', 't-asleep', 't-screens', 't-friend'] : [];

  goals.length = 0;
  D.GOALS.forEach((g, i) => {
    goals.push({
      ...goal(g.id, g.area, g.title, 'active', g.horizon == null ? null : at(g.horizon), i),
      createdAt: stamp(-100), updatedAt: stamp(Math.min(-1, dow - 1)),
      attention: g.attention, why: g.why, notes: g.notes ?? '',
      targets: g.targets.map(([metric, target]) => ({ metric, target })),
      plan: g.prose ? {
        prose: g.prose, guardrails: g.guardrails, plannedThrough: g.attention === 'quiet' ? null : at(13),
        facts: g.facts.map(([key, value, d]) => ({ key, value, on: at(Math.min(d, dow)) })),
        factLog: (g.factLog ?? []).map(([d, key, from, to, reason]) => ({ on: at(d), key, from, to, reason })),
        versions: g.versions.map(([d, prose, guardrails, reason]) => ({ on: at(d), prose, guardrails, reason })),
      } : null,
      reviews: (g.reviews ?? []).map(({ day: d, ...r }) => ({ on: at(d), ...r })),
      experiments: g.experiment ? [{
        id: 'x4d1a7c20',
        question: 'Does putting screens away at 11 get me to sleep by 11:30?',
        measures: ['t-late'], deciding: 't-late',
        exposure: { kind: 'tracker', id: 't-screens' },
        baseline: { kind: 'window', from: at(-28), to: at(-15) },
        created: at(-14), started: at(-14), checkBy: at(7),
        changes: [{ kind: 'planVersion', on: at(-14) }],
        status: 'running', verdict: null, decision: null,
      }] : [],
    });
  });

  projects.length = 0;
  D.PROJECTS.forEach((p, i) => projects.push({
    id: p.id, name: p.name, icon: p.icon, color: p.color, notes: p.notes, status: 'active', priority: p.priority,
    purpose: { type: 'goal', id: p.goal }, dueDate: p.due == null ? null : at(p.due),
    tags: [], sortOrder: i, createdAt: stamp(-60), updatedAt: stamp(-1),
  }));

  // Each task says what it is for itself, as well as through its project:
  // a goal's page counts only the first.
  const purposeFor = (projectId, g, a) => {
    const goalId = g ?? D.PROJECTS.find((p) => p.id === projectId)?.goal;
    return goalId ? { type: 'goal', id: goalId } : a ? { type: 'area', id: a } : null;
  };
  tasks.length = 0;
  const add = (t) => tasks.push(seedTask({ createdAt: stamp(-9), updatedAt: stamp(-1), ...t }));
  const finished = (d) => ({ status: 'done', completedAt: stamp(d), updatedAt: stamp(d) });
  D.TASKS.forEach((t, i) => {
    const gone = t.done ?? (t.due != null && t.due < dow ? t.due : null);
    add({
      id: t.id, title: t.title, projectId: t.in ?? null, notes: t.notes ?? '', priority: t.priority ?? 'none',
      status: t.status ?? 'todo', sortOrder: i, purpose: purposeFor(t.in, t.goal, t.area),
      ...(t.due == null ? {} : { dueDate: at(t.due) }), ...(t.time ? { dueTime: t.time } : {}),
      ...(t.est ? { estimateMinutes: t.est } : {}), ...(t.sensitive ? { timeSensitive: true } : {}),
      ...(t.source ? { source: t.source } : {}), ...(gone == null ? {} : finished(gone)),
    });
  });
  for (const [parent, list] of Object.entries(D.SUBTASKS)) {
    const p = tasks.find((t) => t.id === parent);
    list.forEach(([title, d], i) => add({
      id: parent + '-' + (i + 1), title, parentId: parent, projectId: p.projectId, purpose: p.purpose, sortOrder: i,
      ...(p.status === 'done' || d < dow ? finished(Math.min(d, dow)) : {}),
    }));
  }
  D.DONE.forEach(([d, title, projectId, g], i) => add({
    id: 'task-done-' + i, title, projectId, purpose: purposeFor(projectId, g), dueDate: at(d), sortOrder: 40 + i,
    createdAt: stamp(d - 6), ...finished(d),
  }));
  // Today has the three tasks the brief counts: on the Monday itself, that
  // evening's run is on the calendar and is not a task as well.
  for (const [id, goalId, d, time, minutes, title, target] of D.SESSIONS.filter(([id]) => !(id === 's-run-mon' && dow === 0)))
    add({
      id, title, origin: 'plan', pins: {}, dueDate: at(d), dueTime: time, estimateMinutes: minutes,
      session: { goalId, items: [{ what: title, target }], ...(goalId === 'goal-run' ? { activity: 'running' } : {}) },
      ...(d < dow ? finished(d) : {}),
    });

  blocks.length = 0;
  D.TIME.forEach(([d, time, minutes, title, goalId], i) => {
    if (at(d) >= today) return;
    const start = stamp(d, time);
    blocks.push({
      id: 'b-sam-' + i, subject: { type: 'adhoc' }, title, start,
      end: new Date(Date.parse(start) + minutes * 60000).toISOString(), localDate: at(d),
      tz: Intl.DateTimeFormat().resolvedOptions().timeZone, allDay: false, kind: 'actual', notes: '', tags: [],
      purpose: { type: 'goal', id: goalId }, createdAt: start, updatedAt: start,
    });
  });
  // The calendar part, whose code follows in this module, has its own mornings
  // of focus. A microtask runs after it: tracked time that would sit on top of
  // an event moves to a free part of the same day.
  queueMicrotask(() => {
    for (const b of blocks) {
      const length = Date.parse(b.end) - Date.parse(b.start);
      const free = (from) => !events.some((e) => !e.allDay && e.localDate === b.localDate &&
        Date.parse(e.start) < from + length && Date.parse(e.end) > from);
      if (free(Date.parse(b.start))) continue;
      const from = ['14:00', '13:30', '14:30', '15:30', '16:30', '18:00', '07:00', '20:00']
        .map((t) => Date.parse(b.localDate + 'T' + t + ':00')).find(free);
      if (from == null) continue;
      b.start = new Date(from).toISOString();
      b.end = new Date(from + length).toISOString();
    }
  });
})();
`

const tracking = () => `
;(() => {${DAYS}
  const D = ${JSON.stringify({ SPREADS, PRINTS, RUNS, FRIENDS, FLAT, LATE, NO_SCREENS })};
  const today = day(0);
  // The body part, whose code follows in this module, writes its own readings.
  // A microtask runs after it: ours then stand for our trackers, and its others
  // (vitamin D) stay.
  queueMicrotask(() => {
  const ours = new Set(${JSON.stringify(TRACKERS.map((t) => t.id))});
  const demo = ['t-run', 't-walk', 't-head', 't-read', 't-drink'];
  for (let i = readings.length - 1; i >= 0; i--)
    if (ours.has(readings[i].trackerId) || demo.includes(readings[i].trackerId)) readings.splice(i, 1);
  let n = 0;
  const put = (trackerId, k, value, note = '', time = null) => {
    if (at(k) >= today) return;
    const when = time ? stamp(k, time) : null;
    readings.push({ id: 'r-sam-' + n++, journalId: null, trackerId, entryId: null, localDate: at(k), at: when,
      tz: Intl.DateTimeFormat().resolvedOptions().timeZone, value, note, createdAt: when ?? stamp(k), updatedAt: when ?? stamp(k) });
  };
  for (const [k, note] of D.SPREADS) put('t-spreads', k, 1, note);
  for (const [k, note] of D.PRINTS) put('t-prints', k, 1, note);
  for (const [k, note] of D.FRIENDS) put('t-friend', k, 1, note);
  for (const [k, note] of D.FLAT) put('t-flat', k, 1, note);
  // The last row is last week; this week's own runs appear once their day has gone.
  [...D.RUNS, [5, 5, 8]].forEach((row, i) => {
    const monday = (i - D.RUNS.length) * 7;
    row.forEach((km, j) => km && put('t-run-km', monday + [0, 2, 5][j], km, '', j === 2 ? '10:00' : '18:30'));
  });
  for (let k = -28; k < dow; k++) {
    const late = D.LATE[(k + 28) % D.LATE.length];
    put('t-late', k, late);
    if (late === 0) put('t-asleep', k, 1);
    if (k >= -14 && D.NO_SCREENS[(k + 14) % D.NO_SCREENS.length]) put('t-screens', k, 1);
  }
  });

  // The demo's Karma starts a fortnight ago; Sam has been keeping it longer.
  const recent = mockKarma;
  mockKarma = (from, to) => {
    const report = recent(from, to);
    const first = day(90), edge = day(14);
    const byDay = new Map();
    const deed = (date, d) => { if (date >= first && date < edge) byDay.set(date, [...(byDay.get(date) ?? []), d]); };
    for (const r of readings) {
      if (r.trackerId === 't-late') continue;
      deed(r.localDate, { kind: 'habit', label: trackers.find((t) => t.id === r.trackerId).name, points: 5 });
    }
    for (const t of tasks) if (t.status === 'done' && !t.session) deed(isoDate(new Date(t.completedAt)), { kind: 'task', label: t.title, points: 10 });
    const older = [...byDay].sort(([a], [b]) => a.localeCompare(b)).map(([d, l]) => scoreDay(d, l));
    const total = report.total + older.reduce((sum, d) => sum + d.net, 0);
    return { ...report, since: older[0]?.date ?? report.since, total, standing: standingFor(total),
      days: [...older.filter((d) => d.date >= from && d.date <= to), ...report.days] };
  };
})();
`

const goalsModule = () => `
;(() => {
  areas.length = 0;
  ${JSON.stringify(AREAS)}.forEach((a, i) => areas.push(area(a.id, a.name, a.color, a.icon, i)));
})();
`

// The demo's sidebar counts a plan's sessions as open tasks, though no list
// but Today shows them: Inbox would say 15 and hold 5.
const tasksModule = () => `
;(() => {
  const was = mockTasks;
  mockTasks = (cmd, args) => {
    const out = was(cmd, args);
    if (cmd !== 'task_stats') return out;
    const mine = tasks.filter((t) => !t.session);
    const open = mine.filter((t) => isOpen(t.status));
    const byProject = new Map();
    for (const t of open) byProject.set(t.projectId ?? null, (byProject.get(t.projectId ?? null) ?? 0) + 1);
    return { ...out, tasks: mine.length, openTasks: open.length, doneTasks: mine.filter((t) => t.status === 'done').length,
      openByProject: [...byProject].map(([projectId, open]) => ({ projectId, open })) };
  };
})();
`

// The demo's proposals about its own tasks, blocks and people, which are gone. Only
// those are taken out, so another part may add its own.
const proposalsModule = () => `
;(() => {
  const gone = ['prop-touch', 'prop-which-rafa', 'prop-task', 'prop-block', 'prop-task-replace', 'prop-task-delete', 'prop-old-1', 'prop-old-2'];
  for (let i = proposals.length - 1; i >= 0; i--) if (gone.includes(proposals[i].id)) proposals.splice(i, 1);
})();
`

/** What Jatayu has noticed about how Sam works, in place of the demo's. */
const growthModule = () => `
;(() => {
  const petra = { type: 'person', email: 'petra@tidewick.example.com', name: 'Petra Raman' };
  focus = [
    { id: 'f-1', text: 'Stop work by 10 at night', setOn: dayIso(-20) },
    { id: 'f-2', text: 'Give a date when I answer', setOn: dayIso(-20) },
  ];
  notes = [
    { id: 'g-2', at: at(-8, 7), day: dayIso(-8), source: 'mail', theme: 'give a date',
      observation: 'Two replies to Petra said “soon”, and both were followed by a question about when.',
      suggestion: 'In your next reply, name the day you will send it.', about: petra, focus: 'f-2',
      checkDays: 14, checkOn: dayIso(6), status: 'trying', answeredAt: at(-8, 9) },
    { id: 'g-1', at: at(-19, 7), day: dayIso(-19), source: 'time', theme: 'mornings for drawing',
      observation: 'Your longest stretches of drawing last week began before mail was opened.',
      suggestion: 'Open mail after lunch on two days this week.', checkDays: 7, status: 'helped',
      answeredAt: at(-18, 9), outcome: 'You did it three days, and spread 13 was finished that week.', settledAt: at(-11, 7) },
  ];
  Object.assign(WRITING, {
    samples: { mail: 18, meetings: 2, chat: 6 },
    patterns: [{ kind: 'structure', pattern: 'The date comes at the very end, or not at all.', count: 5, of: 18, channels: ['mail'],
      examples: ['I’ll get the files over to you soon.'], suggestion: 'Say the day in the first two lines.' }],
    promises: [{ what: 'send Petra the finished cover', to: 'Petra Raman', due: dayIso(3), madeOn: dayIso(0), channel: 'mail' }],
  });
  const was = view;
  view = () => {
    const v = was();
    return { ...v,
      week: { ...v.week, text: 'Finish, then polish', why: 'The cover is due Thursday, and the last day of a drawing tends to run late.' },
      review: { ...v.review, markdown: '**November.** Five spreads inked, and most of them before lunch. Late nights came in the weeks with client maps; that is the thread for December.' },
    };
  };
})();
`

export const part = (o = {}) => ({
  append: {
    'mock-db.ts': db(),
    'mock-tasks.ts': tasksModule(),
    'mock-goals.ts': goalsModule(),
    'mock-tracking.ts': tracking(),
    'mock-proposals.ts': proposalsModule(),
    'mock-growth.ts': growthModule(),
  },
  answers: {},
  rewrites: [],
})

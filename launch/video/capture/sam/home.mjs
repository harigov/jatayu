// Sam's morning brief and what else Home shows: the briefs (this week's, last
// week's and Sunday's), the weather, the profile, the people kept in touch
// with, and Home's cards. See README.md for what is true of Sam.
//
// The briefs are kept by date, so a lesson set on Wednesday opens Wednesday's.

const CAL = {
  studio: { calendarId: 'c-studio', calendar: 'Studio', color: '#c2410c' },
  personal: { calendarId: 'c-personal', calendar: 'Personal', color: '#9333ea' },
  tandem: { calendarId: 'c-tandem', calendar: 'Tidewick Press', color: '#0369a1' },
}

/** An event: [id, calendar, from, to, title, extra]. */
const ev = (id, cal, from, to, title, extra = {}) => ({ id, cal, from, to, title, ...extra })

const lunch = ev('ev-lunch-tom', 'personal', '13:00', '14:00', 'Lunch with Tom', { location: 'Café da Graça', guests: ['Tom Fenwick'] })
const call = ev('ev-call-yuki', 'studio', '16:00', '16:30', 'Call with Yuki', { guests: ['Yuki Tanaka'], video: true })
const run = (id) => ev(id, 'personal', '18:30', '19:10', 'Run, 5 km', { busy: false })

const task = (id, title, extra = {}) => ({ id, title, priority: 'medium', purpose: 'Finish The Lantern Keeper', ...extra })

const PEOPLE = {
  tom: { name: 'Tom Fenwick', email: 'tom.fenwick@example.com', relationship: 'Old friend, takes photographs', circle: 'Close' },
  yuki: { name: 'Yuki Tanaka', email: 'yuki.tanaka@example.com', relationship: 'Book designer at Tidewick Press, keeps the schedule', company: 'Tidewick Press', circle: '' },
  rita: { name: 'Rita Mendes', email: 'rita@oficinamendes.example.com', relationship: 'The printer, at Oficina Mendes', company: 'Oficina Mendes', circle: '' },
  petra: { name: 'Petra Raman', email: 'petra@tidewick.example.com', relationship: 'Art director at Tidewick Press', company: 'Tidewick Press', circle: '' },
  harold: { name: 'Harold Finch', email: 'harold@boatclub.example.com', relationship: 'The boat club', circle: 'Occasional' },
  ana: { name: 'Ana Ferreira', email: 'ana@ferreira.example.com', relationship: 'Friend, a designer in the same building', circle: 'Inner circle' },
}

/** A person in a day's brief: who, at which meetings, and days since last contact. */
const who = (key, meetings, at, since, extra = {}) => ({ key, meetings, at, since, ...extra })

const STORIES = [
  ['st-keeper', 'The last lighthouse keeper in Porto', 'The Harbour Review', 'https://harbourreview.example/lighthouse', 'The lamp has run itself for years. One retired keeper still walks out to look at it.'],
  ['st-hands', 'One drawing a day: hands', 'The Morning Sketch', 'https://morning-sketch.example.com/hands', 'How to draw a hand holding something. Start with the thing it holds.'],
]

const READING = `- **The last lighthouse keeper in Porto** (The Harbour Review): useful for the light at the end of the pier.
- **One drawing a day: hands** (The Morning Sketch): the girl’s hands on the lantern.`

const COVER_FOCUS = { title: 'Focus: the cover', from: '09:30', to: '12:30', purpose: 'Finish The Lantern Keeper' }

const REPLIES = [
  { threadId: 'th-cover', subject: 'The cover: which one do we take forward?', with: 'Petra Raman', waiting: 'onYou', since: '2026-12-07 07:50' },
  { threadId: 'th-stall', subject: 'Can you confirm the market stall by tonight?', with: 'Marcus Webb', waiting: 'onYou', since: '2026-12-06 21:20' },
]
const INVOICE = { threadId: 'th-invoice', subject: 'Invoice 0142 for the map illustrations', with: 'Nadia Osei', waiting: 'onThem', since: '2026-11-29 08:20' }
const TERMS = { threadId: 'th-licence', subject: 'License terms need your sign-off before Friday', with: 'Sofia Alonso', waiting: 'onYou', since: '2026-12-05 16:20' }

const sec = (section, title, body) => ({ section, title, body })

// ── This week ────────────────────────────────────────────────────────────

const DAYS = {
  '2026-12-07': {
    headline: 'The cover is due **Thursday at noon**, and this morning is clear until one.',
    events: [lunch, call, run('ev-run-mon')],
    blocks: [COVER_FOCUS],
    people: [who('tom', ['Lunch with Tom'], '13:00', 1), who('yuki', ['Call with Yuki'], '16:00', 2, { note: ['Call with Petra and Yuki, November 25', '2026-11-25', 'Yuki keeps the schedule: cover first, then chapter five.'] })],
    due: [
      task('task-title', 'Raise the title on the cover', { priority: 'high', estimateMinutes: 60 }),
      task('task-spine', 'Leave 12 mm for the spine', { priority: 'high', estimateMinutes: 30 }),
      task('task-stall-answer', 'Tell Marcus about stall 14', { purpose: 'Market stall, December 19' }),
    ],
    mail: [...REPLIES, INVOICE],
    occasions: true,
    stories: true,
    parts: [
      sec('schedule', 'Your day', `- **9:30** Focus: the cover, until 12:30
- **1 pm** Lunch with Tom at Café da Graça
- **4 pm** Call with Yuki
- **6:30** Run, 5 km

Nothing needs you before one. That is three and a half hours for the title and the spine.`),
      sec('people', 'Who you’re meeting', `**Tom Fenwick** at one. Tom sent photos from the weekend; the one on the ferry came out best.

**Yuki Tanaka** at four. At the call on November 25 you set the order: the cover first, then chapter five.`),
      sec('tasks', 'Due today', `- **Raise the title on the cover**, about an hour
- **Leave 12 mm for the spine**, half an hour
- **Tell Marcus about stall 14** by tonight`),
      sec('mail', 'Waiting on you', `- **Petra Raman** picked cover B, the girl with the lantern, and asks for the file by Thursday at noon.
- **Marcus Webb** needs a yes or a no on stall 14 by tonight.
- Nadia Osei has not answered about invoice 0142, due December 1. A short note would do.`),
      sec('weather', 'Weather', '15° and **light rain until lunch**. Take a coat to Café da Graça. It should be dry for your run.'),
      sec('goals', 'Goals', 'The Lantern Keeper has **15 of 24 spreads** inked, with nine to go by January 29. A new week for running: three to go, and today’s 5 km is the first.'),
      sec('growth', 'One thing to try', 'You asked to be asleep by 11:30 and have been a little late. Tonight, **put the sketchbook away at eleven**.'),
      sec('occasions', 'People to remember', '**Ana’s birthday** is December 20. Your task to find something is set for December 18.'),
      sec('tidbit', 'Something to know', 'Harbor lights are told apart by color and rhythm. A chart might say **Fl R 5s**: one red flash every five seconds.'),
      sec('reading', 'Worth reading', READING),
    ],
    spoken: `Good morning, Sam. The cover is due Thursday at noon, and this morning is clear until one.

Petra's team picked cover B, the girl with the lantern. Raise the title and leave twelve millimeters for the spine. Marcus needs a yes or a no on stall 14 by tonight. Those are your two replies.

Lunch with Tom is at one, the call with Yuki at four, and a five kilometer run at half past six.

It is fifteen degrees with light rain until lunch. Ana's birthday is on December 20. Have a good day.`,
  },
  '2026-12-08': {
    headline: 'A holiday: **spread 16 this morning**, and life drawing at half past five.',
    events: [ev('ev-life-drawing', 'personal', '17:30', '19:00', 'Life drawing')],
    allDay: ['Immaculate Conception'],
    blocks: [{ title: 'Focus: spread 16', from: '09:30', to: '12:30', purpose: 'Finish The Lantern Keeper' }],
    people: [],
    due: [task('task-ink16', 'Ink spread 16', { estimateMinutes: 180 })],
    mail: [TERMS, INVOICE],
    parts: [
      sec('schedule', 'Your day', `- **9:30** Focus: spread 16, until 12:30
- **5:30** Life drawing, until 7

The afternoon is open.`),
      sec('mail', 'Waiting on you', '**Sofia Alonso** needs the license terms signed before Friday.'),
      sec('weather', 'Weather', '16° and partly cloudy. Dry all day.'),
    ],
  },
  '2026-12-09': {
    headline: 'Paper samples at ten and **the cover review at three**. The file goes tomorrow.',
    events: [
      ev('ev-rita', 'studio', '10:00', '11:00', 'Oficina Mendes: paper samples with Rita', { location: 'Oficina Mendes', guests: ['Rita Mendes'] }),
      ev('ev-review', 'tandem', '15:00', '15:30', 'Cover review with Petra and Yuki', { guests: ['Petra Raman', 'Yuki Tanaka'], video: true }),
      run('ev-run-wed'),
    ],
    people: [who('rita', ['Oficina Mendes: paper samples with Rita'], '10:00', 9), who('petra', ['Cover review with Petra and Yuki'], '15:00', 2), who('yuki', ['Cover review with Petra and Yuki'], '15:00', 2)],
    due: [task('task-export', 'Export the cover for the printer', { priority: 'high' })],
    mail: [TERMS, INVOICE],
    parts: [
      sec('schedule', 'Your day', `- **10:00** Paper samples with Rita at Oficina Mendes
- **3 pm** Cover review with Petra and Yuki, online
- **6:30** Run, 5 km`),
      sec('tasks', 'Due today', '**Export the cover for the printer**, after the review.'),
      sec('weather', 'Weather', '16° and clear. A good evening for the run.'),
    ],
  },
  '2026-12-10': {
    headline: '**The cover is due at noon.** The morning is set aside to finish it.',
    events: [
      ev('ev-cover-due', 'tandem', '12:00', '12:15', 'The cover is due', { busy: false }),
      ev('ev-boat', 'personal', '20:00', '22:30', 'Boat club dinner', { guests: ['Harold Finch'] }),
    ],
    blocks: [{ title: 'Focus: finish the cover', from: '09:00', to: '11:30', purpose: 'Finish The Lantern Keeper' }],
    people: [who('harold', ['Boat club dinner'], '20:00', 7)],
    due: [task('task-send-cover', 'Send the finished cover to Petra', { priority: 'urgent', dueTime: '12:00:00', timeSensitive: true })],
    mail: [TERMS, INVOICE],
    parts: [
      sec('schedule', 'Your day', `- **9:00** Focus: finish the cover, until 11:30
- **12:00** The cover is due
- **8 pm** Boat club dinner`),
      sec('tasks', 'Due today', '**Send the finished cover to Petra** by noon. The printer locks the file tomorrow.'),
      sec('weather', 'Weather', '15° and clear. Cool on the walk home from dinner.'),
    ],
  },
  '2026-12-11': {
    headline: 'The dentist at nine, **a print test at two**, and the license terms to sign.',
    events: [
      ev('ev-dentist', 'personal', '09:00', '09:45', 'Dentist'),
      ev('ev-print-test', 'studio', '14:00', '15:00', 'Print test at Oficina Mendes', { location: 'Oficina Mendes', guests: ['Rita Mendes'] }),
    ],
    people: [who('rita', ['Print test at Oficina Mendes'], '14:00', 2)],
    due: [task('task-license', 'Sign the license terms for Sofia', { priority: 'high', purpose: 'Twelve prints in the shop' })],
    mail: [TERMS, INVOICE],
    parts: [
      sec('schedule', 'Your day', `- **9:00** Dentist
- **2 pm** Print test at Oficina Mendes`),
      sec('tasks', 'Due today', '**Sign the license terms for Sofia.**'),
      sec('weather', 'Weather', '15° and cloudy.'),
    ],
  },
  '2026-12-12': {
    headline: 'A free Saturday, with **8 km** at ten.',
    events: [ev('ev-long-run', 'personal', '10:00', '11:05', 'Long run, 8 km', { busy: false })],
    people: [],
    due: [],
    mail: [INVOICE],
    parts: [
      sec('schedule', 'Your day', '**10:00** Long run, 8 km. The rest of the day is yours.'),
      sec('weather', 'Weather', '14° and light rain. Take a cap for the run.'),
    ],
  },
  '2026-12-13': {
    headline: 'Tiles with Ana at eleven, and **Dad at six**.',
    events: [
      ev('ev-tiles', 'personal', '11:00', '13:00', 'Tile museum with Ana', { guests: ['Ana Ferreira'] }),
      ev('ev-dad', 'personal', '18:00', '18:45', 'Call Dad'),
    ],
    people: [who('ana', ['Tile museum with Ana'], '11:00', 6)],
    due: [],
    mail: [INVOICE],
    parts: [
      sec('schedule', 'Your day', `- **11:00** Tile museum with Ana
- **6 pm** Call Dad`),
      sec('weather', 'Weather', '15° and clear.'),
    ],
  },
  // ── Last week, for the briefs one can step back through ──────────────
  '2026-12-04': {
    headline: 'A quiet Friday: **scan the inked spreads**, and drinks with Ana at six.',
    events: [ev('ev-lw-scan', 'studio', '10:00', '11:30', 'Scan the inked spreads'), ev('ev-lw-drinks', 'personal', '18:00', '19:30', 'Drinks with Ana')],
    parts: [sec('schedule', 'Your day', `- **10:00** Scan the inked spreads
- **6 pm** Drinks with Ana`), sec('weather', 'Weather', '16° and clear.')],
  },
  '2026-12-03': {
    headline: '**Three cover ideas** for Petra: the morning is set aside for sketches.',
    events: [ev('ev-lw-shop', 'studio', '15:00', '16:00', 'List two prints in the shop')],
    blocks: [{ title: 'Focus: cover sketches', from: '09:30', to: '12:30', purpose: 'Finish The Lantern Keeper' }],
    parts: [sec('schedule', 'Your day', `- **9:30** Focus: cover sketches
- **3 pm** List two prints in the shop`), sec('weather', 'Weather', '14° and cloudy.')],
  },
  '2026-12-02': {
    headline: 'Spread 15 in the morning, and **a run at half past six**.',
    events: [ev('ev-lw-papelaria', 'studio', '14:30', '15:15', 'Pick up ink and paper'), run('ev-lw-run-wed')],
    blocks: [{ title: 'Focus: spread 15', from: '09:30', to: '12:30', purpose: 'Finish The Lantern Keeper' }],
    parts: [sec('schedule', 'Your day', `- **9:30** Focus: spread 15
- **2:30** Pick up ink and paper
- **6:30** Run, 5 km`), sec('weather', 'Weather', '15° and dry.')],
  },
  '2026-12-01': {
    headline: 'A holiday: **a walk by the river with Ana**, then life drawing.',
    allDay: ['Restoration of Independence'],
    events: [ev('ev-lw-walk', 'personal', '11:00', '12:30', 'Walk by the river with Ana'), ev('ev-lw-drawing', 'personal', '17:30', '19:00', 'Life drawing')],
    parts: [sec('schedule', 'Your day', `- **11:00** Walk by the river with Ana
- **5:30** Life drawing`), sec('tasks', 'Due today', 'Invoice 0142 to Osei Maps falls due. Look for the payment tomorrow.'), sec('weather', 'Weather', '13° and rain.')],
  },
  '2026-11-30': {
    headline: 'A new week: **spread 14** this morning, a call with Yuki at four.',
    events: [ev('ev-lw-call-yuki', 'studio', '16:00', '16:30', 'Call with Yuki', { guests: ['Yuki Tanaka'] }), run('ev-lw-run-mon')],
    blocks: [{ title: 'Focus: spread 14', from: '09:30', to: '12:30', purpose: 'Finish The Lantern Keeper' }],
    parts: [sec('schedule', 'Your day', `- **9:30** Focus: spread 14
- **4 pm** Call with Yuki
- **6:30** Run, 5 km`), sec('weather', 'Weather', '14° and light rain.')],
  },
}

// ── Sunday's brief ───────────────────────────────────────────────────────

const WEEKLY = {
  headline: 'One thing shapes this week: **the cover is due Thursday at noon**.',
  // [day, task titles due]
  due: [
    ['2026-12-07', ['Raise the title on the cover', 'Leave 12 mm for the spine', 'Tell Marcus about stall 14']],
    ['2026-12-08', []],
    ['2026-12-09', ['Export the cover for the printer']],
    ['2026-12-10', ['Send the finished cover to Petra']],
    ['2026-12-11', ['Sign the license terms for Sofia']],
    ['2026-12-12', []],
    ['2026-12-13', []],
  ],
  parts: [
    sec('schedule', 'Today', `- **11:00** Sketching at the viewpoint
- **6 pm** Call Dad`),
    sec('review', 'Last week', 'You sent Petra **three cover ideas** and sketched chapter four. Two runs out of three.'),
    sec('week', 'The week ahead', `- **Monday**: the cover in the morning, lunch with Tom, a call with Yuki.
- **Tuesday** is a public holiday. Spread 16, then life drawing.
- **Wednesday**: paper samples with Rita, the cover review at three.
- **Thursday**: the cover is due at noon. Boat club dinner at eight.
- **Friday**: the dentist and a print test.
- The weekend has a long run, tiles with Ana and a call with Dad.`),
    sec('tasks', 'Due this week', `- **Send the finished cover to Petra** (Thursday, noon)
- The title, the spine and an answer for Marcus (Monday)
- Export the cover for the printer (Wednesday)
- Sign the license terms for Sofia (Friday)`),
    sec('goals', 'Goals this week', 'Three runs fit on Monday, Wednesday and Saturday. Sunday with Ana covers seeing a friend.'),
    sec('weather', 'The week’s weather', 'Light rain on Monday and Saturday. Mostly dry and around 15° between.'),
    sec('occasions', 'People to remember', '**Ana’s birthday** is in two weeks, on December 20.'),
  ],
  today: { events: [ev('ev-lw-sketching', 'personal', '11:00', '13:00', 'Sketching at the viewpoint'), ev('ev-lw-dad', 'personal', '18:00', '18:45', 'Call Dad')] },
  spoken: `Good morning, Sam. Here's your week.

The cover is due Thursday at noon. Monday morning is clear for it, with lunch with Tom and a call with Yuki later. Tuesday is a holiday. Wednesday has Rita in the morning and the cover review at three. Friday is the dentist and a print test.

At the weekend there is a long run, the tile museum with Ana, and a call with Dad. Enjoy your Sunday.`,
}

const WEEKLY_BEFORE = {
  day: '2026-11-29',
  headline: 'A steady week: **chapter four**, and sketches for the cover.',
  parts: [
    sec('review', 'Last week', 'The call with Petra and Yuki set the order: cover first, then chapter five.'),
    sec('week', 'The week ahead', 'A holiday on Tuesday, and three cover ideas to Petra by Thursday.'),
  ],
  spoken: 'Good morning, Sam. A steady week ahead: chapter four, and three cover ideas for Petra by Thursday.',
}

const EVENING = {
  headline: 'Tomorrow is a holiday: **spread 16**, then life drawing.',
  parts: [
    sec('review', 'How today went', 'A day on the cover, lunch with Tom and the call with Yuki.'),
    sec('schedule', 'Tomorrow', `- **9:30** Focus: spread 16
- **5:30** Life drawing`),
  ],
  spoken: 'Good evening, Sam. Tomorrow is a holiday. Spread 16 in the morning, life drawing at half past five. Sleep well.',
}

const PODCAST = {
  list: `- **The last lighthouse keeper in Porto**, from The Harbour Review.
- **One drawing a day: hands**, from The Morning Sketch.
- **A better way to mix greens**, from The Short List.`,
  lines: [
    'Good morning, Sam. Here are three things from what you follow.',
    'First, The Harbour Review visits the last lighthouse keeper in Porto. The lamp runs itself now, but one retired keeper still walks out to look at it.',
    'Second, The Morning Sketch is on hands this week. Its advice: draw the thing the hand holds before the hand.',
    'Last, a short one from The Short List: a better way to mix greens, starting from blue and yellow ochre.',
    'That is all for today. Have a good one.',
  ],
  headline: 'Three stories: **a lighthouse keeper in Porto**, drawing hands, and mixing greens.',
}

/** Lisbon, a day at a time: [condition, high, low, chance of rain, mm]. */
const WEATHER = {
  '2026-12-06': ['cloudy', 16, 11, 20, 0],
  '2026-12-07': ['light rain', 15, 11, 70, 2.4],
  '2026-12-08': ['partly cloudy', 16, 10, 10, 0],
  '2026-12-09': ['clear sky', 16, 9, 0, 0],
  '2026-12-10': ['clear sky', 15, 9, 5, 0],
  '2026-12-11': ['cloudy', 15, 10, 25, 0],
  '2026-12-12': ['light rain', 14, 11, 65, 1.8],
  '2026-12-13': ['clear sky', 15, 9, 5, 0],
}

// ── Keeping in touch ─────────────────────────────────────────────────────

/** [id, name, relationship, circle, days since, how, note, more facts] */
const CONTACTS = [
  ['i-ana', 'Ana Ferreira', 'Friend', 'Inner circle', 2, 'met', 'Coffee on the studio stairs.', { email: 'ana@ferreira.example.com', birthday: '1993-12-20' }],
  ['i-dad', 'Dad', 'Family', 'Inner circle', 8, 'call', 'Christmas flights. Dad will meet the plane.', { email: 'dad@weatherby.example.com' }],
  ['i-tom', 'Tom Fenwick', 'Friend', 'Close', 1, 'message', 'Photos from the weekend.', { email: 'tom.fenwick@example.com' }],
  ['i-harold', 'Harold Finch', 'Friend', 'Occasional', 3, 'message', 'The dinner on Thursday.', { email: 'harold@boatclub.example.com' }],
]

const PROFILE = {
  firstName: 'Sam',
  lastName: 'Weatherby',
  born: '1990-04-17',
  gender: 'they/them',
  location: 'Lisbon',
  about: 'Freelance illustrator in Graça. Finishing a picture book, and training to run 10 km by March.',
  updatedAt: null,
}

/** What matters, in Sam's words, for the Priorities card. */
const PRIORITIES = {
  month: 'Finish the cover, then start chapter five',
  week: 'The cover, to Petra by Thursday noon',
  day: 'Raise the title and leave room for the spine',
}

/** Home's cards, in order: [type, size]. */
const CARDS = [
  ['brief', 'large'],
  ['todayEvents', 'medium'],
  ['todayTasks', 'medium'],
  ['weather', 'medium'],
  ['priorities', 'medium'],
  ['importantMail', 'medium'],
  ['mailFollowUps', 'medium'],
  ['whatsGoingOn', 'large'],
  ['habitsToday', 'large'],
  ['karma', 'large'],
]

// ── Glue ─────────────────────────────────────────────────────────────────

const j = JSON.stringify

const BRIEF = `
;(() => {
  const CAL = ${j(CAL)}, PEOPLE = ${j(PEOPLE)}, DAYS = ${j(DAYS)}, WEEKLY = ${j(WEEKLY)}, BEFORE = ${j(WEEKLY_BEFORE)};
  const EVENING = ${j(EVENING)}, PODCAST = ${j(PODCAST)}, STORIES = ${j(STORIES)}, WEATHER = ${j(WEATHER)};
  const at = (day, time) => new Date(day + 'T' + time + ':00').toISOString();
  const when = (s) => at(...s.split(' '));
  const shift = (day, n) => { const d = new Date(day + 'T12:00:00'); d.setDate(d.getDate() + n); return dayOf(d) };
  const eventsOf = (day, d) => [
    ...(d.allDay ?? []).map((title, i) => ({ id: 'ev-holiday', calendarId: 'c-holidays', calendar: 'Holidays in Portugal', color: '#15803d', title, start: at(day, '00:00'), end: at(day, '23:59'), allDay: true, location: '', guests: [], organizer: '', busy: false, video: false, clash: false })),
    ...(d.events ?? []).map((e) => ({ ...CAL[e.cal], id: e.id, title: e.title, start: at(day, e.from), end: at(day, e.to), allDay: false, location: e.location ?? '', guests: e.guests ?? [], organizer: '', busy: e.busy ?? true, video: !!e.video, clash: false })),
  ];
  const weatherOf = (day, kind, week) => {
    const [c, high, low, chance, rain] = WEATHER[day] ?? WEATHER['2026-12-07'];
    return { place: 'Lisbon', temperatureUnit: '°C', windUnit: 'km/h', precipitationUnit: 'mm',
      now: kind === 'morning' ? high : null, nowCondition: kind === 'morning' ? c : '',
      condition: c[0].toUpperCase() + c.slice(1), high, low, rainChance: chance, rain, wind: 17, gusts: 29,
      sunrise: '07:40', sunset: '17:15',
      outlook: week.map((w) => { const [cc, h, l, p] = WEATHER[w.date] ?? WEATHER['2026-12-07']; return { date: w.date, condition: cc[0].toUpperCase() + cc.slice(1), high: h, low: l, rainChance: p } }) };
  };
  const personOf = (day, p) => ({ company: '', ...PEOPLE[p.key], meetings: p.meetings, nextAt: at(day, p.at), lastContact: shift(day, -p.since),
    lastNote: p.note ? { title: p.note[0], day: p.note[1], excerpt: p.note[2] } : null, waitingOnYou: false });

  // The week's goals as they stand on Monday.
  const goals = (day) => [
    { trackerId: 't-run', name: 'Run', color: '#0284c7', icon: 'run', target: '3 runs a week', value: 0, aim: 3, limit: false, from: '2026-12-07', to: '2026-12-13', standing: 'within', onPace: 0 },
    { trackerId: 't-spreads', name: 'Spreads inked', color: '#b45309', icon: 'pen', target: '24 spreads by January 29', value: 15, aim: 24, limit: false, from: '2026-10-05', to: '2027-01-29', standing: 'within', onPace: 13 },
    { trackerId: 't-prints', name: 'Prints in the shop', color: '#be123c', icon: 'palette', target: '12 prints', value: 7, aim: 12, limit: false, from: '2026-09-01', to: '2027-03-31', standing: 'within' },
  ];

  // As the app works it out (assistant/src/brief/build.rs, free_stretches):
  // 08:00 to 20:00, less what is busy and what is planned, in gaps of three
  // quarters of an hour or more.
  const freeOf = (day, x) => {
    const taken = [...(x.events ?? []).filter((e) => e.busy !== false), ...(x.blocks ?? [])].map((e) => [e.from, e.to]).sort();
    const out = []; let from = '08:00';
    for (const [a, b] of [...taken, ['20:00', '20:00']]) {
      const until = a < '20:00' ? a : '20:00';
      const minutes = (new Date(at(day, until)) - new Date(at(day, from))) / 60000;
      if (minutes >= 45) out.push({ start: at(day, from), end: at(day, until), minutes });
      if (b > from) from = b;
    }
    return out;
  };

  const digest = (kind, day, d) => {
    const week = kind === 'weekly' ? WEEKLY.due.map(([date, due]) => {
      const x = DAYS[date] ?? {};
      const events = eventsOf(date, x).filter((e) => !e.allDay);
      const met = events.filter((e) => e.busy);
      return { date: shift(date, 0), meetings: met.length, minutes: met.reduce((n, e) => n + (new Date(e.end) - new Date(e.start)) / 60000, 0), allDay: x.allDay ?? [],
        events: events.map((e) => ({ title: e.title, start: e.start, end: e.end, guests: e.guests.length, location: e.location, color: e.color })), due };
    }) : [];
    const about = kind === 'evening' ? shift(day, 1) : day;
    const x = kind === 'evening' ? DAYS[about] ?? d : d;
    return {
      kind, day, ahead: about, until: kind === 'weekly' ? shift(day, 7) : null, week, zone: 'Europe/Lisbon', madeAt: at(day, kind === 'evening' ? '20:00' : '08:00'), firstName: 'Sam',
      sections: MOCK_SECTIONS[kind],
      events: eventsOf(about, x),
      blocks: (x.blocks ?? []).map((b) => ({ title: b.title, start: at(about, b.from), end: at(about, b.to), purpose: b.purpose })),
      free: kind === 'weekly' ? [] : freeOf(about, x),
      people: (x.people ?? []).map((p) => personOf(about, p)),
      due: (x.due ?? []).map((t) => ({ ...t, due: about })),
      overdue: [], overdueCount: 0,
      done: kind === 'evening' ? [{ id: 'task-title', title: 'Raise the title on the cover', priority: 'high', purpose: 'Finish The Lantern Keeper' }] : [],
      met: kind === 'evening' ? ['13:00 Lunch with Tom', '16:00 Call with Yuki'] : [],
      karmaToday: null,
      mail: (x.mail ?? []).map((m) => ({ ...m, since: when(m.since) })),
      unreadImportant: x.mail ? 4 : 0,
      weather: weatherOf(about, kind, week),
      goals: kind === 'morning' && x.mail ? goals(about) : [],
      activeGoals: ['Finish The Lantern Keeper (Studio)', 'Twelve prints in the shop (Studio)', 'Run 10 km by March (Health)'],
      occasions: x.occasions || kind === 'weekly' ? [{ name: 'Ana Ferreira', what: 'birthday', date: '2026-12-20', lastContact: shift(day, -2), daysOver: 0, circle: 'Inner circle' }] : [],
      stories: x.stories ? STORIES.map(([storyId, title, source, url, summary]) => ({ storyId, title, source, url, summary, publishedAt: at(day, '06:10') })) : [],
      previous: null, gaps: [],
    };
  };

  const spokenOf = (d) => d.spoken ?? 'Good morning, Sam. ' + d.headline.replaceAll('**', '');
  mockBrief = function (kind, now = new Date()) {
    const day = dayOf(now);
    if (kind === 'podcast') {
      return { kind, day, headline: PODCAST.headline, parts: [{ section: null, title: 'In this episode', body: PODCAST.list }], spoken: PODCAST.lines.join('\\n\\n'),
        script: { title: 'Daily podcast, ' + day, speakers: [{ id: 'narrator', name: '' }], lines: PODCAST.lines.map((text) => ({ speaker: 'narrator', text })) },
        audio: MOCK_PODCAST_AUDIO, digest: digest('morning', day, DAYS[day] ?? DAYS['2026-12-07']) };
    }
    const d = kind === 'weekly' ? (day === BEFORE.day ? BEFORE : WEEKLY) : kind === 'evening' ? EVENING : DAYS[day] ?? DAYS['2026-12-07'];
    const today = kind === 'weekly' ? d.today ?? {} : d;
    return { kind, day, headline: d.headline, parts: d.parts, spoken: spokenOf(d), digest: digest(kind, day, today) };
  };
  mockBriefSentences = (kind = 'morning') => mockBrief(kind).spoken.split(/(?<=[.!?])\\s+/).map((s) => s.trim()).filter(Boolean);
})();
`

// The demo's own brief runs go, and these take their place. Whatever other
// runs there are stay.
const RUNS = `
;(() => {
  for (let i = runs.length - 1; i >= 0; i--) if (runs[i].brief || String(runs[i].routineId).startsWith('ro-brief')) runs.splice(i, 1);
  const now = new Date();
  const made = (id, routine, kind, at) => ({ ...mockBriefRun(id, routine, mockBrief(kind, at), at), seen: true });
  const back = (n, h, m = 0) => { const d = new Date(now); d.setDate(d.getDate() - n); d.setHours(h, m, 0, 0); return d };
  const mine = [];
  // This morning's and the weekdays before, ten days back.
  for (let n = 0; n <= 10; n++) {
    const d = back(n, 8);
    // Only days there is something written for.
    if (d <= now && d.getDay() >= 1 && d.getDay() <= 5 && (n === 0 || ${j(Object.keys(DAYS))}.includes(day(n)))) mine.push(made('run-brief-' + (n || 'today'), 'ro-brief', 'morning', d));
  }
  const sunday = back(now.getDay(), 8);
  if (sunday <= now) mine.push(made('run-brief-weekly', 'ro-brief-weekly', 'weekly', sunday));
  mine.push(made('run-brief-weekly-before', 'ro-brief-weekly', 'weekly', back(now.getDay() + 7, 8)));
  if (back(0, 6) <= now) mine.push(made('run-brief-podcast', 'ro-brief-podcast', 'podcast', back(0, 6)));
  runs.push(...mine);
  runs.sort((a, b) => b.startedAt.localeCompare(a.startedAt));

  const brief = (id, name, kind, at, days) => ({ id, name, instructions: '', trigger: { type: 'schedule', at, days }, graceMinutes: 240, enabled: true,
    kind: { type: 'brief', brief: kind, sections: MOCK_SECTIONS[kind], length: kind === 'weekly' ? 'long' : 'standard' }, delivery: { ask: false }, maxSteps: 8, createdAt: iso(30), updatedAt: iso(30) });
  if (!routines.some((r) => r.id === 'ro-brief')) routines.unshift(brief('ro-brief', 'Morning brief', 'morning', '08:00', ['mon', 'tue', 'wed', 'thu', 'fri']));
  if (!routines.some((r) => r.id === 'ro-brief-weekly')) routines.push(brief('ro-brief-weekly', 'Weekly brief', 'weekly', '08:00', ['sun']));

  // Who Sam keeps in touch with. Nobody is overdue. The Library's part
  // (notes.mjs) puts Sam's contacts in; these are only for when it is off,
  // so that the demo's own people do not show.
  if (items.some((i) => i.id === 'i-ana')) return;
  const old = new Set(items.filter((i) => i.kindId === 'k-contact').map((i) => i.id));
  for (let i = items.length - 1; i >= 0; i--) if (old.has(items[i].id)) items.splice(i, 1);
  for (let i = logs.length - 1; i >= 0; i--) if (old.has(logs[i].itemId)) logs.splice(i, 1);
  for (const [id, title, relationship, circle, since, via, note, facts] of ${j(CONTACTS)}) {
    items.push(seedItem({ id, kindId: 'k-contact', title, status: 'active', facts: { relationship, circle, ...facts }, createdAt: iso(200) }));
    logs.push({ id: 'l-' + id, itemId: id, event: 'contact', via, date: day(since), tz: 'Europe/Lisbon', note, rating: null, position: null, minutes: null, createdAt: iso(since), updatedAt: iso(since) });
  }
})();
`

const WEB = `
;(() => {
  const W = ${j(WEATHER)};
  const base = fakeWeather;
  fakeWeather = (place) => {
    const out = base(place);
    const today = isoDate(new Date());
    const days = Array.from({ length: 7 }, (_, i) => {
      const date = addDays(today, i);
      const [condition, high, low, chance, mm] = W[date] ?? W['2026-12-07'];
      return { ...out.days[0], date, condition, high, low, precipitationChance: chance, precipitation: mm, windMax: 17, windGustsMax: 29, sunrise: date + 'T07:40', sunset: date + 'T17:15' };
    });
    const d = days[0];
    return { ...out, place: 'Lisbon', days,
      current: { ...out.current, temperature: d.high, feelsLike: d.high - 1, humidity: 78, precipitation: d.precipitation ? 0.3 : 0, windSpeed: 12, windGusts: 24, condition: d.condition },
      airQuality: { current: { ...out.airQuality.current, usAqi: 28, europeanAqi: 18, aqi: 18, category: 'Good', pm25: 5.1, pm10: 9.8 }, daily: days.map((x) => ({ date: x.date, maxAqi: 22 })) } };
  };
  profile = ${j(PROFILE)};
})();
`

// Only where the demo's own are still there: the assistant's part may have
// set them already.
const PRIORITY = `
;(() => {
  if (!/BDR/.test(stated.week?.text ?? '')) return;
  const P = ${j(PRIORITIES)};
  for (const [k, text] of Object.entries(P)) stated[k] = { text, setOn: todayIso() };
})();
`

const BOARD = `
;(() => {
  const cards = ${j(CARDS)}.map(([type, size]) => ({ id: type + ':1', type, size, subject: null, days: null }));
  // \`introduced\` names every card a newer build would otherwise put on top.
  pages = { overview: { cards, introduced: ['whatsGoingOn', 'karma', 'todayEvents', 'todayTasks', 'importantMail', 'mailFollowUps', 'snoozedMail', 'readingNow', 'watchingNow', 'playingNow', 'brief', 'priorities', 'growth'], updatedAt: new Date().toISOString() } };
})();
`

/** This part of Sam's life, as `index.mjs` gathers it. */
export const part = (o = {}) => ({
  append: {
    'mock-brief.ts': BRIEF,
    'mock-db.ts': RUNS,
    'mock-web.ts': WEB,
    'mock-assistant-day.ts': PRIORITY,
    'mock-boards.ts': BOARD,
    // Sam has a recovery code, so Home does not offer to make one.
    'mock.ts': 'mockRecoverySet = true;',
  },
  answers: {},
  rewrites: [],
})

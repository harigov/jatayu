// Sam's calendars, events and meetings. See README.md for what is true of Sam.
//
// Days are counted from the Monday of the page clock's week (0 is Monday,
// December 7; -12 is Wednesday, November 25), so a lesson set on a later day
// of the week sees the same week.
//
// A lesson that shows the Wednesday cover review being added passes
// `{ review: false }`.

const P = {
  sam: ['Sam Weatherby', 'sam@studio.weatherby.example.com'],
  petra: ['Petra Raman', 'petra@tidewick.example.com'],
  yuki: ['Yuki Tanaka', 'yuki.tanaka@example.com'],
  rita: ['Rita Mendes', 'rita@oficinamendes.example.com'],
  tom: ['Tom Fenwick', 'tom.fenwick@example.com'],
  ana: ['Ana Ferreira', 'ana@ferreira.example.com'],
  harold: ['Harold Finch', 'harold@boatclub.example.com'],
}

/** [id, name, color, account or address, remote id, extra] */
const CALENDARS = [
  ['c-studio', 'Studio', '#c2410c', 'acct-google', 'primary', { areaId: 'area-studio' }],
  ['c-personal', 'Personal', '#9333ea', 'acct-fastmail', '/dav/calendars/user/sam@weatherby.example.com/personal/', {}],
  ['c-tandem', 'Tidewick Press', '#0369a1', 'acct-google', 'tidewick-press@calendar.example.com', { areaId: 'area-studio', readOnly: true }],
  ['c-holidays', 'Holidays in Portugal', '#15803d', null, 'https://holidays.example.com/portugal.ics', {}],
]

/** What the accounts offer besides the ones above. */
const OFFERED = {
  'acct-google': [['studio-building@calendar.example.com', 'Studio building', '#b45309', 'google', false]],
  'acct-fastmail': [['/dav/calendars/user/sam@weatherby.example.com/birthdays/', 'Birthdays', '#be185d', 'calDav', true]],
}

/** [day, 'HH:MM' or null for all day, minutes, id, calendar, title, extra] */
const EVENTS = [
  // The week before last: the call whose note is in Notes.
  [-12, '15:00', 31, 'ev-call-nov25', 'c-tandem', 'Call with Petra and Yuki', { organizer: 'petra', guests: ['petra', 'yuki', 'sam'], url: 'https://meet.tidewick.example.com/lantern' }],

  // Last week.
  [-7, '09:30', 180, 'ev-lw-focus-14', 'c-studio', 'Focus: spread 14'],
  [-7, '16:00', 30, 'ev-lw-call-yuki', 'c-studio', 'Call with Yuki', { guests: ['yuki'] }],
  [-7, '18:30', 40, 'ev-lw-run-mon', 'c-personal', 'Run, 5 km'],
  [-6, null, 0, 'ev-lw-holiday', 'c-holidays', 'Restoration of Independence'],
  [-6, '11:00', 90, 'ev-lw-walk', 'c-personal', 'Walk by the river with Ana', { guests: ['ana'] }],
  [-6, '17:30', 90, 'ev-lw-drawing', 'c-personal', 'Life drawing'],
  [-5, '09:30', 180, 'ev-lw-focus-15', 'c-studio', 'Focus: spread 15'],
  [-5, '14:30', 45, 'ev-lw-papelaria', 'c-studio', 'Pick up ink and paper'],
  [-5, '18:30', 40, 'ev-lw-run-wed', 'c-personal', 'Run, 5 km'],
  [-4, '09:30', 180, 'ev-lw-sketches', 'c-studio', 'Focus: cover sketches'],
  [-4, '15:00', 60, 'ev-lw-shop', 'c-studio', 'List two prints in the shop'],
  [-3, '10:00', 90, 'ev-lw-scan', 'c-studio', 'Scan the inked spreads'],
  [-3, '18:00', 90, 'ev-lw-drinks', 'c-personal', 'Drinks with Ana', { guests: ['ana'] }],
  [-2, '10:00', 55, 'ev-lw-long', 'c-personal', 'Long run, 8 km'],
  [-1, '11:00', 120, 'ev-lw-sketching', 'c-personal', 'Sketching at the viewpoint'],
  [-1, '18:00', 45, 'ev-lw-dad', 'c-personal', 'Call Dad'],

  // This week.
  [0, '09:30', 180, 'ev-focus-cover', 'c-studio', 'Focus: the cover'],
  [0, '13:00', 60, 'ev-lunch-tom', 'c-personal', 'Lunch with Tom', { location: 'Café da Graça', guests: ['tom'] }],
  [0, '16:00', 30, 'ev-call-yuki', 'c-studio', 'Call with Yuki', { guests: ['yuki'], description: 'The schedule for chapter five.' }],
  [0, '18:30', 40, 'ev-run-mon', 'c-personal', 'Run, 5 km'],
  [1, null, 0, 'ev-holiday', 'c-holidays', 'Immaculate Conception'],
  [1, '09:30', 180, 'ev-focus-16', 'c-studio', 'Focus: spread 16'],
  [1, '17:30', 90, 'ev-life-drawing', 'c-personal', 'Life drawing'],
  [2, '10:00', 60, 'ev-rita', 'c-studio', 'Oficina Mendes: paper samples with Rita', { location: 'Oficina Mendes', guests: ['rita'] }],
  [2, '15:00', 30, 'ev-review', 'c-tandem', 'Cover review with Petra and Yuki', { organizer: 'petra', guests: ['petra', 'yuki', 'sam'], location: 'Online', url: 'https://meet.tidewick.example.com/cover-review', description: 'The spine and where the title sits.' }],
  [2, '18:30', 40, 'ev-run-wed', 'c-personal', 'Run, 5 km'],
  [3, '09:00', 150, 'ev-focus-finish', 'c-studio', 'Focus: finish the cover'],
  [3, '12:00', 15, 'ev-cover-due', 'c-tandem', 'The cover is due'],
  [3, '20:00', 150, 'ev-boat', 'c-personal', 'Boat club dinner', { guests: ['harold'] }],
  [4, '09:00', 45, 'ev-dentist', 'c-personal', 'Dentist'],
  [4, '14:00', 60, 'ev-print-test', 'c-studio', 'Print test at Oficina Mendes', { location: 'Oficina Mendes' }],
  [5, '10:00', 65, 'ev-long-run', 'c-personal', 'Long run, 8 km'],
  [6, '11:00', 120, 'ev-tiles', 'c-personal', 'Tile museum with Ana', { guests: ['ana'] }],
  [6, '18:00', 45, 'ev-dad', 'c-personal', 'Call Dad'],

  // Next week.
  [7, '09:30', 180, 'ev-nx-rough5', 'c-studio', 'Focus: rough chapter five'],
  [7, '18:30', 40, 'ev-nx-run-mon', 'c-personal', 'Run, 5 km'],
  [8, '09:30', 180, 'ev-nx-focus-17', 'c-studio', 'Focus: spread 17'],
  [8, '17:30', 90, 'ev-nx-drawing', 'c-personal', 'Life drawing'],
  [9, '11:00', 30, 'ev-nx-cards', 'c-studio', 'Collect the cards from Rita', { location: 'Oficina Mendes' }],
  [9, '18:30', 40, 'ev-nx-run-wed', 'c-personal', 'Run, 5 km'],
  [10, '09:30', 180, 'ev-nx-focus-18', 'c-studio', 'Focus: spread 18'],
  [10, '16:00', 30, 'ev-nx-call-yuki', 'c-studio', 'Call with Yuki', { guests: ['yuki'] }],
  [11, '15:00', 120, 'ev-nx-pack', 'c-studio', 'Pack for the market'],
  [12, '10:00', 420, 'ev-nx-market', 'c-studio', 'Riverside winter market', { status: 'tentative', location: 'Stall 14, by the café' }],
  [13, null, 0, 'ev-nx-ana', 'c-personal', 'Ana’s birthday'],
  [13, '18:00', 45, 'ev-nx-dad', 'c-personal', 'Call Dad'],
  [13, '19:30', 150, 'ev-nx-ana-dinner', 'c-personal', 'Birthday dinner for Ana', { guests: ['ana'] }],

  // The week after: Christmas in Bristol.
  [14, '09:30', 180, 'ev-fw-focus-19', 'c-studio', 'Focus: spread 19'],
  [14, '18:30', 40, 'ev-fw-run', 'c-personal', 'Run, 5 km'],
  [15, '09:30', 180, 'ev-fw-focus-20', 'c-studio', 'Focus: spread 20'],
  [15, '17:00', 60, 'ev-fw-pack', 'c-personal', 'Pack the drawings for Dad'],
  [16, '13:00', 180, 'ev-fw-flight', 'c-personal', 'Flight to Bristol', { location: 'Lisbon airport', description: 'Dad picks me up at 4.' }],
  [18, null, 0, 'ev-fw-christmas', 'c-holidays', 'Christmas Day'],
  [19, '11:00', 90, 'ev-fw-walk', 'c-personal', 'Walk with Dad'],
]

/** The weeks further back, the same shape each time, so month view and the
 *  cards that count the past have something: [weekday, time, minutes, key, calendar, title, guest] */
const WEEKLY = [
  [0, '09:30', 180, 'focus-a', 'c-studio', 'Focus: inking'],
  [0, '18:30', 40, 'run-mon', 'c-personal', 'Run, 5 km'],
  [1, '09:30', 180, 'focus-b', 'c-studio', 'Focus: inking'],
  [1, '17:30', 90, 'drawing', 'c-personal', 'Life drawing'],
  [2, '18:30', 40, 'run-wed', 'c-personal', 'Run, 5 km'],
  [3, '09:30', 180, 'focus-c', 'c-studio', 'Focus: sketches'],
  [4, '13:00', 60, 'lunch', 'c-personal', 'Lunch with Ana', 'ana'],
  [5, '10:00', 50, 'long', 'c-personal', 'Long run, 6 km'],
  [6, '18:00', 45, 'dad', 'c-personal', 'Call Dad'],
]

// ── The Nov 25 call ──────────────────────────────────────────────────────

// The wording is that of the note in notes.mjs, which is the one shown in
// Notes; what is here stands in when that part is off. The transcript below
// bears it out.
const NOTE = {
  title: 'Call with Petra and Yuki, November 25',
  summary: 'A half hour on where the book stands. The interior is on schedule. The cover needs to be settled early in December so the printer can have it before the holidays.',
  decisions: [
    'The finished cover is due Thursday, December 10, at noon.',
    'Chapter five can wait until after the cover.',
    'Yuki keeps the schedule and sends changes by mail.',
  ],
  actions: [
    'Sam: finish sketching chapter four.',
    'Sam: send three cover ideas before Sales meets.',
    'Petra: take the ideas to Sales.',
    'Yuki: send the spine width once the paper is chosen.',
  ],
}

/** [speaker, text]: 0 is Sam, 1 Petra, 2 Yuki. */
const SAID = [
  [1, 'Thank you both for making the time. Shall we start with where the inside pages are?'],
  [0, 'Twelve of the twenty-four spreads are inked, and chapter four is nearly sketched.'],
  [2, 'Then the interior is on schedule. Nothing there worries me.'],
  [0, 'I was going to start chapter five next week. Should the cover come first?'],
  [1, 'Yes. Five can wait until after the cover.'],
  [2, 'The printer needs the cover locked before the holidays. That means we settle it early in December.'],
  [1, 'Then let us say December 10, at noon.'],
  [0, 'December 10 is fine. Is that the finished cover, or one I can still touch up?'],
  [2, 'Finished. After that we can only fix a typo.'],
  [1, 'Before that I would like to show Sales some ideas. Could you send three?'],
  [0, 'I’ll send three before they meet. Rough ones, if that’s all right.'],
  [1, 'Rough is perfect. I’ll take them in and tell you which one they pick.'],
  [1, 'I want a child to see the lantern first, from across the shop.'],
  [0, 'Then the sky should stay quiet. A deep harbor blue, and the warm light in the middle.'],
  [0, 'Do you know how wide the spine will be?'],
  [2, 'Not until the paper is chosen. I’ll send you the width as soon as it is.'],
  [0, 'Good. I’ll leave room for it and adjust.'],
  [2, 'I keep the schedule, so if a date moves you’ll have it from me by mail.'],
  [1, 'Lovely. I think that’s everything. Thank you, both.'],
]

const PAST_TITLES = [
  'Call with Yuki', 'Schedule check with Yuki', 'Lantern Keeper kickoff', 'Sofia: calendar prints', 'Nadia: the four maps',
  'Marcus: the winter market', 'Rita: paper and inks', 'Sketch review with Petra', 'Chapter two walkthrough',
  'Ana: studio share', 'Chapter three walkthrough', 'Harold: the boat club poster', 'Spring list with Petra',
]

// ── Who Sam knows, for a meeting's brief ─────────────────────────────────

const PEOPLE = {
  petra: 'Art director at Tidewick Press. Asked this morning for the finished cover by Thursday noon.',
  yuki: 'Book designer at Tidewick Press. Keeps the schedule for The Lantern Keeper.',
  rita: 'The printer, at Oficina Mendes. Bringing paper samples.',
  tom: 'Old friend. Sent photos from the weekend.',
  ana: 'Friend, a designer in your studio building. Birthday December 20.',
  harold: 'From the boat club. Holds the usual table.',
}

/** By event title: what the brief says, what is open, what it drew on. */
const BRIEFS = {
  'Cover review with Petra and Yuki': {
    summary: 'Agree the spine and how high the title sits before you finish the cover.',
    open: ['You owe Petra the finished cover by Thursday at noon'],
    context: ['Petra’s team picked cover B, the girl with the lantern, without gold foil.', 'The title should sit higher, with 12 mm left for the spine.'],
    sources: [['mail', 'th-cover', 'The cover: which one do we take forward?'], ['note', 'note-cover', 'The Lantern Keeper: cover notes'], ['meeting', 'rec-done', 'Call with Petra and Yuki, November 25']],
  },
  'Call with Yuki': {
    summary: 'Confirm the dates for chapter five.',
    open: [],
    context: ['Chapter four is sketched and chapter five starts next week. Yuki says there is no rush on five before the holidays.'],
    sources: [['mail', 'th-schedule', 'Re: the picture book schedule'], ['meeting', 'rec-done', 'Call with Petra and Yuki, November 25']],
  },
  'Lunch with Tom': { summary: 'Lunch at Café da Graça.', open: [], context: ['Tom’s ferry photo came out best. The rest are in the shared album.'], sources: [['mail', 'th-photos', 'Photos from the weekend']] },
  'Oficina Mendes: paper samples with Rita': { summary: 'Choose a paper for the prints and the cards.', open: [], context: ['You have 40 cards to print by December 15.'], sources: [['note', 'note-paper', 'Paper samples from Rita']] },
  'Boat club dinner': { summary: 'Dinner at the usual table.', open: ['Harold wants to know if you’re bringing somebody', 'Ask Harold to borrow a folding table'], context: [], sources: [['mail', 'th-boat', 'Boat club dinner, Thursday at 8']] },
  'Tile museum with Ana': { summary: 'A new show, then lunch.', open: [], context: ['Ana’s birthday is December 20.'], sources: [['mail', 'th-tiles', 'Sunday at the tile museum?']] },
}

// ── Glue ─────────────────────────────────────────────────────────────────

/** Declarations for the start of each appended block. */
const TIMES = `
  const at = (day, time) => {
    const d = new Date()
    d.setDate(d.getDate() - ((d.getDay() + 6) % 7) + day)
    const [h, m] = (time ?? '00:00').split(':').map(Number)
    d.setHours(h, m, 0, 0)
    return d
  }
  const ymd = (d) => d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0') + '-' + String(d.getDate()).padStart(2, '0')
`

const json = JSON.stringify

/** This part of Sam's life, as `index.mjs` gathers it. */
export const part = (o = {}) => {
  const events = EVENTS.filter((e) => o.review !== false || e[3] !== 'ev-review')
  return {
    append: {
      'mock-db.ts': `
;(() => {${TIMES}
  const P = ${json(P)}
  const stamp = at(-1, '09:00').toISOString()
  calendars.length = 0
  for (const [id, name, color, account, remote, extra] of ${json(CALENDARS)}) {
    calendars.push({
      id, name, color,
      origin: account
        ? { type: 'account', accountId: account, remoteId: remote, remoteName: name, source: account === 'acct-google' ? 'google' : 'calDav' }
        : { type: 'url', url: remote },
      provider: account === 'acct-google' ? 'google' : 'other',
      visible: true, refreshMinutes: account ? 15 : 1440, lastSyncedAt: new Date().toISOString(),
      isDefault: false, readOnly: !account, createdAt: at(-60).toISOString(), updatedAt: stamp,
      events: 0, access: account && !extra.readOnly ? 'writable' : 'readOnly',
      ...extra,
    })
  }
  const list = ${json(events)}
  const weekly = ${json(WEEKLY)}
  for (let week = -6; week <= -2; week++)
    for (const [weekday, time, minutes, key, cal, title, guest] of weekly) {
      // November 25 has the call with Petra and Yuki instead of the evening run.
      if (week * 7 + weekday === -12) continue
      list.push([week * 7 + weekday, time, minutes, 'ev-w' + -week + '-' + key, cal, title, guest ? { guests: [guest] } : {}])
    }
  events.length = 0
  for (const [day, time, minutes, id, calendarId, title, extra = {}] of list) {
    const start = at(day, time)
    const end = time ? new Date(start.getTime() + minutes * 60000) : at(day + 1)
    const { guests = [], organizer, ...rest } = extra
    events.push({
      id, calendarId, uid: id + '@example.com', title, description: '', location: '',
      start: start.toISOString(), end: end.toISOString(), localDate: ymd(start), endDate: ymd(start),
      tz: Intl.DateTimeFormat().resolvedOptions().timeZone, allDay: !time, status: 'confirmed',
      organizer: organizer ? P[organizer][0] : '', url: '', busy: !!time, own: organizer ? false : true, updatedAt: stamp,
      ...(guests.length ? {
        attendees: guests.map((g) => P[g][0]),
        guests: guests.map((g) => ({ name: P[g][0], email: P[g][1], response: g === 'sam' && id === 'ev-review' ? 'needsAction' : 'accepted' })),
      } : {}),
      ...rest,
    })
  }
  // Meeting notes are on, with the recognizer on this computer.
  modelSettings.speech = { transcriber: { type: 'local', model: 'parakeetV3' } }
})()
`,
      // The demo writes three series of its own as this module loads.
      'mock-calendar.ts': `
;(() => {
  for (const key of [...mockSeries.keys()]) dropMockSeries(key)
  const remote = (id, accountId) => calendars.filter((c) => c.origin.accountId === accountId).map((c) => ({
    remoteId: c.origin.remoteId, name: c.name, color: c.color, source: c.origin.source, writable: !c.readOnly, subscribed: true, calendarId: c.id,
  }))
  const offered = ${json(OFFERED)}
  for (const [accountId, list] of [['acct-google', googleRemoteCalendars], ['acct-fastmail', fastmailRemoteCalendars]]) {
    list.length = 0
    list.push(...remote(null, accountId), ...offered[accountId].map(([remoteId, name, color, source, writable]) => ({ remoteId, name, color, source, writable, subscribed: false, calendarId: null })))
  }
})()
`,
      'mock-meetings.ts': `
;(() => {${TIMES}
  const NOTE = ${json(NOTE)}
  const said = ${json(SAID)}
  const tz = Intl.DateTimeFormat().resolvedOptions().timeZone
  const startedAt = at(-12, '15:00').toISOString()
  const endedAt = at(-12, '15:31').toISOString()
  const words = (text) => ({ type: 'text', text })
  const heading = (text) => ({ type: 'heading', attrs: { level: 2 }, content: [words(text)] })
  const bullets = (items) => ({ type: 'bulletList', content: items.map((t) => ({ type: 'listItem', content: para(t) })) })
  Object.assign(doneNote, {
    id: 'note-nov25', title: NOTE.title, createdAt: endedAt, updatedAt: endedAt,
    body: { type: 'doc', content: [
      heading('Summary'), ...para(NOTE.summary),
      heading('Decisions'), bullets(NOTE.decisions),
      heading('To do'), bullets(NOTE.actions),
    ] },
  })
  let ms = 4000
  const segments = said.map(([speaker, text], i) => {
    const startMs = ms
    const endMs = startMs + text.split(' ').length * 420
    // The lines are the gist of each turn, spread over the half hour.
    ms = endMs + 82000 + (i % 3) * 9000 // about half an hour in all
    return { startMs, endMs, speaker, text }
  })
  // After the other parts have had their turn at this module, so the
  // transcript and recording are these and not a shorter stand-in.
  queueMicrotask(() => {
  transcripts.clear()
  transcripts.set('note-nov25', {
    id: 'tr-done', noteId: 'note-nov25', recordingId: 'rec-done', language: 'en', backend: 'local',
    speakers: [
      { key: 0, label: 'Sam Weatherby', how: { type: 'owner' } },
      { key: 1, label: 'Petra Raman', email: 'petra@tidewick.example.com', voiceprintId: 'vp-petra', how: { type: 'matched', score: 0.91 } },
      { key: 2, label: 'Yuki Tanaka', email: 'yuki.tanaka@example.com', how: { type: 'named' } },
    ],
    segments, createdAt: endedAt, updatedAt: endedAt,
  })
  const ref = (e) => ({
    calendarId: e.calendarId, uid: e.uid, title: e.title, start: e.start, end: e.end, tz,
    organizer: e.organizer, attendees: e.attendees ?? [], guests: e.guests ?? [], joinUrl: e.url,
    calendarName: ${json(Object.fromEntries(CALENDARS.map((c) => [c[0], c[1]])))}[e.calendarId] ?? '',
  })
  // Taking notes in the demo names the event it was started from.
  sampleEvent = (over = {}) => {
    const e = events.find((x) => x.id === over.uid) ?? events.find((x) => x.id === 'ev-review' || x.id === 'ev-call-yuki')
    return { ...ref(e), ...Object.fromEntries(Object.entries(over).filter(([, v]) => v !== undefined)) }
  }
  recordings = [{
    id: 'rec-done',
    event: { ...ref(events.find((x) => x.id === 'ev-call-nov25')) },
    title: NOTE.title, startedAt, endedAt, stage: { type: 'done' }, templateId: 'tpl-default',
    automatic: false, chunks: [], partial: [], noteId: 'note-nov25', updatedAt: endedAt,
  }]
  })
  settings = { ...settings, enabled: true, vocabulary: ['Tidewick Press', 'Oficina Mendes', 'gouache'] }
  for (const m of speechModels) if (m.id === 'speechKit' || m.id === 'parakeetV3') m.installed = true
  Object.assign(voiceprints[1], { name: 'Petra Raman', email: 'petra@tidewick.example.com' })
})()
`,
      'mock-meeting-brief.ts': `
;(() => {
  const P = ${json(P)}
  const BRIEFS = ${json(BRIEFS)}
  for (const k of Object.keys(BACKGROUND)) delete BACKGROUND[k]
  for (const [who, line] of Object.entries(${json(PEOPLE)})) BACKGROUND[P[who][1]] = { line }
  for (const k of Object.keys(WRITTEN)) delete WRITTEN[k]
  Object.assign(WRITTEN, BRIEFS)
  const plain = make
  make = (ev, tasks) => {
    const b = plain(ev, tasks)
    const own = (BRIEFS[ev.title]?.sources ?? []).map(([kind, id, title]) => ({ kind, id, title }))
    b.sources = [b.sources[0], ...own, ...b.sources.filter((s) => s.kind === 'task')]
    b.gaps = []
    return b
  }
})()
`,
      'mock-growth.ts': `
;(() => {
  Object.assign(TALK, { minutes: 31, speakers: 3, yourShare: 0.38, yourWords: 1540, theirWords: 2510, yourQuestions: 6, theirQuestions: 9, longestMinutes: 1.8 })
  const voice = (key, name, words, share, pace, medianDb) => ({ key, name, you: key === 0, words, share, pace, level: { medianDb, lowDb: medianDb - 4, highDb: medianDb + 4, lines: 40, ...(key === 0 ? { usualDb: -24 } : {}) } })
  VOICES.length = 0
  VOICES.push(voice(0, 'Sam Weatherby', 1540, 0.38, 142, -23), voice(1, 'Petra Raman', 1380, 0.34, 158, -27), voice(2, 'Yuki Tanaka', 1130, 0.28, 149, -28))
})()
`,
      'mock-speaking.ts': `
;(() => {
  PAST_TITLES.length = 0
  PAST_TITLES.push(...${json(PAST_TITLES)})
  const plain = observation
  observation = (noteId) => {
    const o = plain(noteId)
    if (noteId === 'note-nov25') {
      o.values['meetings.share'].value = 38
      o.values['meetings.minutes'].value = 13
    }
    return o
  }
})()
`,
    },
    answers: {},
    rewrites: [
      ['n-meeting-done', 'note-nov25'],
      ['Design sync', 'Call with Petra and Yuki, November 25', /mock-speaking/],
      ['Design sync', 'Cover review', /mock-meetings/],
      ['Petra — Work', 'Tidewick Press', /mock-meetings/],
      ['Petra Iyer', 'Petra Raman', /mock-(meetings|speaking|growth)/],
      ['Sam Okafor', 'Yuki Tanaka', /mock-meetings/],
      ['Wednesday 16 September', 'Wednesday, November 25', /mock-meetings/],
    ],
  }
}

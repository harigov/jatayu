// What the lesson on meeting notes (lessons/meetings.mjs) stages of its own,
// over Sam's life in capture/sam/: Wednesday's cover review with Petra and
// Yuki, from the question saved for it to the answer found in it on Friday.
// Rita, the printer, is invited too and does not come: with two people left to
// choose from, Jatayu cannot tell whose the second voice is, and asks. With
// one left it would guess (crates/jatayu-core/src/meeting/identify.rs).
// The cards are PanelCard's JSON as the shell lays them out
// (crates/jatayu-app/src/offers/card.rs, recordcard.rs, notescard.rs); the
// note follows the template Jatayu comes with
// (crates/jatayu-core/src/meeting/template.rs).

const S = JSON.stringify

export const TITLE = 'Cover review with Petra and Yuki'
/** The question the whole lesson follows. */
export const QUESTION = 'Ask how many copies I get'
/** What Sam writes down during the call, in Petra's words. */
export const LINE = '“Let the light fall on the title.”'
/** Mid-call every other voice is “Others” (meeting/live.rs), so it asks for no
 *  one by name. */
export const ASK = 'What did they say about the spine?'
const HEARD = 'Leave 12 mm for it, and keep the face and the lantern clear of the fold.'
export const LATER = 'What did Petra say about my copies?'

// ── The call ─────────────────────────────────────────────────────────────

/** [minute, speaker, text]: 0 is Sam, 1 Petra, 2 Yuki. */
const SAID = [
  [0.1, 1, 'Hello, both. I have the cover open. Shall we start with the title?'],
  [0.6, 0, 'I’ve raised it, so it sits above the lantern now. Can you see it?'],
  [1.4, 1, 'I can. It’s better already. It needs to belong to the picture a little more.'],
  [2.3, 0, 'It’s white at the moment. Would you go warmer?'],
  [3.2, 1, 'Yes. Let the light fall on the title. Then it’s part of the night.'],
  [4.5, 0, 'I can try it in pale yellow tonight, and send you both a picture.'],
  [6.0, 2, 'Can I ask about the spine? Leave 12 mm for it, and keep the face and the lantern clear of the fold.'],
  [7.8, 0, '12 mm. Is that with the paper you’ve chosen?'],
  [8.9, 2, 'Yes, the paper is settled. I’ll check the fold on the proof on Friday.'],
  [11.2, 1, 'And the finished cover comes to us tomorrow at noon?'],
  [12.4, 0, 'Tomorrow at noon.'],
  [15.7, 0, 'One thing I keep forgetting to ask. How many copies do I get?'],
  [16.6, 1, 'Twenty. They’ll reach you in March, when the book is printed.'],
  [17.9, 1, 'I need an address for them by Friday, though.'],
  [18.8, 0, 'I’ll send you one.'],
  [22.4, 2, 'Then I have everything I need. Thank you, both.'],
]

/** Code writes this at the top of every meeting note, whatever the template. */
const DETAILS = [
  ['When', 'Wednesday, December 9, 2026, 15:00–15:30 (Europe/Lisbon)'],
  ['Calendar', 'Tidewick Press'],
  ['Organizer', 'Petra Raman'],
  ['Spoke', 'Sam Weatherby, Petra Raman, Unknown 1'],
  ['Also invited', 'Yuki Tanaka, Rita Mendes (no answer)'],
  ['Join link', 'https://meet.tidewick.example.com/cover-review'],
]

const NOTE = {
  title: TITLE,
  body: [
    ['ul', DETAILS.map(([what, is]) => [[`${what}: `, 1], [is]])],
    ['h', 'The title and the spine'],
    ['ul', [
      [['Decided: ', 1], ['the title goes pale yellow, as if the light falls on it.']],
      [['Decided: ', 1], ['12 mm for the spine. The face and the lantern stay clear of the fold.']],
      [['The finished cover is due tomorrow, December 10, at noon.']],
    ]],
    ['h', 'Your copies of the book'],
    ['ul', [
      [['Decided: ', 1], ['you get twenty copies, in March, when the book is printed.']],
      [['Petra needs an address for them.']],
    ]],
    ['h', 'Next steps'],
    ['ul', [
      [['Sam Weatherby: ', 1], ['send Petra an address for the twenty copies, by Friday, December 11.']],
      [['Sam Weatherby: ', 1], ['send a picture of the title in pale yellow, tonight.']],
      // A step is never given to a voice with no name (prompt.rs, settle_owners).
      [['Unassigned: ', 1], ['check the fold on the proof, by Friday, December 11.']],
    ]],
    ['h', 'Your notes'],
    ['ul', [[['3 min', 1], [` ${LINE}`]]]],
  ],
}

/** The same call from another template: what “Rewrite summary…” brings. */
export const SHORT = 'Publisher calls'
const REWRITTEN = `${DETAILS.map(([what, is]) => `- **${what}:** ${what === 'Spoke' ? 'Sam Weatherby, Petra Raman, Yuki Tanaka' : what === 'Also invited' ? 'Rita Mendes (no answer)' : is}`).join('\n')}

## Dates
- **Thursday, December 10, noon:** the finished cover
- **Friday, December 11:** an address for your copies
- **March:** the book is printed

## What I get
Twenty copies, when the book is printed.

## What I promised
- Send Petra an address for the copies
- Send a picture of the title in pale yellow

## Your notes

- **3 min** ${LINE}`

/** Share of the words, pace, level: they add up to one 28-minute call. */
const VOICES = [
  { key: 0, name: 'Sam Weatherby', you: true, words: 1600, share: 0.41, pace: 146, level: { medianDb: -24, lowDb: -28, highDb: -19, lines: 40, usualDb: -24 } },
  { key: 1, name: 'Petra Raman', you: false, words: 1330, share: 0.34, pace: 158, level: { medianDb: -27, lowDb: -31, highDb: -23, lines: 40 } },
  { key: 2, name: 'Unknown 1', you: false, words: 970, share: 0.25, pace: 149, level: { medianDb: -28, lowDb: -32, highDb: -24, lines: 40 } },
]
const TALK = { minutes: 28, speakers: 3, yourShare: 0.41, yourWords: 1600, theirWords: 2300, yourQuestions: 4, theirQuestions: 5, longestMinutes: 1.4 }

// ── The app's half ───────────────────────────────────────────────────────

const TEMPLATES = `
;(() => {
  const mine = [
    ['tpl-default', 'Meeting notes', ${S(`## {{topics}}
One section per topic that was discussed, most important first. Under each, short bullets that start with the point. What was settled as "Decided: ...", and what was left open as "Open: ...".

## Next steps
One bullet per thing someone took on, as "- **Name:** what they will do, by when".
`)}],
    ['tpl-publisher', ${S(SHORT)}, ${S(`## Dates
Every date anybody named, soonest first, and what it is for.

## What I get
Money, copies and rights: only what was agreed.

## What I promised
One line for each thing I said I would do.
`)}],
    ['tpl-shops', 'Shop visits', ${S(`## What they want
Which prints or cards, how many, and by when.

## Prices
What we agreed, and what is still open.

## Next visit
`)}],
  ]
  const old = templates.filter((t) => !t.uses.includes('meetings'))
  const like = templates[0]
  templates = [...mine.map(([id, name, body]) => ({ ...like, id, name, body, title: '', tags: [], uses: ['meetings'] })), ...old]
})();
`

const MEETINGS = `
;(() => {
  const day = (hm) => { const d = new Date(); d.setDate(d.getDate() - ((d.getDay() + 6) % 7) + 2); const [h, m] = hm.split(':'); d.setHours(+h, +m, 0, 0); return d.toISOString() }
  settings = { ...settings, enabled: false, voiceprints: true }
  // Your own voice goes by the name in your profile.
  voiceprints[0].name = 'Sam Weatherby'
  // After Sam's own life has had its turn at this module.
  queueMicrotask(() => queueMicrotask(() => {
    recordings.push({
      id: 'rec-dec9', title: ${S(TITLE)}, startedAt: day('15:00'), endedAt: day('15:28'), stage: { type: 'done' }, templateId: 'tpl-default',
      event: sampleEvent({ uid: 'ev-review' }), automatic: false, chunks: [], partial: [], noteId: 'note-dec9', updatedAt: day('15:31'),
      notes: [{ atMs: 200000, text: ${S(LINE)} }],
    })
    transcripts.set('note-dec9', {
      id: 'tr-dec9', noteId: 'note-dec9', recordingId: 'rec-dec9', language: 'en', backend: 'local',
      speakers: [
        { key: 0, label: 'Sam Weatherby', how: { type: 'owner' } },
        { key: 1, label: 'Petra Raman', email: 'petra@tidewick.example.com', voiceprintId: 'vp-petra', how: { type: 'matched', score: 0.91 } },
        { key: 2, label: 'Unknown 1', how: { type: 'unknown' } },
      ],
      segments: ${S(SAID)}.map(([min, speaker, text]) => ({ startMs: Math.round(min * 60000), endMs: Math.round(min * 60000) + text.split(' ').length * 400, speaker, text })),
      createdAt: day('15:31'), updatedAt: day('15:31'),
    })
  }))
  // For the lesson: the switches as it needs them, and a call being recorded.
  window.__jlMeet = {
    set: (over) => { settings = { ...settings, ...over } },
    // Naming a voice while voices are matched keeps it (domains/transcripts.rs).
    learn: () => { voiceprints.push({ ...voiceprints[1], id: 'vp-yuki', name: 'Yuki Tanaka', email: 'yuki.tanaka@example.com', samples: 1, updatedAt: new Date().toISOString() }) },
    // It has no hour to stop at until the event is over and both sides are
    // quiet (crates/jatayu-app/src/capture/autostop.rs).
    capture: (over) => {
      activeCapture = over && { recordingId: 'rec-dec9', title: ${S(TITLE)}, automatic: false, elapsedMs: 0, micLevel: 0.2, systemLevel: 0.55, systemSilentMs: 0, systemUnavailable: null, autoStopAt: null, ...over }
      emitStatus()
    },
  }
})();
`

const NOTES = `
;(() => {
  const day = (hm) => { const d = new Date(); d.setDate(d.getDate() - ((d.getDay() + 6) % 7) + 2); const [h, m] = hm.split(':'); d.setHours(+h, +m, 0, 0); return d.toISOString() }
  const run = ([text, bold]) => ({ type: 'text', text, ...(bold ? { marks: [{ type: 'bold' }] } : {}) })
  const block = ([kind, a]) => kind === 'h'
    ? { type: 'heading', attrs: { level: 2 }, content: [run([a])] }
    : { type: 'bulletList', content: a.map((runs) => ({ type: 'listItem', content: [{ type: 'paragraph', content: runs.map(run) }] })) }
  notes.push({
    id: 'note-dec9', title: ${S(NOTE.title)}, body: { type: 'doc', content: ${S(NOTE.body)}.map(block) }, tags: ['lantern', 'meeting'], pinned: false,
    purpose: { type: 'goal', id: 'goal-lantern' }, origin: 'meeting', createdAt: day('15:31'), updatedAt: day('15:31'), attachments: [],
  })
})();
`

const DB = `
;(() => {
  const day = (n) => { const d = new Date(); d.setDate(d.getDate() - ((d.getDay() + 6) % 7) + n); return d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0') + '-' + String(d.getDate()).padStart(2, '0') }
  // Rita is asked to the review here, and has not answered.
  const review = events.find((e) => e.id === 'ev-review')
  review.attendees.splice(2, 0, 'Rita Mendes')
  review.guests.splice(2, 0, { name: 'Rita Mendes', email: 'rita@oficinamendes.example.com', response: 'needsAction' })
  tasks.push(seedTask({ id: 'task-copies', title: ${S(QUESTION)}, dueDate: day(2), sortOrder: -1, notes: '' }))
  // What accepting the step on the notes card makes.
  window.__jlTask = () => {
    const t = tasks.find((x) => x.id === 'task-copies')
    if (t) Object.assign(t, { status: 'done', completedAt: new Date().toISOString() })
    tasks.push(seedTask({ id: 'task-address', title: 'Send Petra an address for the twenty copies', projectId: 'proj-lantern', dueDate: day(4), sortOrder: -1, notes: '' }))
  }
  // By Friday, what was due before it is done.
  window.__jlFriday = () => {
    for (const t of tasks) if (t.dueDate && t.dueDate < day(4) && t.status !== 'done') Object.assign(t, { status: 'done', completedAt: t.dueDate + 'T17:00:00Z' })
  }
})();
`

/** By Wednesday Sam has said no to what was suggested on Monday, and answered
 *  the one question. */
const IDEAS = `
;(() => { for (const p of proposals) if (p.kind === 'task' || p.kind === 'block') p.outcome = { type: 'declined', at: p.madeAt, reason: { type: 'notNow' } } })();
`
const NOTICES = `
;(() => { const was = seed; seed = function () { const s = was(); s.log = s.log.filter((n) => n.seen); return s } })();
`

/** Wednesday, forty minutes before the call. */
export const OPEN = {
  section: 'todo',
  now: '2026-12-09T14:20:00Z',
  wait: 3500,
  append: { 'mock-templates.ts': TEMPLATES, 'mock-meetings.ts': MEETINGS, 'mock.ts': NOTES, 'mock-db.ts': DB, 'mock-proposals.ts': IDEAS, 'mock-notices.ts': NOTICES },
  // Timers for midnight are kept, so that `turnTo` can let it pass.
  init: `(() => {
    // The chat dragged as wide as a close picture of it.
    try { localStorage.setItem('jatayu:assistant-width', '760') } catch {}
    const later = window.setTimeout
    window.setTimeout = (f, ms, ...a) => {
      if (ms > 9 * 3600e3 && ms < 10 * 3600e3) (window.__jlMidnight ??= []).push(f)
      return later(f, ms, ...a)
    }
  })()`,
  answers: {
    // The bird off (a real setting): in a browser with no graphics card a
    // picture with it in takes the better part of a minute.
    agent_settings: 'async (a, was) => ({ ...(await was()), companion: null })',
    // The window is not a Mac's, so Settings does not say it is.
    device_speech: 'async (a, was) => ({ ...(await was()), device: "computer" })',
    talk_stats: `async (args, was) => (args.noteId === 'note-dec9' ? ${S(TALK)} : was())`,
    meeting_voices: `async (args, was) => (args.noteId === 'note-dec9' ? ${S(VOICES)}.map((v) => (v.key === 2 && window.__jlNamed ? { ...v, name: 'Yuki Tanaka' } : v)) : was())`,
    name_speaker: `async (args, was) => { window.__jlNamed = true; window.__jlMeet.learn(); return was() }`,
    meeting_speaking: `async (args, was) => {
      if (args.noteId !== 'note-dec9') return was()
      const v = (value, method) => ({ value, method })
      return { leftOut: false, eloquence: null, rateFirst: false, scoring: false, observation: {
        origin: { kind: 'transcript', id: 'tr-dec9' }, at: '2026-12-09T15:31:00Z', tz: 'Europe/Lisbon', localDate: '2026-12-09',
        values: { 'meetings.pace': v(146, 'voiced.1'), 'meetings.pauses': v(16, 'voiced.1'), 'meetings.loudness': v(-24, 'speech.1'), 'meetings.loudness_range': v(9, 'speech.1'), 'meetings.minutes': v(11, 'voiced.1'), 'meetings.share': v(41, 'words.1') },
        context: { mic: { type: 'text', value: 'Headset microphone' } }, projector: 1, originUpdatedAt: '2026-12-09T15:31:00Z' } }
    }`,
    rewrite_meeting_note: `async () => ${S(REWRITTEN)}`,
  },
}

/** Another day: what was due before it done, and midnight gone by. */
export async function turnTo(t, when) {
  await t.page.context().clock.setFixedTime(when)
  await t.eval(async () => {
    window.__jlFriday()
    for (const f of window.__jlMidnight ?? []) f()
    await (await window.__jl.mod('/src/lib/todo/todo.svelte.ts')).todo.refresh()
    await (await window.__jl.mod('/src/lib/assistant/proposals.svelte.ts')).proposals.refresh(true)
    await (await window.__jl.mod('/src/lib/shell/glance.svelte.ts')).glance.refresh()
  })
}

// ── The cards ────────────────────────────────────────────────────────────

const PETRA = { name: 'Petra Raman', email: 'petra@tidewick.example.com', status: 'accepted', organizer: false, you: false }
const YUKI = { name: 'Yuki Tanaka', email: 'yuki.tanaka@example.com', status: 'accepted', organizer: false, you: false }
const RITA = { name: 'Rita Mendes', email: 'rita@oficinamendes.example.com', status: 'needsAction', organizer: false, you: false }
const act = (id, label, icon, primary = false) => ({ id, label, icon, primary, danger: false })
const item = (text, more = {}) => ({ text, ...more })

/** A minute before. */
export const beforeCard = () => ({
  id: 'event:ev-review', owner: 'meeting', kind: 'meeting', tone: 'neutral', kicker: 'Meeting · in 1 min', title: TITLE, meter: false, busy: false,
  blocks: [
    { type: 'event', title: TITLE, when: '15:00–15:30', date: 'Today', place: 'Online', calendar: 'Tidewick Press', people: [PETRA, YUKI, RITA] },
    { type: 'people', heading: 'Who’s coming', folded: false, people: [
      { ...PETRA, detail: 'Art director at Tidewick Press.' },
      { ...YUKI, detail: 'Book designer. Keeps the dates.' },
      { ...RITA, detail: 'Printer at Oficina Mendes.' },
    ] },
    { type: 'list', heading: 'To raise', folded: false, items: [item(QUESTION, { detail: 'with Petra', check: { action: 'done:task-copies', done: false } })] },
    { type: 'list', heading: 'Worth covering', folded: false, items: [item('You owe Petra the finished cover by Thursday at noon')] },
    { type: 'list', heading: 'Context', folded: true, items: [item('Petra’s team picked cover B, the girl with the lantern, without gold foil.')] },
  ],
  actions: [act('take', 'Start recording', 'mic'), act('join', 'Join & start recording', 'join', true), act('notNow', 'Not now', 'close')],
})

/** While it records. sinceMs is when it began; the card counts from there. */
export const recordingCard = (sinceMs, { notes = [], asks = [], busy = false } = {}) => ({
  id: 'recording:rec-dec9', owner: 'recording', kind: 'meeting', tone: 'listening', kicker: 'Taking notes', title: TITLE, meter: true, busy: false,
  blocks: [
    { type: 'clock', sinceMs },
    ...(notes.length ? [{ type: 'list', heading: 'Your notes', folded: false, items: notes.map(([text, at]) => item(text, { detail: at })) }] : []),
    ...(asks.length ? [{ type: 'conversation', turns: asks.flatMap(([q, a]) => [{ who: 'you', text: q, pending: false }, { who: 'assistant', text: a ?? '', pending: a == null }]) }] : []),
    { type: 'input', id: 'note', placeholder: 'Add a note…', submit: 'Add', multiline: false, suggestions: [], tucked: true, busy, modes: [
      { id: 'note', label: 'Note', placeholder: 'Add a note…', submit: 'Add' },
      { id: 'ask', label: 'Ask', placeholder: 'Ask about the meeting so far…', submit: 'Ask' },
    ] },
  ],
  actions: [act('stop', 'Stop', 'stop', true), act('mute', 'Mute', 'micOff'), act('renew', 'New note', 'noteNew')],
})
export const ANSWER = HEARD

/** Afterwards. */
export const notesCard = (state = 'pending') => ({
  id: 'notes:rec-dec9', owner: 'notes', kind: 'notes', tone: 'neutral', kicker: 'Meeting notes', title: TITLE, meter: false, busy: false,
  blocks: [
    // The first two lines of what was written (glance, pipeline/drivers.rs).
    { type: 'note', title: TITLE, excerpt: 'Decided: the title goes pale yellow, as if the light falls on it.\nDecided: 12 mm for the spine. The face and the lantern stay clear of the fold.' },
    { type: 'proposals', heading: 'Action items', items: [
      { id: 'p-address', title: 'Send Petra an address for the twenty copies', due: 'Fri', state },
      { id: 'p-yellow', title: 'Send a picture of the title in pale yellow', due: 'Today', state: 'pending' },
    ] },
    { type: 'voices', heading: 'Who spoke', voices: [
      { name: 'Sam Weatherby', you: true, percent: 41, pace: '146 wpm', level: '−24 dB', note: 'as usual' },
      { name: 'Petra Raman', you: false, percent: 34, pace: '158 wpm', level: '−27 dB' },
      { name: 'Unknown 1', you: false, percent: 25, pace: '149 wpm', level: '−28 dB' },
    ] },
  ],
  actions: [act('acceptAll', state === 'pending' ? 'Accept all' : 'Accept', 'check', true), act('open', 'Open notes', 'open')],
})

// ── The desktop ──────────────────────────────────────────────────────────

/** Somebody on a call: a plain drawn head and shoulders in their room. */
const FACES = {
  petra: { room: ['#8fa9a0', '#5f7f78'], skin: '#d9a07a', hair: '#3a2a26', top: '#e9dfcf', style: 'bun', extra: '<rect x="42" y="38" width="86" height="118" rx="3" fill="#f3ead9"/><path d="M58 128 85 72l27 56Z" fill="#c98a4b"/><circle cx="104" cy="62" r="8" fill="#e5b45c"/>' },
  yuki: { room: ['#d3b699', '#a98263'], skin: '#efc9a4', hair: '#1f1d22', top: '#3f5c86', style: 'bob', extra: '<g fill="#f4e6d2"><rect x="292" y="46" width="76" height="8" rx="2"/><rect x="292" y="104" width="76" height="8" rx="2"/></g><g><rect x="300" y="66" width="9" height="38" fill="#7d4b3a"/><rect x="311" y="60" width="11" height="44" fill="#3f6f6b"/><rect x="324" y="70" width="8" height="34" fill="#c9973f"/><rect x="336" y="64" width="10" height="40" fill="#5b4a78"/></g>' },
  sam: { room: ['#b9c3d6', '#8792ad'], skin: '#c98e66', hair: '#5b3a24', top: '#c9593f', style: 'short', extra: '<path d="M300 210V90l58-14v134Z" fill="#dfe6f2"/><path d="M329 83v127M300 146l58-8" stroke="#8792ad" stroke-width="4"/>' },
}
const hairOf = (f) => ({
  bun: `<circle cx="200" cy="66" r="20" fill="${f.hair}"/><path d="M150 134c-6-52 20-72 50-72s56 20 50 72c-8-26-20-38-50-38s-42 12-50 38Z" fill="${f.hair}"/>`,
  bob: `<path d="M144 176c-10-74 12-112 56-112s66 38 56 112h-20c6-34 2-52-8-62-22 4-48 2-60-6-8 14-8 38-4 68Z" fill="${f.hair}"/>`,
  short: `<path d="M150 130c-8-44 14-68 52-68 36 0 54 24 47 68-4-16-8-24-16-32-22 6-50 4-66-4-8 8-13 18-17 36Z" fill="${f.hair}"/>`,
}[f.style])
const face = (who, box) => {
  const f = FACES[who]
  const id = `r-${who}-${box}`
  return `<svg viewBox="0 0 400 300" preserveAspectRatio="xMidYMid slice" style="position:absolute;inset:0;width:100%;height:100%"><defs><linearGradient id="${id}" x1="0" y1="0" x2="1" y2="1"><stop stop-color="${f.room[0]}"/><stop offset="1" stop-color="${f.room[1]}"/></linearGradient></defs><rect width="400" height="300" fill="url(#${id})"/>${f.extra}<path d="M84 300c4-62 44-88 116-88s112 26 116 88Z" fill="${f.top}"/><path d="M178 178h44v38c0 14-44 14-44 0Z" fill="${f.skin}" style="filter:brightness(.92)"/><ellipse cx="200" cy="138" rx="46" ry="56" fill="${f.skin}"/>${hairOf(f)}<circle cx="183" cy="142" r="3.6" fill="#2b2320"/><circle cx="217" cy="142" r="3.6" fill="#2b2320"/><path d="M186 166c8 8 20 8 28 0" stroke="#2b2320" stroke-width="3" fill="none" stroke-linecap="round"/></svg>`
}
const tile = (who, name, box, on) => `<div style="position:absolute;${box};border-radius:14px;overflow:hidden;box-shadow:${on ? '0 0 0 3px #8fb7ff' : 'none'}">${face(who, box.length)}<span style="position:absolute;left:12px;bottom:10px;padding:3px 10px;border-radius:8px;background:rgba(20,18,16,.55);color:#fff;font-size:13px;font-weight:540${name ? '' : ';display:none'}">${name}</span></div>`
const round = (bg, d) => `<span style="width:40px;height:40px;border-radius:20px;background:${bg};display:grid;place-items:center"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg></span>`
const FOOT = `<div style="position:absolute;inset:auto 0 14px 0;display:flex;gap:12px;justify-content:center">${round('#4a4642', '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/>')}${round('#4a4642', '<rect x="3" y="7" width="12" height="10" rx="2"/><path d="m15 11 6-3v8l-6-3"/>')}${round('#c4473a', '<path d="M4 14c5-5 11-5 16 0l-3 2-2-3H9l-2 3Z"/>')}</div>`

/** A video call in a window of its own, of no app in particular. Two people
 *  are one over the other, so that the window and Jatayu's card fit one close
 *  picture; `on` is who is speaking. */
export const callWindow = (people, on) => {
  const two = people.length === 2
  const boxes = two ? ['left:14px;right:14px;top:12px;height:142px', 'left:14px;right:14px;top:164px;height:142px'] : ['left:16px;top:16px;right:16px;bottom:70px']
  const names = { petra: 'Petra Raman', yuki: 'Yuki Tanaka' }
  return `<div style="position:absolute;inset:0;background:#24211f">${people.map((p, i) => tile(p, names[p], boxes[i], p === on)).join('')}${tile('sam', two ? '' : 'You', two ? 'right:22px;top:238px;width:80px;height:60px' : 'right:28px;bottom:84px;width:132px;height:96px', on === 'sam')}${FOOT}</div>`
}

/** The cover Sam is painting, as in capture/sam/files.mjs, open in a window. */
const LAMP = '<g transform="translate(432 448) scale(1.25)"><circle r="120" fill="#ffd36b" opacity=".16"/><circle r="72" fill="#ffd36b" opacity=".26"/><path d="M-18 -58a18 18 0 0 1 36 0" fill="none" stroke="#3b332b" stroke-width="7"/><path d="M-40 -40L-26 -58H26L40 -40Z" fill="#3b332b"/><rect x="-32" y="-40" width="64" height="78" rx="8" fill="#ffe39a" stroke="#3b332b" stroke-width="7"/><path d="M0 -18c16 18 12 34 0 38c-12-4-16-20 0-38Z" fill="#ef8a2b"/><rect x="-42" y="38" width="84" height="14" rx="5" fill="#3b332b"/></g>'
const GIRL = '<g transform="translate(320 660) scale(2)"><path d="M-34 0L0 -96L34 0Z" fill="#c4533f"/><circle cy="-108" r="24" fill="#e9b893"/><path d="M-26 -112a26 26 0 0 1 52 0q-26 -14 -52 0Z" fill="#5a3b2a"/><rect x="-20" y="0" width="13" height="28" fill="#2f3d52"/><rect x="7" y="0" width="13" height="28" fill="#2f3d52"/><path d="M10 -70L48 -104" stroke="#e9b893" stroke-width="10" stroke-linecap="round"/></g>'
const WATER = Array.from({ length: 9 }, (_, i) => `<path d="M${90 + ((i * 173) % 430)} ${744 + i * 21}q30 -7 60 0t60 0" fill="none" stroke="#e9b75c" stroke-width="3" stroke-linecap="round" opacity=".5"/>`).join('')
export const COVER = `<div style="position:absolute;inset:0;background:#e8e5df;display:grid;place-items:center"><svg viewBox="0 0 720 960" style="height:92%;border-radius:3px;box-shadow:0 10px 30px -8px rgba(40,34,24,.5)"><defs><linearGradient id="night" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#1b2547"/><stop offset="1" stop-color="#4b6a8c"/></linearGradient></defs><rect width="720" height="960" fill="url(#night)"/><g font-family="serif" text-anchor="middle"><text x="360" y="120" font-size="66" fill="#fff">The Lantern</text><text x="360" y="196" font-size="66" fill="#fff">Keeper</text></g><rect y="700" width="720" height="260" fill="#263a58"/>${WATER}<path d="M0 690H520V724H0Z" fill="#6d5440"/>${GIRL}${LAMP}<text x="360" y="936" text-anchor="middle" font-family="serif" font-size="30" fill="#f4ede0">Sam Weatherby</text></svg></div>`

/** Monday's notes, typed while listening. */
export const SCRAWL = `<style>#mine .doc { padding: 26px 30px; font-size: 20px } #mine .doc h1 { font-size: 27px }</style><h1>yuki call mon</h1><p>ch 5 starts mon?? or tues</p><p>spread 16 to yuki by…</p><p class="now caret"></p>`
/** What Sam has open beside the cover on Wednesday. */
export const LEFT = `<style>#list .doc { padding: 26px 30px; font-size: 17px } #list .doc h1 { font-size: 24px } #list .doc p { margin-bottom: 9px }</style><h1>Before Thursday at noon</h1><p>Title higher. Done.</p><p>Bleed on all sides. Done.</p><p>The yellow in the lantern.</p><p>Export for the printer.</p>`

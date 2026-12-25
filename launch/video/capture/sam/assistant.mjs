// Sam's conversations with Jatayu, what it did, suggested and is watching, its
// routines, memory, connections and skills. See README.md for what is true of
// Sam. Data first, then the glue: one function per demo module, sent to the
// page as text and run at the end of that module, so the module's own consts
// and functions are in reach (and nothing from this file is, but the data).
//
// Times are [daysAgo, hour, minute] from the page's own clock; a negative
// number of days is ahead.

// ── Chats ───────────────────────────────────────────────────────────────

/** `say`: [who, text], or ['tool', name, arguments, result]. The newest is the
 *  one the Assistant opens on. */
const CHATS = [
  {
    id: 'c-spine', title: 'What did Petra say about the spine?', at: [0, 8, 5],
    say: [
      ['user', 'What did Petra say about the spine?'],
      ['tool', 'search_mail', { query: 'spine' }, '1 conversation'],
      ['tool', 'read_thread', { threadId: 'th-cover' }, 'Read the conversation with Petra'],
      ['assistant', 'Petra wrote this morning: **leave 12 mm for the spine**, and set the title a little higher.\n\nThe finished cover is due Thursday at noon, and the printer locks the file on Friday. Petra also asks for a short call on Wednesday at 3 to go over the spine.'],
    ],
  },
  {
    id: 'c-porto', title: 'Plan two days in Porto', at: [2, 11, 40],
    say: [
      ['user', 'Plan two days in Porto for February, after the book is in. Easy pace, time to draw.'],
      ['assistant', 'Here is a gentle two days.\n\n**Day one**\n- Morning: coffee and a walk through the Bolhão market\n- Afternoon: down through the old streets to the river at Ribeira\n- Evening: cross the upper bridge as the lights come on\n\n**Day two**\n- Morning: the tram along the river to Foz\n- Late morning: draw the lighthouse at the river mouth\n- Afternoon: a long lunch, then the train home\n\nWhen you pick the dates I can block them in your calendar.'],
    ],
  },
  {
    id: 'c-paper', title: 'Which paper should I use for the prints?', at: [3, 16, 20],
    say: [
      ['user', 'Which paper should I use for the prints?'],
      ['tool', 'search', { query: 'paper samples' }, '2 results'],
      ['assistant', 'For the shop prints I would use a **300 gsm cotton paper, cold pressed**. It keeps your dark blues deep and the grain suits the harbor drawings.\n\nFor the cards, something smoother and a little heavier will take the fine lines better.\n\nYou see Rita on Wednesday at 10. It is worth asking for a proof of the lantern yellow on both.'],
    ],
  },
]

// ── Long tasks and watches ──────────────────────────────────────────────

const RESEARCH = {
  question: 'Compare three card printers',
  brief: 'Forty cards for the market stall, from one of Sam’s harbor drawings. Price, time and whether there is a proof.',
  summary: 'Oficina Mendes suits you best: 40 cards for 34 euros, ready in three working days, with a proof. The note compares all three.',
  note: {
    id: 'n-job-cards', title: 'Three card printers compared',
    parts: [
      ['h', 'The short answer'],
      ['p', 'Oficina Mendes. It costs a little more than the cheapest, but you can see a proof at your print test on Friday.'],
      ['h', 'Side by side, for 40 cards'],
      ['ul', 'Oficina Mendes: 34 euros, three working days, cotton card, proof included.', 'Tipografia do Largo: 29 euros, six working days, no proof.', 'Cardwell Press: 41 euros with shipping, about eight working days, proof by email only.'],
      ['h', 'Before you order'],
      ['ul', 'Send the file with 3 mm of bleed.', 'Order this week to have the cards by the 15th.'],
      ['h', 'Sources'],
      ['links', ['Oficina Mendes: card prices', 'https://oficinamendes.example.com/cards'], ['Tipografia do Largo: price list', 'https://tipografiadolargo.example.com/prices'], ['Cardwell Press: postcards', 'https://cardwellpress.example.com/postcards']],
    ],
  },
  asked: [1, 21, 40], finished: [1, 21, 52],
}

const WATCH = {
  what: 'evening tickets for the tile museum',
  title: 'Tell me when evening tickets for the tile museum open',
  how: 'Look at the tile museum’s ticket page for evening openings.',
  reply: 'I will look at the museum’s ticket page every few hours and tell you as soon as evening tickets are on sale.',
  notifyWhen: 'when evening tickets go on sale',
  last: 'Daytime tickets only. Evening dates are not listed yet.',
  asked: [1, 10, 15],
}

// ── Suggestions ─────────────────────────────────────────────────────────

const SUGGESTIONS = {
  block: { task: 'task-export', title: 'Export the cover for the printer', weekday: 3, hour: 16, minutes: 45, why: 'The review with Petra and Yuki ends at 3:30, and the cover is due the next day.' },
  tasks: [
    { id: 't-prop-elena', title: 'Reply to Elena about the bookshop wall', minutes: 15, weekday: 3, why: 'Elena asked about a mural in spring, and there is no task for it yet.', about: 'th-elena' },
    { id: 't-prop-payment', title: 'Invoice Tidewick Press for the second payment', minutes: 20, weekday: 5, why: 'The contract pays it when the cover is delivered, and the cover goes on Thursday.', about: 'th-contract' },
  ],
  memory: { text: 'Runs on Monday and Wednesday evenings and on Saturday mornings.', why: 'Your runs for the last six weeks fall on those days.' },
}

// ── Routines and what they did ──────────────────────────────────────────

const ROUTINES = [
  { id: 'ro-review', name: 'Friday review', at: '17:00', days: ['fri'], instructions: 'Look back over the week: the spreads inked, the runs, who I saw and what is still open. Write it up as a note.' },
  { id: 'ro-plan', name: 'Sunday: plan the week', at: '17:00', days: ['sun'], instructions: 'Look at the calendar and what is due, and suggest where the drawing, the runs and a friend can go. Ask before changing anything.' },
  { id: 'ro-meeting', name: 'Before a meeting', before: 30, instructions: 'Find the last mail and notes about the people in it, and tell me what is still open.' },
]

/** `back`: the weekday it last ran on. */
const RUNS = [
  { id: 'run-friday', routine: 'ro-review', back: 5, hour: 17, seen: false, summary: 'Wrote your review: spreads 14 and 15 inked, two runs done and the long one tomorrow, and lunch with Tom set for Monday.' },
  { id: 'run-sunday', routine: 'ro-plan', back: 0, hour: 17, seen: true, summary: 'The cover comes first, due Thursday at noon. Three runs, and the tile museum with Ana on Sunday.' },
]

const CHANGES = [
  { id: 'chg-remember', at: [0, 3, 10], tool: 'remember', area: 'memory', summary: 'Noted that Tidewick Press chose cover B, without gold foil', why: 'Petra and you settled it by mail.' },
  { id: 'chg-merge', at: [0, 3, 12], tool: 'merge_memories', area: 'memory', summary: 'Merged two memories about drawing in the mornings', why: 'Both said the same thing.' },
]

// ── Memory ──────────────────────────────────────────────────────────────

/** [id, name, parent, summary] */
const TOPICS = [
  ['topic-studio', 'Studio', null, 'A freelance illustrator, finishing The Lantern Keeper for Tidewick Press and building up to twelve prints in the shop.'],
  ['topic-people', 'People', null, 'Likes to see a friend every week. Ana is in the same studio building; Tom takes photographs; Dad is in Bristol.'],
  ['topic-home', 'Home', null, 'Lives in Graça, Lisbon, and shares a studio two streets away. Making the flat and its balcony feel like home.'],
  ['topic-health', 'Health and habits', null, 'Training to run 10 km by March. Would like to be asleep by 11:30 on weeknights.'],
  ['topic-about', 'In a nutshell', null, 'Keeps a calm desk, does one big thing each morning and likes plain, short answers.'],
]

/** [text, topic, origin, kind, pinned, daysAgo, evidence] */
const MEMORIES = [
  ['Does the most careful drawing in the morning.', 'topic-studio', 'inferred', 'pattern', false, 1, 'Most focus time on your calendar starts at 9:30.'],
  ['Write to clients in American English, short and warm.', 'topic-studio', 'told', 'instruction', true, 30],
  ['Petra Raman is the art director at Tidewick Press. Yuki Tanaka keeps the schedule.', 'topic-studio', 'told', 'fact', false, 40],
  ['Tidewick Press chose cover B, the girl with the lantern, without gold foil.', 'topic-studio', 'confirmed', 'fact', false, 0, 'Petra’s mail this morning.'],
  ['Ana Ferreira’s birthday is December 20.', 'topic-people', 'told', 'fact', true, 50],
  ['Calls Dad on Sunday evenings.', 'topic-people', 'confirmed', 'pattern', false, 8],
  ['Keep Sunday free of client work.', 'topic-home', 'told', 'value', true, 45],
  ['Lives in Graça and walks to the studio.', 'topic-home', 'told', 'fact', false, 60],
  ['Running to reach 10 km by March; the longest so far is 8 km.', 'topic-health', 'told', 'fact', false, 9],
  ['Gets to bed late on the nights before a deadline.', 'topic-health', 'inferred', 'pattern', false, 3, 'The last three deadlines each came with a late night.'],
  ['Prefers a plan with room left in it.', 'topic-about', 'confirmed', 'taste', false, 12],
]

// ── Skills, connections and the assistant’s own notes ───────────────────

const SKILLS = [
  { id: 'skill-1', name: 'Quote a commission', description: 'Use when somebody asks what a drawing or a mural would cost.', instructions: 'Ask for the size, the place it will be seen and how long it will be used. Look at what was charged for work like it. Draft a short quote with the price, the dates and two rounds of changes.' },
  { id: 'skill-trip', name: 'Plan a trip', description: 'Use when asked to plan a trip of more than a day.', instructions: 'Check the calendar and what is due around the dates. Keep the pace easy and leave time to draw. Block nothing until the plan is agreed.' },
]

const CONNECTIONS = [
  { id: 'conn-tandem', name: 'Tidewick Press schedule', url: 'https://schedule.tidewick.example.com/mcp', tools: [['list_dates', 'List dates', 'The dates on a book’s schedule.'], ['get_date', 'Read a date', 'One date and its notes.']] },
  { id: 'conn-mendes', name: 'Oficina Mendes orders', url: 'https://orders.oficinamendes.example.com/mcp', tools: [['list_orders', 'List orders', 'Your print orders and where they are.'], ['get_quote', 'Get a quote', 'A price for a print run.']] },
]

const DAY = {
  stated: {
    month: 'Finish the cover and get chapter five started',
    week: 'Send the finished cover to Petra by Thursday at noon',
    day: 'Raise the title on the cover',
  },
  picture: '## This week\n- The cover is due Thursday at noon. The title sits higher, with 12 mm for the spine.\n- Marcus needs an answer about stall 14 by tonight.\n\n## Plan for today\n- Leave the morning alone for the cover.\n- After lunch with Tom, ask about the stall.\n\n## Questions I have\n- Will you take Ana to the boat club dinner?',
}

const ASK = {
  title: 'Stall 14',
  text: 'Marcus needs a yes or a no about stall 14 by tonight. Shall I draft the reply?',
  answers: ['Draft a yes', 'Draft a no', 'Not now'],
}

// ── Glue ────────────────────────────────────────────────────────────────

/** `mock-db.ts`: memories, skills, routines and runs. */
function db(d) {
  const at = ([ago, h, m]) => { const t = new Date(); t.setDate(t.getDate() - ago); t.setHours(h, m, 0, 0); return t.toISOString() }
  // The demo's nightly dream is not something Sam has switched on.
  for (let i = conversations.length - 1; i >= 0; i--) if (conversations[i].id === DREAM_CONVERSATION) conversations.splice(i, 1)

  memories.length = 0
  d.MEMORIES.forEach(([text, topicId, origin, kind, pinned, ago, evidence], i) =>
    memories.push({ id: 'mem-' + (i + 1), text, topicId, origin, kind, pinned, sourceId: null, createdAt: at([ago + 3, 9, 0]), updatedAt: at([ago, 3, 0]), ...(origin === 'inferred' ? { lastSupported: day(ago) } : {}), ...(evidence ? { evidence: [evidence] } : {}) }))

  const shipped = skills.filter((s) => s.fromLibrary)
  skills.length = 0
  skills.push(...d.SKILLS.map((s) => ({ ...s, enabled: true, createdAt: at([20, 10, 0]), updatedAt: at([20, 10, 0]) })), ...shipped)

  // The briefs stay the application's own; the morning one is at eight,
  // after Petra has written.
  const brief = routines.find((r) => r.id === 'ro-brief')
  brief.trigger = { type: 'schedule', at: '08:00', days: ['mon', 'tue', 'wed', 'thu', 'fri'] }
  const kept = routines.filter((r) => r.kind?.type === 'brief')
  routines.length = 0
  routines.push(...kept, ...d.ROUTINES.map((r) => ({ id: r.id, name: r.name, instructions: r.instructions, trigger: r.before ? { type: 'beforeEvent', leadMinutes: r.before, areaId: null } : { type: 'schedule', at: r.at, days: r.days }, graceMinutes: 240, enabled: true, createdAt: at([60, 9, 0]), updatedAt: at([60, 9, 0]) })))

  for (let i = runs.length - 1; i >= 0; i--) if (['run-1', 'run-2', 'run-dream-1'].includes(runs[i].id)) runs.splice(i, 1)
  for (const r of d.RUNS) {
    const when = at([(new Date().getDay() - r.back + 7) % 7 || 7, r.hour, 0])
    runs.push({ id: r.id, routineId: r.routine, routineName: d.ROUTINES.find((x) => x.id === r.routine).name, slot: when, startedAt: when, finishedAt: when, outcome: 'done', reason: '', summary: r.summary, seen: r.seen, steps: 4 })
  }
}

/** `mock-jobs.ts`: every chat, the long task and the watch. `mock.ts` calls
 *  `mockJobsInit` once its arrays exist, so replacing it is enough. */
function work(d) {
  const at = ([ago, h, m], plus = 0) => { const t = new Date(); t.setDate(t.getDate() - ago); t.setHours(h, m + plus, 0, 0); return t.toISOString() }
  const rich = ([kind, ...rest]) =>
    kind === 'h' ? heading(rest[0]) : kind === 'p' ? paragraph(rest[0]) : kind === 'ul' ? bullets(rest) : sourceList(rest)

  mockJobsInit = function (lend) {
    sink = lend
    if (jobs.length > 0) return
    const chat = (id, title, updatedAt, extra = {}) => lend.putConversation({ id, title, createdAt: updatedAt, updatedAt, ...extra })
    const add = (id, role, content, createdAt, extra = {}) => lend.addMessage(message(id, role, content, { createdAt, ...extra }))
    let calls = 0
    const call = (id, name, args, result, createdAt, said = '') => {
      const callId = 'call-sam-' + ++calls
      add(id, 'assistant', said, createdAt, { toolCalls: [{ id: callId, name, arguments: args }] })
      add(id, 'tool', result, createdAt, { toolCallId: callId })
    }

    for (const c of d.CHATS) {
      chat(c.id, c.title, at(c.at))
      c.say.forEach(([role, ...rest], i) =>
        role === 'tool' ? call(c.id, rest[0], rest[1], rest[2], at(c.at, i - c.say.length)) : add(c.id, role, rest[0], at(c.at, i - c.say.length)))
    }

    const R = d.RESEARCH
    const note = { id: R.note.id, title: R.note.title, body: { type: 'doc', content: R.note.parts.map(rich) }, tags: ['research'], pinned: false, attachments: [], origin: 'assistant', createdAt: at(R.finished), updatedAt: at(R.finished) }
    save(note)
    // notes.mjs refills the notes after this has run; `shelve` puts it back.
    window.__samResearch = note
    chat('c-job-cards', R.question, at(R.finished, 1))
    add('c-job-cards', 'user', 'Compare three card printers for the 40 cards. Take your time.', at(R.asked, -1))
    call('c-job-cards', 'start_research', { question: R.question, brief: R.brief }, 'Started research: ' + R.question, at(R.asked), 'I have started on it and will come back here when it is done.')
    add('c-job-cards', 'system', 'Research finished: ' + R.question, at(R.finished))
    add('c-job-cards', 'assistant', R.summary, at(R.finished, 1))
    chat('c-job-1', R.question, at(R.finished), { jobId: 'job-1' })
    add('c-job-1', 'user', transcriptPrompt(R.question, R.brief), at(R.asked))
    R.note.parts.at(-1).slice(1).forEach(([name, url], i) => call('c-job-1', 'read_web_page', { url }, 'Read ' + name.split(':')[0], at(R.asked, 2 + i * 3)))
    call('c-job-1', 'update_note', { title: note.title }, 'Updated the note', at(R.finished, -1))
    add('c-job-1', 'assistant', R.summary, at(R.finished))

    const W = d.WATCH
    chat('c-job-watch', W.title, at(W.asked, 1))
    add('c-job-watch', 'user', W.title + '.', at(W.asked))
    call('c-job-watch', 'start_watch', { what: W.what, how: W.how, notify_when: W.notifyWhen }, 'Started watching ' + W.what + '.', at(W.asked), W.reply)

    const soon = (minutes) => new Date(Date.now() + minutes * 60_000).toISOString()
    const job = { reason: '', progress: '', steps: 0, outputs: [], summary: '', conversationId: null, answered: false, attempts: 1, seen: true }
    jobs.push(
      { ...job, id: 'job-1', kind: { type: 'research', question: R.question, brief: R.brief }, askedIn: 'c-job-cards', status: 'done', progress: 'Compared 3 printers', steps: 14, outputs: [{ type: 'note', noteId: note.id }], summary: R.summary, conversationId: 'c-job-1', answered: true, seen: false, createdAt: at(R.asked), startedAt: at(R.asked), finishedAt: at(R.finished) },
      { ...job, id: 'job-2', kind: { type: 'watch', what: W.what, probe: { type: 'assistant', how: W.how } }, askedIn: 'c-job-watch', status: 'waiting', createdAt: at(W.asked), startedAt: at(W.asked), finishedAt: null, updates: [],
        rules: { notifyWhen: W.notifyWhen, act: '', everyMinutes: 360, until: soon(6 * 24 * 60), callMe: false },
        wakeAt: soon(160), observed: { fingerprint: 'e1', last: W.last, checkedAt: soon(-200), checks: 4, failures: 0, trouble: '' } },
    )
    jobCounter = 2
  }
}

/** `mock.ts`: the long task's note, back among Sam's own. */
function shelve() {
  const note = window.__samResearch
  if (note && !notes.some((n) => n.id === note.id)) notes.push(note)
}

/** `mock-routines.ts`: when each last ran. Done here because home.mjs adds the
 *  brief runs after `db` above; they ran at eight, as the routine says. */
function ran() {
  for (const run of runs.filter((r) => r.routineId === 'ro-brief')) {
    const t = new Date(run.startedAt)
    t.setHours(8, 0, 0, 0)
    run.startedAt = run.finishedAt = t.toISOString()
    if (run.slot) run.slot = run.startedAt
  }
  for (const r of routines) {
    const last = runs.filter((run) => run.routineId === r.id).map((run) => run.startedAt).sort().at(-1)
    if (last) r.lastRunAt = last
    else delete r.lastRunAt
  }
}

/** `mock-assistant.ts`: the demo's dream transcript goes. */
function chats() {
  agentMessages.length = 0
}

/** `mock-proposals.ts`: four suggestions, each about something in Sam's week. */
function ideas(d) {
  const ahead = (weekday) => (weekday - new Date().getDay() + 7) % 7
  const S = d.SUGGESTIONS
  const base = { madeBy: { type: 'run', runId: 'run-sunday' }, madeAt: iso(0), expiresAt: iso(-7), outcome: { type: 'pending' }, seen: false, updatedAt: iso(0) }
  const weekday = (n) => ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'][n]
  proposals.length = 0

  const b = S.block
  const block = { ...blockAt('b-prop-export', b.task, -ahead(b.weekday), b.hour, b.minutes, 'planned'), title: b.title }
  proposals.push({ ...base, id: 'prop-export', kind: 'block', payload: { type: 'create', record: { kind: 'block', value: block } }, caption: 'Plan time ' + weekday(b.weekday) + ' ' + b.hour + ':00–' + b.hour + ':' + b.minutes + ': ' + b.title, why: b.why, about: { kind: 'task', id: b.task }, targetDate: day(-ahead(b.weekday)) })
  for (const t of S.tasks)
    proposals.push({ ...base, id: 'prop-' + t.id, kind: 'task', payload: { type: 'create', record: { kind: 'task', value: seedTask({ id: t.id, title: t.title, dueDate: day(-ahead(t.weekday)), estimateMinutes: t.minutes }) } }, caption: 'Create task: ' + t.title, why: t.why, about: { kind: 'thread', id: t.about } })
  proposals.push({ ...base, id: 'prop-runs', kind: 'memory', payload: { type: 'create', record: { kind: 'memory', value: { id: 'mem-prop-runs', text: S.memory.text, sourceId: null, pinned: false, origin: 'inferred', kind: 'pattern', topicId: 'topic-health', lastSupported: day(1), createdAt: iso(0), updatedAt: iso(0) } } }, caption: 'Remember: ' + S.memory.text, why: S.memory.why })
}

/** `mock-memory-topics.ts`: topics and the changes made overnight. */
function topicsOf(d) {
  const at = ([back, h, m]) => { const t = new Date(); t.setDate(t.getDate() - back); t.setHours(h, m, 0, 0); return t.toISOString() }
  topics = d.TOPICS.map(([id, name, parent, summary], i) => topic(id, name, parent, summary, i))
  changes = d.CHANGES.map((c) => ({ ...c, at: at(c.at), runId: null, before: [], after: [], undoneAt: null }))
}

/** `mock-notices.ts`: the one thing that needs Sam, and two that were told.
 *  `seed` runs on first use, so replacing it is enough. */
function notices(d) {
  seed = function () {
    const ago = (n) => minutesAgo(n)
    const n = (id, source, title, text, minutes, extra = {}) => ({ id, source, title, text, urgency: 'normal', key: id, state: 'open', createdAt: ago(minutes), updatedAt: ago(minutes), deliveries: [{ channel: 'desktop', at: ago(minutes), ok: true }], seen: true, ...extra })
    const log = [
      n('notice-job', 'jobs', d.RESEARCH.question, d.RESEARCH.summary, 628, { reply: { type: 'job', job: 'job-1' }, job: 'job-1', legacy: true }),
      n('notice-mail', 'mail', 'Petra Raman', 'Petra’s team picked cover B. The finished cover is due Thursday at noon.', 30, { legacy: true }),
      n('notice-stall', 'assistant', d.ASK.title, d.ASK.text, 20, { urgency: 'high', answers: d.ASK.answers.map((a) => ({ label: a, value: a })), recommended: 0, reply: { type: 'ask', id: 'ask-stall', words: true }, seen: false }),
    ]
    return { log, settings: { standing: [], prefs: [], away: null, limitPerHour: 8 }, next: 1 }
  }
}

/** `mock-connections.ts`: two small servers of invented firms in place of the
 *  demo's developer tools. The list of presets is the product's, and stays. */
function connections(d) {
  seed = function () {
    const preset = presets().find((p) => p.key === 'custom-http')
    const when = iso(Date.now() - 2 * 3_600_000)
    const entries = d.CONNECTIONS.map((c) => ({
      connection: { id: c.id, name: c.name, preset: preset.key, transport: { type: 'http', url: c.url, headers: [] }, auth: preset.auth, enabled: true, unattended: false, policies: {}, createdAt: iso(Date.now() - 20 * 86_400_000), updatedAt: when },
      state: { server: serverFor(preset.key), tools: c.tools.map(([name, title, about]) => tool(name, title, about, {}, [], { readOnly: true })), toolsAt: when, lastOk: when, lastError: null, needsSignIn: false },
      secrets: { ...emptySecrets(), signedIn: true },
      needsClient: false,
      live: false,
    }))
    return { entries, signIns: new Map(), next: 1, nextSignIn: 1 }
  }
}

/** `mock-assistant-day.ts`: priorities, the picture and today's one contact. */
function today(d) {
  const set = (text) => ({ text, setOn: todayIso(), at: at(8, 0) })
  stated = { month: set(d.DAY.stated.month), week: set(d.DAY.stated.week), day: set(d.DAY.stated.day) }
  contacts.length = 0
  contacts.push({ id: 'c-1', at: at(8, 0), channel: 'desktop', text: d.ASK.text, choices: d.ASK.answers, whyNow: 'Marcus wants an answer today, and your morning is for the cover.', floor: 'start', expectsReply: true, outcome: 'sent' })
  const demo = view
  view = function (on) {
    const v = demo(on)
    v.picture.markdown = d.DAY.picture
    v.nextWake = { at: at(12, 30), reason: 'When the morning’s work on the cover ends.' }
    v.situation.nextEvent = { title: 'Focus: the cover', start: at(9, 30), end: at(12, 30), attendees: 1 }
    return v
  }
}

const DATA = { CHATS, RESEARCH, WATCH, SUGGESTIONS, ROUTINES, RUNS, CHANGES, TOPICS, MEMORIES, SKILLS, CONNECTIONS, DAY, ASK }

/** This part of Sam's life, as `index.mjs` gathers it. */
export const part = (o = {}) => {
  // The nightly review is off until somebody turns it on, so it has changed
  // nothing: `nightly: true` for a lesson that has turned it on.
  const run = (glue) => `;(${glue})(${JSON.stringify({ ...DATA, CHANGES: o.nightly ? CHANGES : [] })});`
  return {
    append: {
      'mock-db.ts': run(db),
      'mock-jobs.ts': run(work),
      'mock.ts': run(shelve),
      'mock-routines.ts': run(ran),
      'mock-assistant.ts': run(chats),
      'mock-proposals.ts': run(ideas),
      'mock-memory-topics.ts': run(topicsOf),
      'mock-notices.ts': run(notices),
      'mock-connections.ts': run(connections),
      'mock-assistant-day.ts': run(today),
    },
    answers: {},
    rewrites: [],
  }
}

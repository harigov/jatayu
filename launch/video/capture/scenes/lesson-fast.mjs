// What the lesson on the keyboard (lessons/fast.mjs) stages of its own.
//
// One errand on a Monday morning. Ana drew the sign for the stall and mailed it
// on November 25; the search finds it, and the last run books the lunch Sam
// owes them and the printing. The desktop is a plain one (capture/desk.mjs)
// with some other program's window on it.

/** Ana's two files: the sign, and the lease from September that the search
 *  leaves behind. */
const MORE = [
  {
    id: 'th-sign', subject: 'The sign for your stall', category: 'important', account: 'personal',
    attachments: [['stall-sign.pdf', 'application/pdf', 1240000, 'pdf']],
    messages: [['ana', 12 * 24 - 2.2, 'Here it is, with your lantern in the middle. It’s A3, so any printer can do it.\n\nYou owe me lunch.\n\nAna']],
  },
  {
    id: 'th-lease', subject: 'The studio lease, for your files', category: 'important', account: 'personal', box: 'archive',
    attachments: [['studio-lease.pdf', 'application/pdf', 512000, 'pdf']],
    messages: [['ana', 94 * 24, 'Same as last year. Keep a copy.\n\nAna']],
  },
]

/** The demo's search does not know newer_than:, reads an operator that is half
 *  typed as a word, and matches "ana" inside Tanaka. The app's own does none
 *  of that (crates/jatayu-core/src/mailsearch.rs). A name half typed is taken
 *  for Ana's: the answer to `from:a` is still up when the last letter is in,
 *  and everybody's mail under `from:ana` would be wrong. */
const SEARCH = `async (a, was) => {
  const age = /(?:^| )newer_than:(\\d+)([dmy])(?= |$)/.exec(a.query)
  const kept = a.query.split(' ').filter((w) => /^(from:\\w+|has:attachment)$/.test(w)).join(' ').replace(/^from:an?(?= |$)/, 'from:ana')
  if (!kept) return { threads: [], places: {}, next: null }
  a.query = kept
  const r = await was()
  const since = age ? new Date(Date.now() - age[1] * { d: 1, m: 30, y: 365 }[age[2]] * 86400000).toISOString() : ''
  const threads = r.threads.filter((t) => t.id !== 'th-schedule' && t.lastDate >= since).sort((x, y) => y.lastDate.localeCompare(x.lastDate))
  return { ...r, threads }
}`

/** The two lines typed in Calendar, read as the AI provider would read them. */
const EVENTS = `async (a, was) => {
  const e = (title, date, start, end) => ({ title, date, start, end, location: '', recurrence: null })
  if (/marcus/i.test(a.line)) return e('Coffee with Marcus', '2026-12-10', '15:00', '16:00')
  if (/ana/i.test(a.line)) return e('Lunch with Ana', '2026-12-11', '13:00', '14:00')
  return was()
}`

export const OPEN = {
  section: 'overview',
  wait: 4000,
  // Without the old mail nobody reads: E in the last run would show a screen
  // of November's newsletters.
  sam: { mail: { more: MORE, tidy: false } },
  // The lists have the window: Mail, Tasks and Calendar with their sidebars
  // folded, which Ctrl+\ does.
  init: `try {
    localStorage.setItem('pane-w:mail-list', '428')
    localStorage.setItem('jatayu.sidebar.folded', JSON.stringify(['mail', 'todo', 'calendar']))
  } catch {}`,
  answers: {
    // The bird in the chat's header is 3D, which starves a loaded machine.
    agent_settings: 'async (a, was) => ({ ...(await was()), companion: null })',
    // Nothing is filed or suggested under a task as it is added.
    quick_task_labels: 'async () => null',
    quick_task_from_line: 'async () => null',
    // The demo gives every book the same writer.
    add_item: `async (a, was) => {
      const r = await was()
      return a.title === 'Persuasion' ? { ...r, item: { ...r.item, creator: 'Jane Austen', year: 1817, summary: '', external: [], links: [] } } : r
    }`,
    search_mail: SEARCH,
    quick_event_from_line: EVENTS,
  },
  append: {
    'mock-db.ts': `
;(() => {
  // Mood, logged most mornings; and one small thing for E to finish.
  trackers.push(tracker('t-mood', 'Mood', 'scale', 'smile', '#f97316', { scaleMax: 10, defaultValue: 7, sortOrder: -1 }));
  tasks.push(seedTask({ id: 'task-count', title: 'Count the prints for the stall', projectId: 'proj-stall', dueDate: day(0), estimateMinutes: 10,
    createdAt: iso(40), updatedAt: iso(40) }));
})();
`,
    'mock-tracking.ts': `
;queueMicrotask(() => queueMicrotask(() => {
  [6, 7, 7, 8, 6, null, 5, 7, 8, null, 7, 6, 8, 7].forEach((value, i) => {
    const localDate = day(14 - i)
    if (value) readings.push({ id: 'r-mood-' + i, journalId: null, trackerId: 't-mood', entryId: null, localDate, at: null,
      tz: 'Europe/Lisbon', value, note: '', createdAt: localDate + 'T08:30:00Z', updatedAt: localDate + 'T08:30:00Z' })
  })
}))
`,
  },
}

/** Everything the lesson opens, loaded before anything is photographed. */
export const ready = (t) =>
  t.eval(async () => {
    const { views } = await window.__jl.mod('/src/lib/views.svelte.ts')
    for (const k of ['overview', 'mail', 'todo', 'calendar', 'library', 'settings', 'shortcuts']) await views.ensure(k)
  })

/** Go to an app from code, and wait for something of it. */
export const goTo = async (t, section, sign) => {
  await t.eval(async (s) => (await window.__jl.mod('/src/lib/state.svelte.ts')).app.goTo(s), section)
  await t.page.locator(sign).first().waitFor({ timeout: 30000 })
}

/** Today's page of the Journal has been open, as it has on a morning when Sam
 *  wrote in it. Without that the bar has no day to log for: tracking.svelte.ts,
 *  logLine, says `#date ?? todayIso()` and `#date` starts as ''. */
export const wroteToday = (t) =>
  t.eval(async () => {
    const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
    const { tracking } = await window.__jl.mod('/src/lib/trackers/tracking.svelte.ts')
    await tracking.open(app.journals[0].id, '2026-12-07')
  })

/** Home, scrolled to its habits. */
export const habits = async (t) => {
  await goTo(t, 'overview', 'text=Today’s habits')
  await t.settle(500)
  await t.eval(() => {
    const title = [...document.querySelectorAll('*')].find((e) => !e.children.length && e.textContent.trim() === 'Today’s habits')
    let box = title.parentElement
    while (!(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
    box.scrollTop += title.getBoundingClientRect().top - 196
  })
  await t.settle(500)
}

/** Tasks, at the stall's own list: what is finished and added there stays in
 *  sight, whatever its day. */
export const stall = (t) =>
  t.eval(async () => (await window.__jl.mod('/src/lib/todo/todo.svelte.ts')).todo.setScope({ kind: 'project', id: 'proj-stall' }))

/** Open a conversation in Mail. */
export const openMail = async (t, id) => {
  await t.eval(async (id) => (await window.__jl.mod('/src/lib/mail/mail.svelte.ts')).mail.openThreadById(id), id)
  await t.settle(2500)
}

/** From and To, in the event open beside the calendar. */
export const hours = (t) =>
  t.page.evaluate(() => {
    const [a, b] = [...document.querySelectorAll('input[type=time]')].map((e) => e.getBoundingClientRect())
    return { x: a.x, y: a.y, w: b.right - a.x, h: a.height }
  })

/** The demo tells nobody when something changes, as the app does. This brings
 *  Calendar and the counts in the bar up to date, and closes what the two apps
 *  had open beside their lists. */
export const catchUp = (t) =>
  t.eval(async () => {
    const mod = (p) => window.__jl.mod(`/src/lib/${p}.svelte.ts`)
    const { todo } = await mod('todo/todo')
    const { calendar } = await mod('calendar/calendar')
    const { glance } = await mod('shell/glance')
    await todo.open(null)
    calendar.select(null)
    await Promise.all([calendar.refresh(), glance.refresh()])
  })

/** Let a search go, and keep the conversation it found open. */
export const endSearch = async (t, id) => {
  await t.eval(async () => (await window.__jl.mod('/src/lib/mail/mail.svelte.ts')).mail.clearSearch())
  await openMail(t, id)
}

// ── The desktop ──────────────────────────────────────────────────────────

/** Some other program: the words for the stall's cards. */
export const letter = (d) =>
  d.win('letter', {
    title: 'Document', x: 84, y: 66, w: 760, h: 640, z: 1,
    html: `<h1>For the stall, December 19</h1>
      <p>Every print is drawn in Lisbon, in ink, and signed on the back.</p>
      <p><b>The lighthouse at night.</b> It was raining, and the lamp was the only warm thing for a mile.</p>
      <p><b>Harbor at six.</b> The first ferry, before the city is awake.</p>
      <p><b>The girl with the lantern.</b> From The Lantern Keeper, a picture book that comes out next year.</p>
      <p><b>Line 28.</b> <span class="caret">Half of it is hills, and all of it is</span></p>`,
  })

/** Jatayu's window as it is now, over whatever is on the desktop: `shot` is a
 *  picture of the real one. */
export const raise = (d, shot, at) =>
  d.page.evaluate(({ shot, at }) => {
    const el = document.createElement('img')
    el.id = 'jatayu'
    el.src = shot
    Object.assign(el.style, { position: 'absolute', left: `${at.x}px`, top: `${at.y}px`, width: `${at.w}px`, height: `${at.w * 0.625}px`, borderRadius: '12px', boxShadow: '0 24px 60px -14px rgba(40,34,24,.44), 0 0 0 1px rgba(40,34,24,.12)', zIndex: 20 })
    document.body.append(el)
    return el.decode()
  }, { shot, at })

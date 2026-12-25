// Plan your work: a long list, what it is for, what today is, and when.

const nav = (t, name) => t.page.locator('.side-nav').getByRole('button', { name }).first()
const row = (t, title) => t.page.locator('[data-rowfocus]').filter({ hasText: title }).first()
const tools = (t) => t.page.getByRole('toolbar', { name: 'Actions for this task' })
/** What a close camera sees: a piece of the window in the window’s own shape. */
const shot = (x, y, w) => ({ x, y, w, h: w * 0.625 })
const CLOSE = { pad: 1, max: 2.5 }
const day = (t, name) => t.page.getByText(name, { exact: true }).first()
/** Scroll a list so a day’s heading is the first thing in it, with no half a
 *  row above it. */
const headed = async (t, name) => {
  await day(t, name).evaluate((el) => {
    let box = el.parentElement
    while (!(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
    box.scrollTop += el.getBoundingClientRect().top - box.getBoundingClientRect().top - 10
  })
  await t.settle(200)
}
/** The first `w` pixels of something that runs on past a close camera. */
const start = async (target, w) => {
  const b = await target.first().boundingBox()
  return { x: b.x, y: b.y, w, h: b.height }
}

/** Sam’s week without what would answer for the lesson: a plan’s sessions, the
 *  morning already kept for spread 16, and the suggestions waiting. */
const WEEK = {
  'mock-db.ts': `
;(() => {
  for (let i = tasks.length - 1; i >= 0; i--) if (tasks[i].session) tasks.splice(i, 1)
  const i = events.findIndex((e) => e.id === 'ev-focus-16')
  if (i >= 0) events.splice(i, 1)
  tasks.find((t) => t.id === 'task-send-cover').timeSensitive = false
})()
`,
  'mock-proposals.ts': `
;proposals.length = 0;
`,
  // An invite of Sam's names its guests without an address, and a brief knows
  // people by theirs: it would say Yuki is nobody Sam knows.
  'mock-meeting-brief.ts': `
;(() => {
  const plain = make
  make = (ev, tasks) => {
    const b = plain(ev, tasks)
    for (const p of b.people) if (p.name === 'Yuki Tanaka') p.line = BACKGROUND['yuki.tanaka@example.com'].line
    return b
  }
})()
`,
}

/** The same week on Friday at five: what the lesson booked has gone by, and
 *  both spreads are inked. */
export const FRIDAY = {
  'mock-db.ts': `${WEEK['mock-db.ts']}
;(() => {
  const at = (d, time) => new Date('2026-12-' + d + 'T' + time + ':00').toISOString()
  tasks.push(seedTask({
    id: 'task-ink17', title: 'Ink spread 17', projectId: 'proj-lantern', purpose: { type: 'goal', id: 'goal-lantern' },
    dueDate: '2026-12-10', estimateMinutes: 120, priority: 'high', tags: ['book'], status: 'done',
    createdAt: at('07', '08:25'), completedAt: at('08', '16:05'), updatedAt: at('08', '16:05'),
  }))
  const block = (id, task, title, d, from, to) => blocks.push({
    id, subject: task ? { type: 'task', id: task } : { type: 'adhoc' }, title, start: at(d, from), end: at(d, to), localDate: '2026-12-' + d,
    tz: 'Europe/Lisbon', allDay: false, kind: 'actual', notes: '', tags: [], purpose: { type: 'goal', id: 'goal-lantern' },
    createdAt: at('07', '08:30'), updatedAt: at(d, to),
  })
  block('b-w1', null, 'The cover', '07', '09:30', '12:30')
  block('b-w2', 'task-ink16', 'Ink spread 16', '08', '09:30', '12:30')
  block('b-w3', 'task-ink17', 'Ink spread 17', '08', '14:00', '16:00')
  block('b-w4', 'task-export', 'Export the cover for the printer', '09', '16:00', '16:45')
  block('b-w5', null, 'The cover', '10', '09:00', '11:30')
})()
`,
  'mock-proposals.ts': WEEK['mock-proposals.ts'],
  'mock-tracking.ts': `
;queueMicrotask(() => queueMicrotask(() => {
  for (const [id, d, note] of [['r-ink16', '2026-12-08', 'Spread 16'], ['r-ink17', '2026-12-08', 'Spread 17']])
    readings.push({ id, journalId: null, trackerId: 't-spreads', entryId: null, localDate: d, at: null, tz: 'Europe/Lisbon',
      value: 1, note, createdAt: d + 'T17:00:00Z', updatedAt: d + 'T17:00:00Z' })
}))
`,
}

/** How both of the lesson’s windows open. */
const LOOK = {
  section: 'todo',
  // The bird in the chat's header is drawn once and held still: its WebGL
  // starves a loaded machine, and no picture of the chat is ever taken.
  init: `(() => {
    const was = window.matchMedia.bind(window)
    window.matchMedia = (q) => was(q.includes('prefers-reduced-motion') ? 'all' : q)
    try { localStorage.setItem('jatayu.calendar.rail.folded', 'on') } catch {}
  })()`,
  answers: {
    quick_task_labels: 'async () => null',
    quick_task_from_line: 'async () => null',
    quick_subtasks: `async () => ['Check the pencils against spread 16', 'Ink the girl and the lantern', 'Ink the harbor wall', 'Scan both pages'].map((title) => ({ title, dueDate: null, dueTime: null, priority: null, estimateMinutes: null, tags: [] }))`,
  },
}

export default {
  id: 'planning',
  title: 'Plan your work',
  promise: 'Know what to do today, and why.',
  about: 'Catch a task in one line, give it time on your calendar, and see what the week adds up to.',
  app: 'todo',
  symbol: 'check',
  help: ['tasks', 'calendar'],
  open: { ...LOOK, append: WEEK },

  stage: async (t) => {
    await t.eval(async () => {
      const { views } = await window.__jl.mod('/src/lib/views.svelte.ts')
      for (const k of ['calendar', 'assistant']) await views.ensure(k).catch(() => {})
      const db = await window.__jl.mod('/src/lib/mock/mock-db.ts')
      // Filed by its project alone, so its panel is folded as a new task’s is.
      db.tasks.find((x) => x.id === 'task-rough5').purpose = null
      const { todo } = await window.__jl.mod('/src/lib/todo/todo.svelte.ts')
      await todo.refresh()
      await todo.setScope({ kind: 'all' })
      for (const id of ['task-title', 'task-export', 'task-table']) todo.toggleExpanded(id)
    })
    await t.settle(700)
    await t.use('friday', { ...LOOK, now: '2026-12-11T17:00:00Z', append: FRIDAY })
    await t.wait(2500)
    await nav(t, /^All goals/).click()
    await t.settle(900)
    await t.use('app')
  },

  beats: [
    {
      id: 'ladder',
      chapter: 'What it’s all for',
      say: 'Twenty-two things to do. Which ones matter today, and do they add up to anything? Start at the top. An area is a part of your life. A goal is something you want in it. A project gets you there, and tasks are the steps.',
      film: async (t) => {
        await t.show()
        await t.look({ x: 80, y: 48, w: 860, h: 500 }, { on: 'Which', pad: 1, max: 1.5, dur: 40 })
        await t.mark(nav(t, /^All tasks/), { on: 'matter', for: 1.6 })
        await t.click(nav(t, /^All goals/), { on: 'Start', settle: 700 })
        await t.mark(await start(t.page.locator('.grouphead, .areahead, .head').filter({ hasText: 'Studio' }), 330), { on: 'area', for: 1.7 })
        await t.mark(await start(t.page.getByRole('button', { name: /^Finish The Lantern Keeper/ }), 330), { on: 'goal', for: 1.8 })
        await t.click(nav(t, /^🎨?\s*Finish The Lant/), { on: 'project', settle: 600 })
        await t.click(t.page.locator('.prow').filter({ hasText: 'The Lantern Keeper' }), { on: 'tasks', settle: 700 })
      },
    },
    {
      id: 'catch',
      chapter: 'Catch it, make it small',
      say: 'For anything new, press C in Tasks. The gray signs show what one line can hold: a tag, a priority, how long it takes, a day.',
      pause: 0.9,
      film: async (t) => {
        await t.click(nav(t, /^All tasks/), { on: 0, settle: 600 })
        await t.look(shot(328, 48, 952), { on: 'press', ...CLOSE })
        await t.press('c', { label: 'New task', on: 'C', settle: 300 })
        await t.look(shot(747, 48, 533), { on: 'The', dur: 20, ...CLOSE })
        await t.mark(t.page.locator('.quickadd .hint').first(), { on: 'gray', for: 1.1 })
        await t.look(shot(328, 48, 620), { on: 'one', dur: 22, ...CLOSE })
        // Each sign as it is named.
        await t.type('Ink spread 17', { on: 'line>', cps: 34, settle: 100 })
        await t.type(' #book', { on: 'tag', cps: 24, settle: 100 })
        await t.type(' !high', { on: 'priority', cps: 24, settle: 100 })
        await t.type(' ~2h', { on: 'long', cps: 20, settle: 100 })
        await t.type(' @thursday', { on: 'day', cps: 30, settle: 100 })
      },
    },
    {
      id: 'file',
      say: 'You don’t have to say where it goes. With an AI provider connected, Jatayu files it where it fits. Wrong one? Open More, take it out, and it stays out.',
      film: async (t) => {
        await t.page.keyboard.press('Enter')
        await t.settle(600)
        // From the day's own heading, so no row is cut in half at the top.
        await t.reveal(day(t, 'December 10'), { to: 'start', on: 0, frames: 18 })
        await t.click(row(t, 'Ink spread 17'), { on: 'goes', at: { x: 0.3, y: 0.5 }, settle: 700, away: { x: 700, y: 24 } })
        await t.look(shot(760, 46, 520), { on: 'With', ...CLOSE })
        await t.change(async () => {
          await t.eval(async () => {
            const db = await window.__jl.mod('/src/lib/mock/mock-db.ts')
            const { todo } = await window.__jl.mod('/src/lib/todo/todo.svelte.ts')
            const task = db.tasks.find((x) => x.title === 'Ink spread 17')
            task.projectId = 'proj-lantern'
            task.filed = { at: new Date().toISOString(), outcome: { type: 'filed', into: { kind: 'project', id: 'proj-lantern' }, confidence: 0.93 } }
            await todo.refresh()
          })
        }, { on: 'files', settle: 600 })
        await t.mark(t.page.getByText(/^Jatayu filed this under/), { on: 'fits', for: 1.7 })
        await t.click(tools(t).getByRole('button', { name: 'More', exact: true }), { on: 'More', settle: 400 })
        await t.point(t.page.getByRole('menuitem', { name: /^Remove from/ }), { on: 'out' })
      },
    },
    {
      id: 'break',
      say: 'Too big to start? Break it down is in the same menu. Click the steps you want as subtasks.',
      pause: 1.2,
      film: async (t) => {
        await t.click(t.page.getByRole('menuitem', { name: 'Break it down' }), { on: 'Break', settle: 900 })
        const chips = t.page.locator('.suggestions .chip')
        await t.reveal(chips.last(), { to: 'center', frames: 14 })
        await t.look(shot(747, 336, 533), { on: 'same', ...CLOSE })
        await headed(t, 'December 10')
        await t.click(chips.nth(0), { on: 'Click', settle: 350 })
        await t.click(chips.nth(0), { on: 'want', settle: 350 })
        // Then the list they land in, with their circles inside the ring.
        await t.look(shot(328, (await day(t, 'December 10').boundingBox()).y - 14, 516), { on: 'as', dur: 24, ...CLOSE })
        const first = await row(t, 'Check the pencils').boundingBox()
        const last = await row(t, 'Ink the girl').boundingBox()
        await t.mark({ x: first.x - 34, y: first.y, w: 334, h: last.y + last.height - first.y }, { on: 'subtasks>', for: 1.7, pad: 4 })
        // What is left of the row would wait on the next task opened too.
        await t.page.locator('.suggestions').getByRole('button').last().click()
      },
    },
    {
      id: 'today',
      chapter: 'On the right day',
      say: 'So what’s for today? What’s due, and anything overdue. Three things. The rest can wait.',
      film: async (t) => {
        await t.look(null, { on: 0, dur: 20 })
        await t.click(nav(t, /^Today/), { on: 'today', settle: 700 })
        await t.look({ x: 80, y: 48, w: 780, h: 440 }, { on: 'due', pad: 1, max: 1.7 })
        await t.mark(nav(t, /^Today/), { on: 'Three', for: 1.2 })
        await t.mark(nav(t, /^All tasks/), { on: 'rest', for: 1.3 })
      },
    },
    {
      id: 'fixed',
      say: 'Some dates can’t move, like a printer’s deadline. Check Time-sensitive. Jatayu reminds you from a week ahead, and locks the date.',
      film: async (t) => {
        await t.look(shot(80, 48, 900), { on: 0, dur: 20, ...CLOSE })
        await t.click(nav(t, /^Upcoming/), { on: 'can’t', settle: 600 })
        await t.click(row(t, 'Send the finished cover'), { on: 'deadline', settle: 700, away: { x: 700, y: 24 } })
        await t.look(shot(740, 150, 540), { on: 'deadline>', ...CLOSE })
        await t.click(t.page.locator('.check-row.ts input'), { on: 'Time-sensitive', settle: 500 })
        t.hide({ on: 'reminds' })
        await t.mark(t.page.getByRole('button', { name: 'Change deadline…' }), { on: 'locks', for: 2 })
      },
    },
    {
      id: 'raise',
      say: 'Need to ask somebody first? Press More under the fields, and fill in Raise with. It’ll be in the brief before you meet.',
      pause: 1.2,
      film: async (t) => {
        // The list moves while the camera is still on the panel.
        await headed(t, 'December 10')
        await t.look(shot(328, 30, 952), { on: 0, dur: 20, ...CLOSE })
        await t.click(row(t, 'Rough chapter five'), { on: 'somebody', settle: 700, away: { x: 700, y: 24 } })
        await t.look(shot(747, 312, 533), { on: 'first', ...CLOSE })
        await t.click(t.page.locator('button.more'), { on: 'More', settle: 500 })
        t.hide()
        await t.reveal(t.page.getByText('Shows in the brief before'), { to: 'center', frames: 18 })
        await t.type('Yuki Tanaka', { target: t.page.getByLabel('Raise with'), on: 'fill', cps: 24, every: 1 })
        await t.page.keyboard.press('Enter')
        await t.settle(400)
        await t.show()
        await t.eval(async () => {
          const { api } = await window.__jl.mod('/src/lib/api.ts')
          await api.prepareMeetingBrief('ev-call-yuki')
          ;(await window.__jl.mod('/src/lib/state.svelte.ts')).app.goTo('calendar')
        })
        await t.page.locator('.dayhead').first().waitFor()
        await t.eval(async () => (await window.__jl.mod('/src/lib/shell/sidebar.svelte.ts')).sidebar.toggle('calendar'))
        await t.settle(900)
        await t.look(shot(80, 110, 872), { on: 'It’ll', dur: 1, ...CLOSE })
        await t.click(t.page.getByText('Call with Yuki').first(), { on: 'brief', settle: 900, away: { x: 640, y: 24 } })
        await t.look(shot(747, 350, 533), { on: 'before', ...CLOSE })
        await t.mark(t.page.locator('.brief section').filter({ hasText: 'To raise' }), { on: 'meet', for: 1.6 })
      },
    },
    {
      id: 'time',
      chapter: 'Give it time',
      say: 'A due date says when something’s late, not when you’ll do it. In Calendar, press Ctrl+Shift+B if the side panel’s hidden. Under To schedule are tasks with no time set aside. Click one for the next free time, or drag it where you want. The block is as long as your estimate.',
      film: async (t) => {
        await t.page.keyboard.press('Escape')
        await t.page.mouse.move(640, 24)
        await t.eval(async () => (await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')).calendar.setRailFolded(true))
        await t.settle(700)
        t.hide()
        await t.look(shot(624, 100, 654), { on: 0, ...CLOSE })
        await t.mark(t.page.getByText('Export the cover').first(), { on: 'late', for: 1.8 })
        await t.look(null, { on: 'Calendar' })
        await t.press('Control+Shift+B', { keys: ['Ctrl', 'Shift', 'B'], label: 'Side panel', on: 'press', settle: 700 })
        t.words('On a Mac: ⌘⇧B', { on: 'hidden', for: 1.9 })
        await t.look(shot(690, 100, 590), { on: 'schedule', ...CLOSE })
        await t.look(shot(365, 100, 915), { on: 'aside', ...CLOSE })
        const wed = await t.page.locator('.dayhead').nth(3).boundingBox()
        const four = await t.page.getByText('4 PM', { exact: true }).boundingBox()
        const cover = t.page.locator('.todo').filter({ hasText: 'Export the cover' })
        await t.point(cover, { on: 'Click', at: { x: 0.35, y: 0.5 } })
        await t.drag(cover, { x: wed.x, y: four.y + 6, w: wed.width, h: 4 }, { on: 'drag', fromAt: { x: 0.35, y: 0.5 }, frames: 40, settle: 800 })
        await t.mark(t.page.getByText('Wednesday, December 9').first(), { on: 'long', for: 1.5 })
      },
    },
    {
      id: 'plan',
      say: 'Or press A, and ask Jatayu to fit in the rest. Say what to leave free, and “show me first.” When the times look right, say yes, and it books them.',
      pause: 0.4,
      film: async (t) => {
        await t.page.keyboard.press('Escape')
        await t.eval(async () => {
          ;(await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')).calendar.setRailFolded(true)
          ;(await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')).agent.startThread()
        })
        await t.page.mouse.move(640, 24)
        await t.settle(700)
        t.hide()
        // Where the words are typed, in reach of the key.
        await t.look(shot(330, 206, 950), { on: 0, ...CLOSE })
        await t.press('a', { label: 'Ask Jatayu', on: 'A', settle: 1500 })
        const box = t.page.getByPlaceholder(/Ask or tell/)
        await t.expectTurn({ title: 'Fit in the ink spreads' })
        await t.type('Fit the ink spreads in before Friday, and keep Thursday afternoon free. Show me first.', { target: box, on: 'ask', cps: 56, every: 4 })
        await t.page.keyboard.press('Enter')
        await t.settle(300)
        await t.show({ fade: 3 })
        await t.look(shot(680, 49, 600), { on: 'what', ...CLOSE })
        await t.turn([
          { tool: 'list_events', args: {}, summary: '14 results', took: 0.25 },
          'Tuesday is a holiday, and clear until 5:30.\n\n- **Ink spread 16**, Tuesday 9:30 to 12:30\n- **Ink spread 17**, Tuesday 2:00 to 4:00\n\nThursday afternoon stays free. Shall I book them?',
        ], { on: 'free', words: 5, fps: 20 })
        await t.look(null, { on: 'say#2', dur: 24 })
        await t.expectTurn()
        await t.type('Yes', { target: box, on: 'yes', cps: 14, every: 1 })
        await t.page.keyboard.press('Enter')
        await t.settle(250)
        await t.show({ fade: 3 })
        const book = (id, title, from, to) => t.eval(async ([id, title, from, to]) => {
          const db = await window.__jl.mod('/src/lib/mock/mock-db.ts')
          const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
          const task = db.tasks.find((x) => x.title === title)
          const now = new Date().toISOString()
          db.blocks.push({ id, subject: { type: 'task', id: task.id }, title, start: '2026-12-08T' + from + ':00.000Z', end: '2026-12-08T' + to + ':00.000Z', localDate: '2026-12-08', tz: 'Europe/Lisbon', allDay: false, kind: 'planned', notes: '', tags: [], purpose: null, createdAt: now, updatedAt: now })
          await calendar.refresh()
        }, [id, title, from, to])
        await book('b-ink16', 'Ink spread 16', '09:30', '12:30')
        await t.turn([{ tool: 'create_time_block', args: {}, summary: 'created time block Ink spread 16 on 2026-12-08', took: 0.25 }], { on: 'books', end: false })
        await book('b-ink17', 'Ink spread 17', '14:00', '16:00')
        await t.turn([{ tool: 'create_time_block', args: {}, summary: 'created time block Ink spread 17 on 2026-12-08', took: 0.25 }, 'Both are on your calendar.'], {})
      },
    },
    {
      id: 'back',
      chapter: 'What it adds up to',
      say: 'On Friday, open the goal. Jatayu has counted the time you booked and the tasks you finished. That’s what the week added up to.',
      film: async (t) => {
        await t.use('friday')
        await t.look(null, { on: 0, dur: 1 })
        t.words('Friday, 5 PM, in All goals', { on: 0, for: 2.4 })
        await t.click(t.page.getByRole('button', { name: /^Finish The Lantern Keeper/ }).first(), { on: 'open', settle: 900, away: { x: 700, y: 24 } })
        await t.reveal(t.page.getByText(/^Earlier reviews/), { on: 'goal', frames: 24 })
        t.hide()
        await t.look(shot(731, 318, 549), { on: 'Jatayu', dur: 24, ...CLOSE })
        await t.mark(t.page.getByText(/^11h 15m of 11h 15m/), { on: 'time', for: 1.5 })
        await t.mark(t.page.getByText(/tasks finished, 1 open/), { on: 'tasks', for: 1.6 })
        await t.look(shot(731, 230, 549), { on: 'That’s', dur: 24, ...CLOSE })
        await t.mark(t.page.getByText(/2 this week/), { on: 'added', for: 2 })
      },
    },
    {
      id: 'recap',
      say: 'Catch it in one line. Give it time. On Friday, look at the goal.',
      recap: [
        { text: 'Press C in Tasks, type one line', on: 'catch' },
        { text: 'Drag the big one onto your week', on: 'Give' },
        { text: 'On Friday, open it in All goals', on: 'Friday' },
      ],
    },
  ],
}

// Goals that move: a goal from January, something to count, a plan, a missed
// run, and a question answered.

import { DAYS, KEEP, world } from '../capture/scenes/lesson-goals.mjs'

const rail = (t) => t.page.locator('aside.detail')
const tab = (t, name) => rail(t).locator(`[data-tab="${name}"]`)
const by = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o }).first()
const goal = (t, title) => t.page.locator('main.todo').getByRole('button', { name: new RegExp('^' + title) }).first()
const go = (t, name, ...args) => t.eval(([n, a]) => window.__go[n](...a), [name, args])
/** What a close camera sees: a piece of the window in the window's own shape. */
const shot = (x, y, w) => ({ x, y, w, h: w * 0.625 })
/** The panel at the right, all of its width and nothing beside it, from `y`
 *  down. */
const PANEL = 400
const side = (y, w = PANEL) => shot(1280 - w, Math.max(48, Math.min(800 - w * 0.625, y)), w)
/** The panel, with a target `up` pixels under the top of the picture. */
const near = async (target, up = 30, w = PANEL) => side((await target.first().boundingBox()).y - up, w)
const CLOSE = { pad: 1, max: 3.2 }
/** The goal's panel and the chat beside it, from `y` down. */
const CHAT = (y) => shot(502, Math.max(48, Math.min(800 - 778 * 0.625, y)), 778)
/** The chat alone, close, from one height to another. */
const talk = (top, bottom) => shot(1280 - (bottom - top) / 0.625, top, (bottom - top) / 0.625)
/** A page of Settings, from its name to its right edge. */
const SETTINGS = shot(350, 62, 912)
/** A page's name in the list at the left of Settings, not the app of that name. */
const page = (t, name) => t.page.getByRole('button', { name }).filter({ visible: true }).last()
const AWAY = { x: 640, y: 24 }
/** Scroll the panel to a target and take the camera there in one movement.
 *  `seen` ends up `up` pixels under the top of the picture. */
const glide = async (t, target, seen, up, on, o = {}) => {
  const way = await target.first().evaluate((el) => {
    let box = el.parentElement
    while (box && !(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
    if (!box) return 0
    const a = el.getBoundingClientRect()
    const b = box.getBoundingClientRect()
    const to = box.scrollTop + (a.top + a.bottom) / 2 - (b.top + b.bottom) / 2
    return Math.max(0, Math.min(box.scrollHeight - box.clientHeight, to)) - box.scrollTop
  })
  const y = (await seen.first().boundingBox()).y - way
  t.push({ kind: 'cam', rect: await t.rect(side(y - up)), ...CLOSE, on, dur: o.dur ?? 24 })
  await t.reveal(target, { on, to: 'center', frames: o.frames ?? 22 })
}
/** The pointer beside a button's words, not on them: by a short button's end,
 *  and at the foot of a long one. */
const BESIDE = { x: 0.92, y: 0.72 }
const FOOT = { x: 0.9, y: 0.88 }
/** The camera goes there, over `dur` frames. */
const pan = async (t, target, o = {}) =>
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, ...CLOSE, dur: 18, ...o })
/** A ring round a thing, with air beside it; round the words alone with
 *  `text`, where what holds them is as wide as the panel. */
const ring = async (t, target, { text, x = text ? 5 : 2, y = 2, ...o } = {}) => {
  const all = await Promise.all((Array.isArray(target) ? target : [target]).map((one) => {
    if (!one.evaluate) return one
    return one.first().evaluate((el, text) => {
      const words = document.createRange()
      words.selectNodeContents(el)
      const r = (text ? words : el).getBoundingClientRect()
      return { x: r.x, y: r.y, w: r.width, h: r.height }
    }, !!text)
  }))
  const left = Math.min(...all.map((r) => r.x)) - x
  const top = Math.min(...all.map((r) => r.y)) - y
  const rect = { x: left, y: top, w: Math.max(...all.map((r) => r.x + r.w)) + x - left, h: Math.max(...all.map((r) => r.y + r.h)) + y - top }
  t.push({ kind: 'mark', rect: await t.rect(rect), pad: 0, for: 1.8, ...o })
}
/** The camera is there at once, for a screen that is new all over. */
const cut = async (t, target, on, o = {}) =>
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, ...CLOSE, on, dur: 2, ...o })
/** Out of sight: put something at a height in the panel. */
const place = async (target, y) =>
  target.first().evaluate((el, y) => {
    let box = el.parentElement
    while (box && !(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
    if (box) box.scrollTop += el.getBoundingClientRect().top - y
  }, y)
/** The button with the words on it: the panel's bar has an icon of the same name. */
const addTarget = (t) => rail(t).locator('button').filter({ hasText: 'Add a target' })
/** The button that keeps the target being added. */
const add = (t) => rail(t).locator('.formfoot .btn-primary')
/** Where something stands in the week: its whole tile, the `n`th of that name. */
const tile = (t, text, n = 0) => t.eval(([text, n]) => {
  const words = [...document.querySelectorAll('main.cal *')].filter((e) => !e.children.length && e.textContent.trim() === text)
  const tiles = words.map((e) => {
    while (e && getComputedStyle(e).position !== 'absolute') e = e.parentElement
    return e
  }).filter((e) => e && e.getBoundingClientRect().width > 40)
  const r = tiles[n].getBoundingClientRect()
  return { x: r.x, y: r.y, w: r.width, h: r.height }
}, [text, n])
const blur = (t) => t.eval(() => document.activeElement?.blur())

const NEW_PLAN =
  'Three runs a week: Monday and Wednesday at 6:30 in the evening, and a longer one at the weekend.\n\n' +
  'The long run stays at 8 km until January, then grows by 1 km a month.'

export default {
  id: 'goals',
  title: 'Goals that move',
  promise: 'Count it, plan it, find what helps.',
  about: 'Give a goal something to count, make a plan with Jatayu at times you’re free, and find out whether a change helps.',
  app: 'health',
  symbol: 'target',
  help: ['goals', 'karma'],
  open: { ...world, now: DAYS.start },

  stage: async (t) => {
    await go(t, 'ready')
    await t.page.locator('.side-nav').getByRole('button', { name: /^All goals/ }).first().click()
    await t.settle(900)
    for (const day of ['missed', 'early', 'answer']) {
      await t.use(day, { ...world, now: DAYS[day] })
      await t.wait(2000)
      await go(t, 'open', day === 'missed' ? 'goal-run' : 'goal-sleep', day === 'missed' ? 'plan' : 'experiments')
      await t.settle(900)
      if (day === 'missed') continue
      // The page names what is changing once the form has been open.
      await by(t, 'Try something').click()
      await t.settle(500)
      await t.page.getByRole('dialog').getByRole('button', { name: 'Cancel', exact: true }).click()
      await t.settle(400)
    }
    await t.use('app')
    await t.page.mouse.move(AWAY.x, AWAY.y)
  },

  beats: [
    {
      id: 'goal',
      chapter: 'Give it something to count',
      say: 'You set a goal in January. When did you last touch it? All goals, in Tasks, tells you. Give it something to count.',
      film: async (t) => {
        await t.show()
        await ring(t, t.page.locator('.side-nav').getByRole('button', { name: /^All goals/ }).first(), { on: 'All', for: 1 })
        await ring(t, t.page.getByRole('button', { name: 'Tasks', exact: true }).first(), { on: 'Tasks', for: 0.6 })
        await pan(t, shot(328, 48, 952), { on: 'Tasks>', dur: 18 })
        await ring(t, t.page.locator('main.todo').getByText('January 4', { exact: true }).first(), { text: true, on: 'tells>', for: 0.8 })
        await t.click(goal(t, 'Run 10 km by March'), { on: 'Give', settle: 900, away: AWAY, at: { x: 0.3, y: 0.5 } })
        await glide(t, addTarget(t), addTarget(t), 125, 'something')
        t.hide()
      },
    },
    {
      id: 'target',
      say: 'Press Add a target. Hours you log, books you finish, screen time, and workouts in Health count themselves. Say, three runs a week. It’s already found two.',
      film: async (t) => {
        const count = t.page.locator('#t-measure')
        const line = rail(t).locator('.draft .line').first()
        const pick = async (label) => {
          await count.selectOption({ label })
          await blur(t)
        }
        await t.click(addTarget(t), { on: 'Add', settle: 500, away: AWAY, at: FOOT, then: () => place(count, 260) })
        t.hide()
        t.push({ kind: 'cam', rect: await t.rect(await near(count, 66)), ...CLOSE, on: 'target', dur: 16 })
        await t.change(async () => pick('Time filed under this goal'), { on: 'Hours' })
        await t.change(async () => pick('Books: read'), { on: 'books' })
        await t.change(async () => {
          await pick('Screen time (all)')
          await rail(t).getByLabel('Bound').selectOption({ label: 'At most' })
          await blur(t)
        }, { on: 'screen' })
        await t.change(async () => {
          await pick('Workouts from Health')
          await t.page.locator('#t-activity').selectOption({ label: 'Running' })
          await rail(t).getByLabel('Bound').selectOption({ label: 'At least' })
          await blur(t)
        }, { on: 'workouts' })
        await glide(t, rail(t).locator('.formfoot'), line, 62, 'Say', { frames: 16, dur: 18 })
        await t.change(async () => {
          await rail(t).getByLabel('Amount').fill('3')
          await blur(t)
        }, { on: 'three' })
        await ring(t, line, { on: 'three>', for: 1 })
        await t.click(add(t), { on: 'week', settle: 900, away: AWAY, at: BESIDE, then: () => place(rail(t).getByText('Running from Health'), 300) })
        t.hide()
        await pan(t, await near(rail(t).getByText('Running from Health'), 90), { on: 'It’s', dur: 14 })
        await ring(t, rail(t).getByText(/2 this week/), { text: true, on: 'found', for: 2 })
      },
    },
    {
      id: 'tiny',
      pause: 0.05,
      say: 'A daily target can have a tiny version. Stretch ten minutes, or two on a hard day. Both count.',
      film: async (t) => {
        const count = t.page.locator('#t-measure')
        await t.click(addTarget(t), { on: 0.2, settle: 500, away: AWAY, at: { x: 0.6, y: 0.92 }, then: () => place(count, 200) })
        t.hide()
        t.push({ kind: 'cam', rect: await t.rect(await near(count, 12)), ...CLOSE, on: 'target', dur: 14 })
        await t.change(async () => {
          await count.selectOption({ label: 'Something new…' })
          await rail(t).getByLabel('Name').fill('Stretching')
          await rail(t).getByLabel('Period').selectOption({ label: 'a day' })
          await rail(t).getByLabel('Amount').fill('10')
          await blur(t)
        }, { on: 'target' })
        await ring(t, rail(t).locator('.line.tiny'), { text: true, on: 'tiny', for: 1.1 })
        await ring(t, rail(t).getByLabel('Amount').last(), { on: 'ten', for: 0.9 })
        await t.change(async () => {
          await rail(t).getByLabel('Tiny version').last().fill('2')
          await blur(t)
        }, { on: 'two' })
        await t.change(async () => {
          await add(t).click()
          await t.settle(700)
          await go(t, 'log', 'Stretching', 2)
          await place(rail(t).getByText('Running from Health'), 280)
        }, { on: 'day', settle: 700 })
        await cut(t, await near(rail(t).getByText('Running from Health'), 52), 'day')
        await ring(t, [rail(t).getByText(/2m today/), rail(t).getByText('done', { exact: true })], { x: 5, on: 'Both', for: 2 })
      },
    },
    {
      id: 'plan',
      chapter: 'Turn it into a plan',
      quotes: 'sam',
      say: 'Now open Plan, and press Plan it with Jatayu. It reads your calendar, and asks what got in the way. “My left knee gets sore.”',
      pause: 0.45,
      film: async (t) => {
        await place(tab(t, 'plan'), 165)
        await t.settle(300)
        await t.show({ on: 0 })
        await cut(t, side(104), 0)
        await t.click(tab(t, 'plan'), { on: 'Plan', settle: 600, at: BESIDE })
        await t.expectTurn({ title: 'A plan for the run' })
        await t.click(by(t, 'Plan it with Jatayu'), { on: 'Plan#2', settle: 1500, away: AWAY, at: FOOT })
        t.hide()
        await pan(t, CHAT(90), { on: 'Jatayu', dur: 22 })
        await t.turn([
          { tool: 'list_events', args: {}, summary: '19 results', took: 0.5 },
          'You ran twice this week, so three is a fair start. These times look free:\n\n- Monday and Wednesday, 6:30 in the evening\n- Saturday at 10 in the morning, or Sunday when there’s a market\n\nWhat got in the way last time?',
        ], { on: 'reads', words: 4, fps: 16 })
        const asked = await t.page.getByText('What got in the way last time?').last().boundingBox()
        await pan(t, talk(asked.y - 10, 800), { on: 'way', dur: 20 })
        await t.expectTurn()
        const answer = 'My left knee gets sore.'
        await t.page.getByPlaceholder(/Ask or tell/).click()
        await t.frames(Math.ceil(answer.length / 2), (i) => t.page.keyboard.type(answer.slice(i * 2, i * 2 + 2)), { fps: 11, on: 'My', sound: 'type' })
        await t.page.keyboard.press('Enter')
        await t.settle(300)
        await t.show({ fade: 3 })
        // The card is up while the last word is said, so there is time to read it.
        await t.turn(['Then that’s a limit. Here’s the plan.'], { on: 9.15, end: false, words: 8, fps: 20 })
        await t.turn([{ ask: KEEP }], { on: 9.4, end: false })
        const text = await t.page.getByText('goal: Run 10 km by March').last().boundingBox()
        const save = await t.page.getByRole('button', { name: 'Save', exact: true }).last().boundingBox()
        await pan(t, talk(text.y - 7, save.y + save.height + 18), { dur: 16 })
      },
    },
    {
      id: 'agreed',
      say: 'Check the plan, and press Save. The knee’s in it, under Never more than. The runs become tasks, at times you’re free: Saturday’s the market, so the long run’s on Sunday.',
      film: async (t) => {
        await t.click(t.page.getByRole('button', { name: 'Save', exact: true }).last(), {
          on: 'Save>',
          settle: 500,
          away: AWAY,
          at: BESIDE,
          then: async () => {
            // The plan is kept, and its sessions are written straight after.
            await go(t, 'plan')
            await go(t, 'sessions')
            await t.eval(([kept, next]) => {
              const say = (e) => window.__jlTurns.now.onEvent(e)
              say({ type: 'toolFinished', callId: kept, name: 'write_plan', ok: true, summary: '' })
              say({ type: 'toolStarted', callId: next, name: 'plan_sessions', arguments: {} })
              say({ type: 'toolFinished', callId: next, name: 'plan_sessions', ok: true, summary: '' })
            }, [`call-${t.calls}`, `call-${++t.calls}`])
          },
        })
        t.hide()
        const limit = rail(t).getByText('Three runs a week. Stop if the left knee hurts.')
        await pan(t, shot(502, (await limit.boundingBox()).y - 37, PANEL), { on: 'in', dur: 20 })
        await ring(t, [rail(t).getByText('Never more than', { exact: true }), limit], { text: true, on: 'under', for: 1.7 })
        await ring(t, rail(t).locator('.sessions').first(), { x: 5, y: 0, on: 'runs', for: 1.5 })
        await t.turn(['\n\nYour first five runs are in.'], { on: 'become', words: 9 })
        await go(t, 'week')
        await t.wait(1500)
        await t.settle(900)
        await t.show({ on: 'times' })
        await cut(t, null, 'times')
        await ring(t, await tile(t, 'Easy run'), { on: 'you’re', for: 1 })
        await ring(t, await tile(t, 'Easy run', 1), { on: 'you’re', for: 1 })
        await pan(t, shot(720, 100, 560), { on: 'Saturday’s', pad: 1, max: 2.2 })
        await ring(t, await tile(t, 'Long run'), { on: 'long', for: 2 })
      },
    },
    {
      id: 'dial',
      chapter: 'Choose how much it helps',
      say: 'How much help? Quiet only counts. Nudge plans sessions and suggests changes. Push also moves a missed run without asking. The goal stays yours.',
      film: async (t) => {
        const done = rail(t).getByText('What done looks like')
        await go(t, 'tasks')
        await go(t, 'open', 'goal-run', 'overview')
        await t.settle(900)
        await place(done, 260)
        await t.settle(300)
        await t.show({ on: 0 })
        await cut(t, null, 0)
        await pan(t, await near(done, -30), { on: 0.3, dur: 20 })
        const level = (name) => rail(t).getByRole('radio', { name, exact: true })
        await t.click(level('Quiet'), { on: 'Quiet', settle: 500, away: AWAY, at: BESIDE })
        await t.click(level('Nudge'), { on: 'Nudge', settle: 500, away: AWAY, at: BESIDE })
        await t.click(level('Push'), { on: 'Push', settle: 500, away: AWAY, at: BESIDE })
        await ring(t, rail(t).getByText(/^Also moves missed/), { text: true, on: 'moves', for: 2 })
        t.hide({ on: 'asking' })
        await pan(t, await near(done, 12), { on: 'The', dur: 14 })
        const b = await done.first().boundingBox()
        await ring(t, { x: b.x, y: b.y, w: 366, h: 58 }, { x: 5, on: 'yours', for: 1.8 })
      },
    },
    {
      id: 'missed',
      chapter: 'When a week goes wrong',
      say: 'You skip Wednesday’s run, and by morning it’s down for tonight. For that, turn on the nightly review in Settings, under Assistant. It sends your day to your AI provider. Activity says why it moved, with an Undo.',
      film: async (t) => {
        await t.use('missed')
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.show({ on: 0 })
        await cut(t, await near(rail(t).getByText('Coming up'), 80), 0)
        await ring(t, rail(t).locator('.sessions li').first(), { x: 5, y: 0, on: 'down', for: 1 })
        // Where it is turned on: the window first, then the page's name, its
        // tab, the switch and what it sends, all in one picture.
        await go(t, 'settings', 'assistant', 'proactive')
        const review = t.page.getByText('Let Jatayu review your day')
        await review.waitFor()
        await t.settle(900)
        // Whose model it is: a real company's name.
        await t.eval(() => {
          for (const el of document.querySelectorAll('main *, .settings *')) if (!el.children.length && / at (OpenAI|Anthropic|Google)/.test(el.textContent)) el.style.visibility = 'hidden'
        })
        await t.show({ on: 'For#2' })
        await cut(t, null, 'For#2')
        await ring(t, t.page.getByRole('button', { name: 'Settings', exact: true }).first(), { on: 'Settings', for: 0.6 })
        await ring(t, page(t, /^Assistant/), { on: 'under', for: 1 })
        await pan(t, SETTINGS, { on: 'Assistant>', dur: 18 })
        await ring(t, t.page.getByRole('tab', { name: 'Initiative' }), { on: 'It', for: 0.5 })
        await ring(t, t.page.getByRole('switch', { name: /^Let Jatayu review/ }), { x: 5, y: 5, on: 'day', for: 1.6 })
        await go(t, 'settings', 'activity', 'changes')
        await t.page.getByText(/^Moved “Easy run”/).waitFor()
        await t.settle(700)
        await t.show({ on: 'Activity' })
        await cut(t, null, 'Activity')
        await ring(t, page(t, /^Activity/), { on: 'Activity', for: 0.6 })
        await pan(t, SETTINGS, { on: 'says', dur: 16 })
        await ring(t, t.page.getByRole('tab', { name: /^Changes/ }), { on: 'why', for: 0.4 })
        await ring(t, { x: 384, y: 330, w: 510, h: 44 }, { on: 'moved', for: 0.9 })
        await t.point(t.page.getByRole('button', { name: /^Undo/ }), { on: 'Undo', at: BESIDE })
        t.hide({ on: 'end' })
      },
    },
    {
      id: 'edit',
      pause: 0.15,
      say: 'If the plan’s wrong, press Edit. It asks why, and keeps the old version.',
      film: async (t) => {
        await go(t, 'closeSettings')
        await go(t, 'open', 'goal-run', 'plan')
        await t.settle(900)
        await t.show({ on: 0 })
        await cut(t, side(157), 0)
        await t.click(by(t, 'Edit'), { on: 'Edit', settle: 500, away: AWAY, at: BESIDE })
        t.hide()
        const reason = t.page.locator('#plan-reason')
        await t.page.locator('#plan-prose').fill(NEW_PLAN)
        await blur(t)
        await glide(t, reason, rail(t).getByText('Never more than', { exact: true }), 24, 'It', { frames: 14, dur: 16 })
        const why = 'Sleeping badly, so the long run waits.'
        await reason.click()
        await t.frames(Math.ceil(why.length / 3), (i) => t.page.keyboard.type(why.slice(i * 3, i * 3 + 3)), { fps: 22, on: 'why', sound: 'type' })
        const earlier = rail(t).getByText('Earlier versions', { exact: true })
        await t.click(by(t, 'Save'), {
          on: 'old',
          settle: 900,
          away: AWAY,
          at: BESIDE,
          then: async () => {
            await t.settle(900)
            await rail(t).getByRole('button', { name: /earlier version/ }).click()
            await blur(t)
            await t.settle(300)
            await place(earlier, 640)
          },
        })
        t.hide()
        await cut(t, await near(earlier, 90), 'old')
        await ring(t, rail(t).locator('.verbtn').first(), { text: true, on: 'version', for: 1.5 })
      },
    },
    {
      id: 'try',
      chapter: 'Find out what helps',
      quotes: 'sam',
      pause: 0.45,
      say: 'Sleeping badly? In Experiments, press Try something. “Does magnesium help my sleep?” Pick a tracker to watch, when to look again, and what’s changing: here, a supplement from Health.',
      film: async (t) => {
        await t.show({ on: 0 })
        await cut(t, shot(328, 48, 952), 0)
        await t.click(goal(t, 'Asleep by 11:30'), { on: 'badly', settle: 800, away: AWAY, at: { x: 0.55, y: 0.5 } })
        await pan(t, side(104), { on: 'In', dur: 18 })
        await t.click(tab(t, 'experiments'), { on: 'Experiments', settle: 600, at: BESIDE })
        await t.click(by(t, 'Try something'), { on: 'Try', settle: 700, away: { x: 100, y: 780 }, at: FOOT })
        t.hide()
        await pan(t, shot(300, 105, 680), { on: 'something', dur: 18 })
        await t.type('Does magnesium help my sleep?', { target: '#x-question', on: 'Does', cps: 20, every: 1 })
        await ring(t, t.page.locator('[role=dialog]').getByText('How I slept'), { text: true, on: 'tracker', for: 0.9 })
        await t.change(async () => {
          await t.page.getByRole('radio', { name: 'Use days I have' }).click()
          await blur(t)
        }, { on: 'when', settle: 900 })
        await pan(t, shot(300, 300, 680), { on: 'when', dur: 16 })
        await ring(t, t.page.locator('#x-by'), { on: 'look', for: 0.6 })
        await t.change(async () => {
          await t.page.locator('#x-change').selectOption('medication')
          await blur(t)
        }, { on: 'what’s', settle: 900 })
        await ring(t, t.page.locator('#x-change'), { on: 'changing', for: 0.7 })
        await t.change(async () => {
          await t.page.locator('[role=dialog] select').last().selectOption({ label: 'Magnesium' })
          await blur(t)
        }, { on: 'supplement', settle: 900 })
        await ring(t, t.page.locator('[role=dialog] select').last(), { on: 'supplement>', for: 0.8 })
        await t.click(by(t, 'Start'), { on: 'end', settle: 900, away: AWAY, at: BESIDE })
        t.hide({ on: 'end' })
        // It is under the goal now, running.
        await cut(t, await near(rail(t).getByText('Does magnesium help my sleep?'), 145), 'end')
      },
    },
    {
      id: 'early',
      say: 'Four nights in, it’s too early: it wants a week before, a week after, and a change you’ve kept up.',
      film: async (t) => {
        await t.use('early')
        await rail(t).getByText('Does magnesium help my sleep?').click()
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.settle(700)
        await t.show({ on: 0 })
        const table = rail(t).locator('table').first()
        await cut(t, await near(rail(t).getByText('Does magnesium help my sleep?'), 12), 0)
        await pan(t, await near(table, 60), { on: 'in', dur: 18 })
        await ring(t, rail(t).getByText(/^Too early to say/), { text: true, on: 'early', for: 1.1 })
        await ring(t, table.locator('td').nth(0), { text: true, on: 'week', for: 1.1 })
        await ring(t, table.locator('td').nth(1), { text: true, on: 'week#2', for: 1.1 })
        await ring(t, rail(t).getByText(/^Done 3 of 4/), { text: true, on: 'change', for: 1.7 })
      },
    },
    {
      id: 'answer',
      say: 'Three weeks in, the nightly review has a verdict. 5.5 out of ten before, 5.7 after: it didn’t help. Keep or Drop: you decide. And that goal from January? You ran on Wednesday.',
      pause: 0.1,
      film: async (t) => {
        await t.use('answer')
        await rail(t).getByText('Does magnesium help my sleep?').click()
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.settle(700)
        const table = rail(t).locator('table').first()
        const verdict = rail(t).getByText(/It did not help/).first()
        await place(table, 200)
        await t.settle(300)
        await t.show({ on: 0 })
        await cut(t, await near(table, 46), 0)
        await ring(t, table.locator('td').nth(0), { text: true, on: '5.5', for: 2 })
        await ring(t, table.locator('td').nth(1), { text: true, on: '5.7', for: 1.8 })
        await ring(t, verdict, { text: true, x: 3, on: 'didn’t', for: 1.4 })
        await pan(t, await near(verdict, 40), { on: 'Keep', dur: 16 })
        await t.click(by(t, 'Drop'), { on: 'Drop', settle: 800, away: AWAY, at: BESIDE })
        t.hide()
        const dropped = rail(t).getByText('Dropped', { exact: true })
        await cut(t, await near(dropped, 90), 'Drop')
        await ring(t, dropped, { text: true, on: 'you', for: 0.9 })
        await go(t, 'list')
        await t.settle(700)
        await t.show({ on: 'And' })
        await cut(t, shot(328, 48, 952), 'And')
        await ring(t, goal(t, 'Run 10 km by March').getByText('Run 10 km by March', { exact: true }), { text: true, on: 'goal', for: 1.2 })
        await ring(t, goal(t, 'Run 10 km by March').getByText('Wednesday', { exact: true }), { text: true, on: 'ran', for: 2 })
      },
    },
    {
      id: 'recap',
      say: 'Give one goal something to count. Plan it with Jatayu. Not sure what helps? Try it.',
      recap: [
        { text: 'Add a target to one goal', on: 'Give' },
        { text: 'Press Plan it with Jatayu', on: 'Plan' },
        { text: 'Try one change for three weeks', on: 'Try' },
      ],
    },
  ],
}

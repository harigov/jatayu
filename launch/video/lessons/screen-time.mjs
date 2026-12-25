// Screen time: the afternoon that went, where it went, and how to keep the
// next one.

import { ANDROID, BROWSER, closed, IPHONE, serveExtension, staging, wordsRect } from '../capture/scenes/lesson-screen-time.mjs'
import { openDesk } from '../capture/desk.mjs'

const by = (t, name) => t.page.getByRole('button', { name, exact: true }).first()
const nav = (t, name) => t.page.locator('.side-nav').getByRole('button', { name }).first()
/** What a close camera sees: a piece of the window in the window’s own shape. */
const shot = (x, y, w) => ({ x, y, w, h: w * 0.625 })
const CLOSE = { pad: 1, max: 3.2 }
/** The page of an app without its sidebar, wide and close. */
const PAGE = shot(328, 48, 944)
/** The sidebar and the start of the page, for a click in the sidebar. */
const SIDEBAR = shot(80, 48, 800)
/** Where the pointer rests on a button and on a row, so the word on it can be read. */
const LOW = { x: 0.62, y: 0.92 }
const SIDE = { x: 0.8, y: 0.6 }
/** The camera on a picture that has been taken: there at once, for a screen
 *  that is new all over, or in `dur` frames. `t.look` takes another first,
 *  which costs a third of a second where things follow close on each other. */
const cut = async (t, target, on, o = {}) =>
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad: o.pad ?? 1, max: o.max ?? 3.2, on, dur: o.dur ?? 2 })
const store = (t, fn, arg) => t.eval(async ([fn, arg]) => {
  const { screentime } = await window.__jl.mod('/src/lib/screentime/screentime.svelte.ts')
  return new Function('screentime', 'arg', `return (${fn})(screentime, arg)`)(screentime, arg)
}, [String(fn), arg])
/** Part of a day on the laptop's track, in hours. */
const hours = (t, from, to) => t.eval(([from, to]) => {
  const r = [...document.querySelectorAll('.device')].find((d) => /laptop/.test(d.textContent)).querySelector('.track').getBoundingClientRect()
  return { x: r.x + (r.width * from) / 24, y: r.y, w: (r.width * (to - from)) / 24, h: r.height }
}, [from, to])
/** A ring on a picture that has been taken, as `cut` is to `look`. */
const ring = async (t, target, o) => t.push({ kind: 'mark', rect: await t.rect(target), pad: 6, ...o })
/** Two rings at the same moment. */
const marks = async (t, [first, ...rest], o) => {
  await t.mark(first, o)
  for (const m of rest) await ring(t, m, o)
}
/** A row of the day's list. */
const run = (t, i) => t.page.locator('.runs li').nth(i)
const app = (t, name) => t.page.locator('.apps li').filter({ has: t.page.locator(`input.name[aria-label="Name of ${name}"]`) }).first()
const THURSDAY = '2026-12-03'

export default {
  id: 'screen-time',
  title: 'Screen time',
  promise: 'Find the lost afternoon. Keep the next one.',
  about: 'See which apps and websites took your time, close the sites you choose while you work, and set a goal for the rest.',
  app: 'screentime',
  symbol: 'hourglass',
  help: ['screen-time'],
  // The assistant's panel is as wide as its question and answer need, and the
  // pictures are large enough for a camera that comes close.
  open: { section: 'screentime', dpr: 3, init: `try { localStorage.setItem('jatayu:assistant-width', '560') } catch {}`, ...staging },

  stage: async (t) => {
    await t.page.emulateMedia({ reducedMotion: 'reduce' })
    await store(t, (s) => {
      s.setRange('week')
      s.step(-1)
    })
    // The line under an app's name has lost the space after its dot
    // (ScreenTimeApps.svelte).
    await t.eval(() => {
      const mend = () => {
        for (const key of document.querySelectorAll('.apps .key')) for (const n of key.childNodes) if (n.nodeType === 3 && n.data.endsWith('·')) n.data += '\u00a0'
      }
      new MutationObserver(mend).observe(document.body, { childList: true, subtree: true })
    })
    await t.settle(900)
  },

  beats: [
    {
      id: 'counts',
      chapter: 'Find the lost hours',
      say: 'You sat down after lunch, and now it’s dark. Where did the afternoon go? Screen time counts only what’s in front of you: apps on your computer, websites with the browser extension, and your Android phone once you turn it on there. It stays in your vault.',
      film: async (t) => {
        await t.show()
        await t.look(SIDEBAR, { on: 'counts', ...CLOSE, dur: 40 })
        await t.mark(nav(t, /^laptop/), { on: 'computer', for: 1.3 })
        await t.mark(nav(t, /^Sam’s phone/), { on: 'phone', for: 1.6 })
        await t.look(PAGE, { on: 'stays', ...CLOSE, dur: 34 })
      },
    },
    {
      id: 'day',
      say: 'Here’s last week. Click the day you lost to open its Timeline: drawing all morning, then two hours of something else. Mostly, the news.',
      film: async (t) => {
        // Where last week is chosen: Week, and one back.
        await t.mark([by(t, 'Previous'), t.page.getByText('Nov 29 – Dec 5').first(), t.page.getByRole('button', { name: 'Week', exact: true }).or(t.page.getByRole('radio', { name: 'Week' })).or(t.page.getByRole('tab', { name: 'Week' })).first()], { on: 'last', for: 1, pad: 6 })
        await t.click(t.page.locator('.plot .slot').nth(4), { on: 'Click', settle: 900, away: { x: 760, y: 24 } })
        t.hide()
        await t.mark(await hours(t, 9.53, 12.47), { on: 'drawing', for: 1.3, pad: 4 })
        await t.mark(await hours(t, 14.37, 16.4), { on: 'two', for: 0.9, pad: 4 })
        const news = run(t, 13)
        await t.reveal(news, { on: 'else', to: 'center', frames: 20 })
        const r = await news.boundingBox()
        await cut(t, shot(346, r.y + r.height / 2 - 180, 604), undefined, { dur: 20 })
        await marks(t, [11, 13].map((i) => [run(t, i).locator('.name'), run(t, i).locator('.cat')]), { on: 'news', for: 1.4 })
      },
    },
    {
      id: 'name',
      chapter: 'Name it once',
      say: 'Gray means no category. In Apps & sites, pick one, or type a new one. Then click the name to fix it.',
      film: async (t) => {
        await marks(t, [11, 13].map((i) => [run(t, i).locator('.dot'), run(t, i).locator('.cat')]), { on: 'means', for: 1.1 })
        await t.look(SIDEBAR, { on: 'category', ...CLOSE, dur: 20 })
        await t.click(nav(t, /^Apps & sites/), { on: 'Apps', at: SIDE, settle: 800 })
        await t.look(PAGE, { on: 'sites', ...CLOSE, dur: 22 })
        await t.click(by(t, 'Category of harbourreview.example: no category'), { on: 'pick', at: LOW, settle: 300 })
        await t.type('News', { on: 'one', cps: 11, every: 1, settle: 200 })
        await t.click(t.page.getByText('New category “News”'), { on: 'one#2', at: { x: 0.8, y: 0.8 }, settle: 600 })
        const field = app(t, 'harbourreview.example').locator('input.name')
        await t.click(field, { on: 'Click', at: { x: 0.36, y: 0.75 }, settle: 100, then: () => t.eval(() => document.activeElement.select()) })
        await t.type('The Harbour Review', { on: 'name', cps: 24, every: 2, settle: 100 })
        t.hide()
        await t.page.keyboard.press('Enter')
        await t.settle(500)
        await t.show()
      },
    },
    {
      id: 'ignore',
      say: 'If something shouldn’t count, press the eye to ignore it. Do this once, and every chart follows, old days too.',
      film: async (t) => {
        // Between the page's heading and the assistant's button, neither of them cut.
        await t.look(shot(337, 152.5, 928), { on: 0, ...CLOSE })
        await t.reveal(app(t, 'tidepool'), { on: 0.1, to: 'center', frames: 26 })
        await t.click(app(t, 'tidepool').getByRole('button', { name: /^Ignore Tidepool/ }), { on: 'eye', at: { x: 0.7, y: 0.76 }, settle: 600 })
        await t.look(SIDEBAR, { on: 'Do', ...CLOSE, dur: 18 })
        await t.click(nav(t, /^Timeline/), { on: 'every', at: SIDE, settle: 900, away: { x: 760, y: 24 } })
        t.hide()
        await t.look(PAGE, { ...CLOSE, dur: 20 })
        await t.mark(await hours(t, 14.37, 16.4), { on: 'old', for: 1.6, pad: 4 })
      },
    },
    {
      id: 'week',
      say: 'Now open Summary, and click News: seven hours last week, a third more than the week before.',
      film: async (t) => {
        await t.look(SIDEBAR, { on: 0, ...CLOSE, dur: 14 })
        const news = t.page.locator('.key .entry').filter({ hasText: 'News' }).first()
        await t.click(nav(t, /^Summary/), { on: 0.7, at: SIDE, settle: 900, then: async () => {
          await news.waitFor()
          await news.evaluate((e) => e.scrollIntoView({ block: 'center' }))
        } })
        const b = await news.boundingBox()
        await t.look(shot(330, b.y - 150, 478), { ...CLOSE, dur: 16 })
        await t.click(news, { on: 'News', at: { x: 0.36, y: 0.8 }, settle: 900, away: { x: 760, y: 24 } })
        t.hide()
        await t.reveal(t.page.locator('.filtered'), { to: 'start', frames: 12 })
        await cut(t, shot(336, 96, 500), undefined, { dur: 20 })
        await t.mark(t.page.getByText('+33% on the week before'), { on: 'third', for: 1.9 })
      },
    },
    {
      id: 'kinds',
      chapter: 'Set a limit',
      say: 'So set a limit: open Recording settings, then Limits, and add the site. Minutes a day closes it when time is up. Sessions opens it fifteen minutes at a time. Block keeps it closed.',
      film: async (t) => {
        await t.look(SIDEBAR, { on: 0, ...CLOSE, dur: 20 })
        await t.click(nav(t, /^Recording settings/), { on: 'Recording', at: SIDE, settle: 900 })
        await t.look(shot(328, 60, 944), { on: 'settings>', ...CLOSE, dur: 20 })
        await t.click(t.page.getByRole('tab', { name: 'Limits' }), { on: 'Limits', at: LOW, settle: 500 })
        await t.click(by(t, 'Add a limit'), { on: 'add', at: LOW, settle: 500, away: { x: 760, y: 24 }, then: () => t.eval(() => {
          // The example in the empty field names real sites. And the form is
          // the page's last thing, so there is room made to bring it up.
          document.querySelector('form.set-rows textarea').placeholder = ''
          const room = document.createElement('div')
          room.id = 'room'
          room.style.height = '260px'
          document.querySelector('form.set-rows').closest('.pane').append(room)
        }) })
        t.hide()
        // The site and the kinds of limit are in one picture, so the site
        // stands in its field for as long as the kinds are talked about.
        const row = (name) => t.page.locator('form.set-rows .set-row').filter({ hasText: name }).first()
        await t.look(shot(328, 82, 944), { on: 4.75, ...CLOSE, dur: 10 })
        await t.reveal(row(/^\s*Websites/), { on: 4.7, to: 'start', frames: 10 })
        await t.type('harbourreview.example', { target: row(/^\s*Websites/).locator('textarea'), on: 'site', cps: 42, every: 3, settle: 100 })
        await t.eval(() => document.activeElement.blur())
        await t.settle(200)
        await t.show()
        const type = (n) => row(/^\s*Type/).getByRole('radio', { name: n }).or(row(/^\s*Type/).getByRole('button', { name: n, exact: true })).first()
        await t.mark(type(/^Minutes/), { on: 'day', for: 1.5 })
        await t.click(type('Sessions'), { on: 'Sessions', at: LOW, settle: 400 })
        await t.click(type('Block'), { on: 'Block', at: LOW, settle: 400 })
        t.hide()
        // Up to the days and the hours, which are next.
        await t.frames(14, (i, n) => t.eval((k) => {
          const s = window.__jlScroll
          s.box.scrollTop = s.y + 150 * k * k * (3 - 2 * k)
        }, (i + 1) / n), { on: 'closed' })
      },
    },
    {
      id: 'block',
      say: 'Let’s block the news: Monday to Friday, nine to five. Press Add limit.',
      film: async (t) => {
        const spots = []
        for (const d of ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday']) spots.push(await t.page.locator(`.daypicker button[aria-label="${d}"]`).boundingBox())
        const at = (i) => ({ x: spots[i].x + spots[i].width / 2, y: spots[i].y + spots[i].height * 0.9 })
        await t.click(t.page.locator('.daypicker button[aria-label="Monday"]'), { on: 'news', at: { x: 0.5, y: 0.9 }, settle: 100 })
        await t.frames(24, async (i) => {
          const k = Math.floor(i / 6)
          const f = Math.min(1, ((i % 6) + 1) / 3)
          const p = { x: at(k).x + (at(k + 1).x - at(k).x) * f, y: at(k).y }
          await t.page.mouse.move(p.x, p.y)
          if (i % 6 === 3) await t.page.mouse.click(p.x, p.y)
          return p
        }, { on: 'Monday', fps: 30 })
        await t.click(t.page.getByRole('switch', { name: /Only between certain hours/ }), { on: 'nine', at: LOW, settle: 400 })
        // As soon as it is said, so the new limit stands there for a moment.
        await t.click(by(t, 'Add limit'), { on: 'Press', at: { x: 0.7, y: 0.85 }, settle: 900, away: { x: 760, y: 24 }, then: () => t.eval(() => document.getElementById('room').remove()) })
        t.hide()
        await t.eval(() => document.querySelectorAll('*').forEach((e) => e.scrollTop && (e.scrollTop = 0)))
        await t.look(shot(356, 78, 600), { ...CLOSE, dur: 12 })
      },
    },
    {
      id: 'closed',
      say: 'At half past two, you open it out of habit. This page says when it opens again. With Sessions, you’d start one here.',
      film: async (t) => {
        const d = await openDesk({ now: '2026-12-07T14:35:00Z' })
        await serveExtension(d.page)
        await t.use('desk', d.surface)
        await d.win('browser', { title: 'New tab', x: 150, y: 66, w: 980, h: 690, kind: '', html: BROWSER })
        await t.settle(500)
        await t.show()
        await cut(t, { x: 130, y: 50, w: 1020, h: 637 }, 0)
        await t.click(t.page.locator('#browser .tile').nth(1), { on: 'habit', at: { x: 0.68, y: 0.5 }, settle: 700, away: { x: 640, y: 20 }, then: () => closed(t.page, 'news') })
        t.hide()
        await t.look({ x: 320, y: 215, w: 660, h: 412 }, { on: 'This', ...CLOSE, dur: 22 })
        const page = t.page.frameLocator('#browser iframe')
        await t.mark(await wordsRect(page.locator('#opens'), t.page.locator('#browser iframe')), { on: 'when', for: 1.4 })
        await t.change(async () => {
          await closed(t.page, 'video')
          await t.wait(400)
        }, { on: 'With', settle: 400 })
        await t.point(page.locator('#start'), { on: 'start', at: { x: 0.93, y: 0.8 } })
      },
    },
    {
      id: 'where',
      chapter: 'Know what closes what',
      say: 'The browser extension closes websites. On Android, Focus guard closes apps, once you turn it on and allow what it asks for. iPhone apps can’t be closed yet, and apps on a computer are only counted.',
      film: async (t) => {
        t.hide({ on: 0 })
        // Wide enough that the page's last line stands clear of the caption.
        await t.look({ x: 80, y: 50, w: 1120, h: 700 }, { on: 0, ...CLOSE })
        await t.mark(t.page.locator('#browser .ext'), { on: 'extension', for: 1.5 })
        t.words('Get it in Settings → Connections → Browser', { on: 'extension', for: 2.2 })
        const limits = async (name, o) => {
          await t.use(name, { kind: 'phone', section: 'screentime', ...o })
          await t.eval(async () => {
            await (await window.__jl.mod('/src/lib/phone/phonesync.svelte.ts')).phoneSync.load()
            ;(await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('screentime', 'limits')
          })
          await t.settle(1500)
        }
        const guard = () => t.page.getByRole('switch', { name: /^Focus guard/ })
        await limits('android', ANDROID)
        await t.show({ on: 'On' })
        await t.click(guard(), { on: 'once', at: { x: 0.62, y: 0.9 }, settle: 900 })
        t.hide()
        // What it asks for, which it closes nothing without.
        await t.mark(['Usage access', 'Display over other apps', 'Notifications'].map((n) => t.page.locator('.set-row').filter({ hasText: n }).first()), { on: 'allow', for: 1.7, pad: 0 })
        // What an iPhone says there today: Screen Time is not in that app yet.
        await limits('iphone', IPHONE)
        await t.show({ on: 'iPhone' })
        await t.mark(t.page.locator('.set-row').filter({ hasText: 'Needs iOS 16' }).first(), { on: 'can’t', for: 1.5, pad: 0 })
        await t.use('app')
        await t.eval(async () => {
          ;(await window.__jl.mod('/src/lib/state.svelte.ts')).app.setSection('screentime')
        })
        await store(t, (s, day) => s.openTimeline(day, []), THURSDAY)
        await t.settle(1200)
        // No fade: the window comes up over the phone, and what it showed last
        // (the limits) is not to be seen under it.
        await t.show({ on: 'apps#3', fade: 1 })
        await cut(t, PAGE, 'apps#3')
        await t.mark(await hours(t, 9.53, 12.47), { on: 'computer', for: 1.6, pad: 4 })
      },
    },
    {
      id: 'goal',
      chapter: 'Aim for less',
      say: 'Not ready to close something? In Tasks, open All goals, pick one, and add a target: screen time on Social, at most five hours a week. It counts by itself.',
      film: async (t) => {
        await t.eval(async () => {
          // A goal's pane as wide as it is on a larger window.
          document.documentElement.style.setProperty('--detail-w', '400px')
          ;(await window.__jl.mod('/src/lib/state.svelte.ts')).app.setSection('todo')
        })
        await t.page.locator('.side-nav').first().waitFor()
        await t.settle(1200)
        await t.show({ on: 0 })
        await cut(t, null, 0)
        await t.look(shot(0, 48, 840), { on: 'In', ...CLOSE, dur: 26 })
        await t.click(nav(t, /^All goals/), { on: 'All', at: SIDE, settle: 900 })
        await t.click(t.page.getByRole('button', { name: /Get my afternoons back/ }).last(), { on: 'pick', at: { x: 0.2, y: 0.6 }, settle: 900, away: { x: 700, y: 60 } })
        t.hide()
        // The targets are the pane's last thing, and the round button lies
        // over its corner: room below brings them up to where they are read.
        await t.eval(() => {
          const room = document.createElement('div')
          room.style.cssText = 'flex:none;height:330px'
          document.querySelector('.railbody').append(room)
        })
        const add = t.page.locator('button.btn').filter({ hasText: 'Add a target' })
        await t.reveal(add, { on: 4.75, to: 'center', frames: 8 })
        const b = await add.boundingBox()
        await cut(t, shot(876, b.y - 74, 404), 4.9, { dur: 14 })
        await t.click(add, { on: 'target', at: LOW, settle: 500, away: { x: 700, y: 60 } })
        t.hide()
        await cut(t, shot(876, b.y - 50, 404), 'screen', { dur: 16 })
        await t.change(() => t.page.locator('#t-measure').selectOption({ label: 'Screen time: Social' }), { on: 'Social' })
        await t.change(() => t.page.getByLabel('Bound').selectOption('max'), { on: 'most', settle: 200 })
        await t.type('300', { target: t.page.getByLabel('Amount', { exact: true }), on: 'five', every: 1, cps: 10, settle: 100 })
        await t.eval(() => document.activeElement.blur())
        await t.settle(300)
        await t.show({ on: 9.8 })
        await ring(t, await wordsRect(t.page.getByText(/^Reads as/)), { on: 'week', for: 0.5 })
        await t.click(t.page.locator('.formfoot').getByRole('button', { name: 'Add' }), { on: 'It', at: { x: 0.8, y: 0.9 }, settle: 900, away: { x: 700, y: 60 } })
        t.hide()
        await t.show({ on: 10.9 })
        await cut(t, shot(876, b.y - 78, 404), 10.9, { dur: 14 })
        await ring(t, t.page.locator('.measure').first(), { on: 'itself', for: 1.8 })
      },
    },
    {
      id: 'ask',
      say: 'When a whole day disappears, press A, and ask what took it. Jatayu reads the totals, which go to your AI provider. Window titles never do.',
      film: async (t) => {
        await t.eval(async () => {
          ;(await window.__jl.mod('/src/lib/state.svelte.ts')).app.setSection('screentime')
          await (await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')).agent.startThread()
        })
        await store(t, (s) => s.setCategory(null))
        await nav(t, /^Summary/).click()
        await t.page.mouse.move(700, 20)
        await t.settle(1200)
        await t.show({ on: 0 })
        await cut(t, null, 0)
        const thu = await t.page.locator('.plot .slot').nth(4).boundingBox()
        await ring(t, { x: thu.x, y: thu.y, w: thu.width, h: thu.height + 18 }, { on: 'day', for: 1.2, pad: 4 })
        await t.expectTurn({ title: 'Thursday' })
        await t.press('a', { label: 'Ask Jatayu', on: 'press', settle: 1200 })
        // The page and the panel, whole. The question is typed when the key
        // that is drawn over its field has gone.
        await cut(t, shot(328, 205, 952), 2.6, { dur: 18 })
        await t.type('What took my time on Thursday?', { target: t.page.getByPlaceholder(/Ask or tell/), on: 'what', cps: 42, every: 3, settle: 100 })
        await t.page.keyboard.press('Enter')
        await t.settle(300)
        await t.show({ fade: 3 })
        await cut(t, shot(720, 48, 560), 'reads', { dur: 16 })
        await t.turn(['You were at a screen for **6 h 43 min** on Thursday.\n\n- **Canvas:** 3 h 3 min\n- **The Harbour Review:** 1 h 42 min\n- **Chirrup:** 1 h'], { on: 'totals', words: 3 })
        const list = await wordsRect(t.page.locator('.reply.md ul').last())
        await ring(t, { ...list, x: list.x - 20, w: list.w + 24 }, { on: 'go', for: 2 })
      },
    },
    {
      id: 'recap',
      say: 'Find the day you lost. Give the gray a name. And close one site while you work.',
      recap: [
        { text: 'Click the day you lost', on: 'find' },
        { text: 'Give what’s gray a category', on: 'give' },
        { text: 'Block one site, nine to five', on: 'close' },
      ],
    },
  ],
}

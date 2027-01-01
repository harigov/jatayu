// The gestures `gestures.mjs` makes, by app: open a page, put a finger on it,
// and say what is wrong, or nothing. What should have happened is read from
// the app's own store where that says it best, and from the page where the
// page is the point.

import { hand, pinch, spot, swipe, tapAt } from './touch.mjs'

const wait = (page, ms) => page.waitForTimeout(ms)
/** Long enough for a page to turn or a row to go back to its place. */
const SETTLED = 650

/** What `read` makes of a module of the running app: `use(page, 'todo/todo.svelte.ts', (m) => m.todo.view)`. */
function use(page, path, read, given) {
  return page.evaluate(
    async ([at, body, more]) => {
      const module = await import(/* @vite-ignore */ `/src/lib/${at}`)
      return (0, eval)(`(${body})`)(module, more)
    },
    [path, String(read), given],
  )
}

/** Say what is wrong when it is not so. */
const unless = (so, wrong) => (so ? undefined : wrong)
const first = (...said) => said.find(Boolean)

/** A finger across the middle of `box`, to the `left` or the `right`. */
async function across(page, locator, way, { dy = 0.5, far = 230, flick = false } = {}) {
  const at = await spot(locator, 0.5, dy)
  const from = way === 'left' ? 310 : 80
  await swipe(
    page,
    { x: from, y: at.y },
    { x: from + (way === 'left' ? -far : far), y: at.y + 4 },
    { flick },
  )
  await wait(page, SETTLED)
}

const has = async (locator) => (await locator.count()) > 0

/** The biggest box that scrolls, which is the page. */
const scrolled = (page, to) =>
  page.evaluate((top) => {
    const box = [...document.querySelectorAll('.shell-stage *')]
      .filter(
        (e) =>
          e.scrollHeight > e.clientHeight + 50 && /auto|scroll/.test(getComputedStyle(e).overflowY),
      )
      .sort((a, b) => b.clientHeight * b.clientWidth - a.clientHeight * a.clientWidth)[0]
    if (box && top !== undefined) box.scrollTop = top
    return box ? box.scrollTop : -1
  }, to)

const shell = [
  {
    name: 'drawer-opens-and-closes',
    section: 'todo',
    async go(page) {
      const open = () => page.locator('.sidebar.peeking').count()
      await swipe(page, { x: 6, y: 500 }, { x: 250, y: 505 })
      await wait(page, SETTLED)
      if (!(await open())) return 'a drag in from the edge did not open the sidebar'
      await swipe(page, { x: 300, y: 500 }, { x: 60, y: 505 })
      await wait(page, SETTLED)
      return unless(!(await open()), 'a drag to the left did not close the sidebar')
    },
  },
  {
    name: 'swipe-back',
    section: 'todo',
    async go(page) {
      await page.locator('.shell-stage .row').nth(1).tap()
      await wait(page, SETTLED)
      const open = () => use(page, 'phone/phone.svelte.ts', (m) => m.details.isOpen('todo'))
      if (!(await open())) return 'the task did not open'
      await swipe(page, { x: 6, y: 420 }, { x: 320, y: 425 })
      await wait(page, SETTLED)
      return unless(!(await open()), 'a drag in from the edge did not go back')
    },
  },
  {
    name: 'more-sheet-drags-away',
    section: 'todo',
    async go(page) {
      await page.locator('.tab.more').tap()
      await wait(page, 400)
      const at = await spot(page.locator('.moresheet'), 0.5, 0.1)
      await swipe(page, at, { x: at.x, y: at.y + 240 })
      await wait(page, SETTLED)
      return unless(!(await has(page.locator('.moresheet'))), 'the sheet stayed')
    },
  },
  {
    name: 'menu-closes-and-presses-nothing',
    section: 'todo',
    async go(page) {
      await page.locator('header.strip [data-action="more"]').tap()
      await wait(page, 300)
      if (!(await has(page.locator('[role=menu]')))) return 'the menu did not open'
      await tapAt(page, { x: 90, y: 190 })
      await wait(page, 450)
      const open = await use(page, 'phone/phone.svelte.ts', (m) => m.details.isOpen('todo'))
      return first(
        unless(!(await has(page.locator('[role=menu]'))), 'the menu stayed'),
        unless(!open, 'the press that closed the menu also opened what was under it'),
      )
    },
  },
  {
    name: 'tab-pressed-again-goes-to-the-top',
    section: 'mail',
    async go(page) {
      await scrolled(page, 300)
      await page.locator('.bottombar .tab.on').tap()
      await wait(page, 900)
      return unless((await scrolled(page)) === 0, 'the list stayed where it was')
    },
  },
  {
    name: 'picture-dragged-up-is-no-tap',
    section: 'overview',
    async go(page) {
      await use(page, 'ui/pictures.svelte.ts', (m) => {
        const canvas = Object.assign(document.createElement('canvas'), { width: 800, height: 600 })
        const src = canvas.toDataURL()
        // The first has not been fetched yet: the second is the one asked for.
        const list = [{ src: '' }, { src, alt: 'asked for' }, { src, alt: 'another' }]
        m.pictures.show(list, 1)
      })
      await wait(page, 350)
      const alt = await page.locator('.view .stage img').getAttribute('alt')
      await swipe(page, { x: 196, y: 520 }, { x: 199, y: 300 })
      await wait(page, SETTLED)
      return first(
        unless(alt === 'asked for', `it opened on “${alt}”`),
        unless(!(await has(page.locator('.view.bare'))), 'the bars went, as for a tap'),
      )
    },
  },
  {
    name: 'picture',
    section: 'overview',
    async go(page) {
      await use(page, 'ui/pictures.svelte.ts', (m) => {
        const draw = (color, width, height) => {
          const canvas = Object.assign(document.createElement('canvas'), { width, height })
          const on = canvas.getContext('2d')
          on.fillStyle = color
          on.fillRect(0, 0, width, height)
          return { src: canvas.toDataURL(), alt: color }
        }
        m.pictures.show([draw('teal', 800, 600), draw('crimson', 600, 1200)], 0)
      })
      await wait(page, 350)
      const at = { x: 196, y: 420 }
      const look = () =>
        page.evaluate(() => document.querySelector('.view img')?.style.transform ?? '')
      await pinch(page, at, 80, 200)
      await wait(page, 400)
      if (!/scale\(2/.test(await look())) return `a pinch left it at “${await look()}”`
      await tapAt(page, at, 2)
      await wait(page, 450)
      if ((await look()) !== '') return 'two taps did not put it back'
      await across(page, page.locator('.view'), 'left')
      if (!/2 of 2/.test(await page.locator('.view').innerText())) return 'no next picture'
      await swipe(page, { x: 200, y: 300 }, { x: 206, y: 620 })
      await wait(page, SETTLED)
      return unless(!(await has(page.locator('.view'))), 'a drag down did not close it')
    },
  },
]

const day = (page) =>
  use(page, 'calendar/calendar.svelte.ts', (m) => {
    m.calendar.view = 'day'
  })
const anchor = (page) => use(page, 'calendar/calendar.svelte.ts', (m) => m.calendar.anchor)

const calendar = [
  {
    name: 'day-turns',
    async go(page) {
      await day(page)
      await wait(page, 500)
      const was = await anchor(page)
      await across(page, page.locator('.body.scroll'), 'left', { dy: 0.3 })
      const next = await anchor(page)
      await across(page, page.locator('.body.scroll'), 'right', { dy: 0.3 })
      return first(
        unless(next > was, `a drag to the left went from ${was} to ${next}`),
        unless((await anchor(page)) === was, 'a drag to the right did not come back'),
      )
    },
  },
  {
    name: 'week-and-month-turn',
    async go(page) {
      const was = await anchor(page)
      await across(page, page.locator('.agenda'), 'left')
      const week = await anchor(page)
      await use(page, 'calendar/calendar.svelte.ts', (m) => {
        m.calendar.view = 'month'
      })
      await wait(page, 500)
      await across(page, page.locator('.weeks'), 'left')
      const month = await anchor(page)
      return first(
        unless(week > was, `the week stayed at ${was}`),
        unless(month > week, `the month stayed at ${week}`),
      )
    },
  },
  {
    name: 'block-held-and-moved',
    async go(page) {
      await day(page)
      await wait(page, 500)
      const slot = page.locator('.slot.movable.block').first()
      await slot.scrollIntoViewIfNeeded()
      await wait(page, 200)
      const key = await slot.getAttribute('data-slot')
      const at = await spot(slot, 0.5, 0.3)
      const top = (await slot.boundingBox()).y
      await swipe(page, at, { x: at.x, y: at.y - 120 }, { hold: 480, ms: 400 })
      await wait(page, SETTLED)
      const now = await page.locator(`[data-slot="${key}"]`).first().boundingBox()
      return unless(now && Math.abs(now.y - top + 120) < 32, `it went from ${top} to ${now?.y}`)
    },
  },
  {
    name: 'block-held-is-its-menu',
    async go(page) {
      await day(page)
      await wait(page, 500)
      const slot = page.locator('.slot.movable').first()
      await slot.scrollIntoViewIfNeeded()
      await wait(page, 200)
      const h = await hand(page)
      await h.down(await spot(slot, 0.5, 0.3))
      await h.wait(560)
      await h.up()
      await wait(page, 400)
      return unless(await has(page.locator('[role=menu]')), 'holding it and letting go had no menu')
    },
  },
  {
    name: 'empty-time-held-and-drawn',
    async go(page) {
      await day(page)
      await wait(page, 500)
      await scrolled(page, 0)
      await wait(page, 150)
      await swipe(page, { x: 220, y: 300 }, { x: 222, y: 380 }, { hold: 480 })
      await wait(page, SETTLED)
      return unless(await has(page.getByPlaceholder('Untitled')), 'no new event')
    },
  },
  {
    name: 'a-scroll-moves-nothing',
    async go(page) {
      await day(page)
      await wait(page, 500)
      const slot = page.locator('.slot.movable.block').first()
      await slot.scrollIntoViewIfNeeded()
      await wait(page, 200)
      const was = await scrolled(page)
      const starts = () =>
        use(page, 'calendar/calendar.svelte.ts', (m) =>
          m.calendar.blocks.map((b) => `${b.id}${b.start}`).join(),
        )
      const before = await starts()
      const at = await spot(slot)
      await swipe(page, at, { x: at.x, y: at.y - 150 })
      await wait(page, 400)
      return first(
        unless((await scrolled(page)) > was + 60, 'the day did not scroll'),
        unless((await starts()) === before, 'a scroll moved a block'),
      )
    },
  },
  {
    name: 'hours-pinched',
    async go(page) {
      await day(page)
      await wait(page, 500)
      const tall = () =>
        page.evaluate(() => document.querySelector('.grid')?.style.getPropertyValue('--hour'))
      await pinch(page, { x: 210, y: 430 }, 100, 170)
      await wait(page, 300)
      return unless(parseInt(await tall()) > 90, `an hour is ${await tall()} tall`)
    },
  },
]

const todo = [
  {
    name: 'row-held-and-moved',
    async go(page) {
      const rows = page.locator('.shell-stage .row[data-row]')
      const from = await spot(rows.nth(1))
      const to = await spot(rows.nth(3), 0.5, 0.85)
      const order = () => rows.evaluateAll((all) => all.map((r) => r.dataset.row).join())
      const before = await order()
      const h = await hand(page)
      await h.down(from)
      await h.wait(480)
      await h.to([to], 400)
      const marked = await has(page.locator('.drop-before, .drop-after, .drop-into'))
      await h.wait(150)
      await h.up()
      await wait(page, SETTLED)
      return first(
        unless(marked, 'nothing said where it would land'),
        unless((await order()) !== before, 'the order is as it was'),
      )
    },
  },
  {
    name: 'board-card-to-the-next-column',
    from: 'todo/board',
    async go(page) {
      const card = page.locator('[data-card]:visible').first()
      const id = await card.getAttribute('data-card')
      const status = () =>
        use(
          page,
          'todo/todo.svelte.ts',
          (m, want) => m.todo.tasks.find((t) => t.id === want)?.status,
          id,
        )
      const was = await status()
      const at = await spot(card)
      const h = await hand(page)
      await h.down(at)
      await h.wait(480)
      await h.to([{ x: 388, y: at.y + 30 }], 300)
      await h.wait(900)
      await h.to([{ x: 200, y: at.y + 40 }], 200)
      await h.wait(500)
      await h.up()
      await wait(page, SETTLED)
      return first(
        unless((await status()) !== was, `it is still ${was}`),
        unless(!(await has(page.locator('.card.carried'))), 'the copy under the finger stayed'),
      )
    },
  },
]

const journal = [
  {
    name: 'row-starred',
    async go(page) {
      const row = page.locator('.row[data-row]').nth(1)
      const id = await row.getAttribute('data-row')
      const starred = () =>
        use(
          page,
          'state.svelte.ts',
          (m, want) => m.app.entries.find((e) => e.id === want)?.starred,
          id,
        )
      const was = await starred()
      await across(page, row, 'right', { far: 200 })
      return unless((await starred()) !== was, 'its star is as it was')
    },
  },
  {
    name: 'entry-turns',
    async go(page) {
      await page.locator('.row[data-row]').nth(1).tap()
      await wait(page, 700)
      const entry = () => use(page, 'state.svelte.ts', (m) => m.app.selectedEntry)
      const was = await entry()
      await across(page, page.locator('.canvas'), 'right', { dy: 0.4 })
      const older = await entry()
      await across(page, page.locator('.canvas'), 'left', { dy: 0.4 })
      return first(
        unless(older !== was, 'a drag to the right stayed on the entry'),
        unless((await entry()) === was, 'a drag to the left did not come back'),
      )
    },
  },
]

const mail = [
  {
    name: 'conversation-turns',
    from: 'mail/thread',
    async go(page) {
      const thread = () => use(page, 'mail/mail.svelte.ts', (m) => m.mail.selectedThread)
      const was = await thread()
      await across(page, page.locator('.subject-block'), 'left')
      return unless((await thread()) !== was, 'a drag across the subject stayed on it')
    },
  },
]

mail.push(
  {
    name: 'wide-message-fits',
    // The mock's shop writes at 600px, as shops do.
    from: 'mail/filter-tab',
    async go(page) {
      await page.getByText('Northwind Outfitters').first().tap()
      await wait(page, 1200)
      const frame = page.locator('iframe').last()
      const across = async () => (await frame.boundingBox()).width
      const fitted = await across()
      const button = page.getByRole('button', { name: 'Show at full size' })
      if (fitted > 393) return `it is ${fitted} wide on a screen of 393`
      if (!(await button.isVisible())) return 'nothing shows it at full size'
      const scaled = () => frame.evaluate((e) => e.style.transform)
      if (!/scale\(0/.test(await scaled())) return `it was not scaled: “${await scaled()}”`
      await button.tap()
      await wait(page, 300)
      return unless((await scaled()) === '', 'it is still scaled at full size')
    },
  },
  {
    name: 'attachment-pinched-and-closed',
    from: 'mail/viewer-image',
    async go(page) {
      const picture = page.locator('.look img')
      const wide = async () => (await picture.boundingBox()).width
      const was = await wide()
      await pinch(page, { x: 196, y: 420 }, 80, 190)
      await wait(page, 450)
      if ((await wide()) < was * 1.6) return `a pinch took it from ${was} to ${await wide()}`
      await tapAt(page, { x: 196, y: 420 }, 2)
      await wait(page, 450)
      await swipe(page, { x: 200, y: 300 }, { x: 204, y: 640 })
      await wait(page, SETTLED)
      return unless(!(await has(picture)), 'a drag down did not close it')
    },
  },
)

const notes = [
  {
    name: 'row-pinned-and-deleted',
    async go(page) {
      const row = page.locator('.shell-stage .swipe', { hasText: 'Design sync' })
      const pinned = () =>
        use(
          page,
          'notes/notes.svelte.ts',
          (m) => m.notes.list.find((n) => n.title === 'Design sync')?.pinned,
        )
      const was = await pinned()
      await across(page, row, 'right', { far: 200 })
      if ((await pinned()) === was) return 'its pin is as it was'
      await across(page, row, 'left', { far: 200 })
      return unless(
        await has(page.getByRole('alertdialog').or(page.getByRole('dialog'))),
        'nothing asked about deleting it',
      )
    },
  },
]

const files = [
  {
    name: 'folders-are-left-one-by-one',
    from: 'files/folder-pictures',
    async go(page) {
      const dir = () => use(page, 'files/files.svelte.ts', (m) => m.files.dir)
      const deep = (await dir()).split('/').filter(Boolean).length
      if (deep < 2) return `it began at ${await dir()}`
      await page.evaluate(() => history.back())
      await wait(page, 500)
      const up = (await dir()).split('/').filter(Boolean).length
      if (up !== deep - 1) return `back went from ${deep} deep to ${up}`
      // All the rest at once, and then back is the next layer's.
      await use(page, 'files/files.svelte.ts', (m) => m.files.openFolder(''))
      await wait(page, 700)
      const left = await use(page, 'phone/phone.svelte.ts', (m) => m.back.depth)
      await page.locator('header.strip .fold').tap()
      await wait(page, 500)
      await page.evaluate(() => history.back())
      await wait(page, 500)
      return first(
        unless(left === 0, `${left} layers were left at the top`),
        unless(!(await has(page.locator('.sidebar.peeking'))), 'the next back closed nothing'),
      )
    },
  },
  {
    name: 'viewer-turns-and-closes',
    from: 'files/viewer',
    async go(page) {
      const viewer = page.locator('.viewer')
      const name = () => viewer.getAttribute('aria-label')
      const was = await name()
      // It is the last of its folder.
      await across(page, viewer, 'right')
      const next = await name()
      await swipe(page, { x: 200, y: 300 }, { x: 206, y: 640 })
      await wait(page, SETTLED)
      return first(
        unless(next !== was, `a drag to the right stayed on ${was}`),
        unless(!(await has(viewer)), 'a drag down did not close it'),
      )
    },
  },
  {
    name: 'photos-pinched',
    from: 'files/photos',
    async go(page) {
      const wide = () =>
        page
          .locator('[data-tile]')
          .first()
          .evaluate((e) => e.offsetWidth)
      const was = await wide()
      await pinch(page, { x: 200, y: 400 }, 90, 230)
      await wait(page, 500)
      return unless((await wide()) > was * 1.15, `a tile went from ${was} to ${await wide()}`)
    },
  },
  {
    name: 'list-row-favorited',
    from: 'files/list-files',
    async go(page) {
      const row = page.locator('.shell-stage .swipe').first()
      const stars = () =>
        use(
          page,
          'files/files.svelte.ts',
          (m) => (m.files.page ?? m.files.listing).files.filter((f) => f.favourite).length,
        )
      const was = await stars()
      await across(page, row, 'right', { far: 210 })
      return unless((await stars()) !== was, 'its favorite is as it was')
    },
  },
]

const library = [
  {
    name: 'row-swiped',
    from: 'library/list',
    async go(page) {
      const row = page.locator('.shell-stage .swipe').nth(1)
      const sum = () =>
        use(page, 'library/library.svelte.ts', (m) =>
          m.library.items.map((i) => `${i.status}${i.favourite}`).join(),
        )
      const was = await sum()
      await across(page, row, 'right', { far: 130 })
      return unless((await sum()) !== was, 'nothing changed')
    },
  },
]

const feed = [
  {
    name: 'story-turns',
    from: 'feed/story',
    async go(page) {
      const story = () => use(page, 'feed/feed.svelte.ts', (m) => m.feed.selected)
      const was = await story()
      await across(page, page.locator('.subject-block'), 'left')
      return unless((await story()) !== was, 'a drag across the heading stayed on it')
    },
  },
  {
    name: 'up-next-put-in-order',
    from: 'feed/upnext',
    async go(page) {
      const order = () =>
        use(page, 'feed/upnext.svelte.ts', (m) => m.upnext.items.map((i) => i.entry.id).join())
      const was = await order()
      const grips = page.locator('.queue [data-grip]')
      const to = await spot(grips.nth(2))
      await swipe(page, await spot(grips.first()), { x: to.x, y: to.y + 12 }, { ms: 400 })
      await wait(page, 900)
      const now = await order()
      if (now === was) return 'the order is as it was'
      await across(page, page.locator('.queue .swipe').first(), 'left', { far: 210 })
      await wait(page, 600)
      return unless((await order()).length < now.length, 'a swipe did not take it out')
    },
  },
  {
    name: 'player-dragged-up-and-down',
    from: 'feed/list-playing',
    async go(page) {
      const open = () => use(page, 'player/player.svelte.ts', (m) => m.player.expanded)
      const strip = await spot(page.locator('.player'), 0.4, 0.5)
      await swipe(page, strip, { x: strip.x, y: strip.y - 160 })
      await wait(page, SETTLED)
      if (!(await open())) return 'a drag up did not open it'
      await swipe(page, { x: 200, y: 110 }, { x: 204, y: 520 })
      await wait(page, SETTLED)
      return unless(!(await open()), 'a drag down did not close it')
    },
  },
]

feed.push({
  name: 'one-column-read-after-another',
  from: 'feed/cards',
  async go(page) {
    const slots = page.locator('.plot.scrubs .slot')
    await slots.first().scrollIntoViewIfNeeded()
    await wait(page, 300)
    for (const at of [9, 11]) {
      await tapAt(page, await spot(slots.nth(at)))
      await wait(page, 350)
    }
    const read = await slots.evaluateAll((all) => all.findIndex((e) => e.matches('.on')))
    return unless(read === 11, `it reads column ${read}, not 11`)
  },
})

const reader = [
  {
    name: 'pdf-pinched',
    from: 'library/reader-pdf',
    async go(page) {
      const sheet = page.locator('.pages canvas').first()
      await sheet.waitFor()
      const wide = async () => (await sheet.boundingBox()).width
      const was = await wide()
      await pinch(page, { x: 196, y: 420 }, 90, 170)
      await wait(page, 900)
      const closer = await wide()
      await tapAt(page, { x: 196, y: 420 }, 2)
      await wait(page, 900)
      return first(
        unless(closer > was * 1.5, `a pinch took a page from ${was} to ${closer}`),
        unless(Math.abs((await wide()) - was) < 4, 'two taps did not fit it again'),
      )
    },
  },
]

const health = [
  {
    name: 'day-turns',
    async go(page) {
      const date = () => use(page, 'health/health.svelte.ts', (m) => m.health.date)
      const was = await date()
      await swipe(page, { x: 90, y: 300 }, { x: 330, y: 305 })
      await wait(page, SETTLED)
      const before = await date()
      await swipe(page, { x: 310, y: 300 }, { x: 70, y: 305 })
      await wait(page, SETTLED)
      return first(
        unless(before < was, `it stayed on ${was}`),
        unless((await date()) === was, 'it did not come back'),
      )
    },
  },
  {
    name: 'chart-read-and-page-stays',
    async go(page) {
      await use(page, 'health/health.svelte.ts', (m) => void m.health.setView('activity'))
      await wait(page, 900)
      const chart = page.locator('.stage.scrubs, .scrubs').first()
      await chart.scrollIntoViewIfNeeded()
      await wait(page, 200)
      const anchored = () => use(page, 'health/health.svelte.ts', (m) => m.health.anchor)
      const was = await anchored()
      const at = await spot(chart, 0.3)
      await swipe(page, at, { x: at.x + 120, y: at.y + 4 })
      await wait(page, 400)
      return first(
        unless(await has(page.locator('.tip')), 'dragging along it read nothing'),
        unless((await anchored()) === was, 'the page turned too'),
      )
    },
  },
  {
    name: 'bar-read-then-opened',
    async go(page) {
      await use(page, 'health/health.svelte.ts', (m) => void m.health.setView('activity'))
      await wait(page, 900)
      const chart = page.locator('.stage.scrubs.pick').first()
      await chart.scrollIntoViewIfNeeded()
      await wait(page, 200)
      await tapAt(page, await spot(chart, 0.6))
      await wait(page, 350)
      const tip = page.locator('.tip.go')
      if (!(await has(tip))) return 'a tap on a bar read nothing'
      await tip.tap()
      await wait(page, 600)
      const view = await use(page, 'health/health.svelte.ts', (m) => m.health.view)
      return unless(view === 'today', `the tip did not open its day: still on ${view}`)
    },
  },
  {
    name: 'figure-turns-and-the-page-scrolls',
    async go(page) {
      const body = page.locator('.body-canvas')
      await body.waitFor()
      await body.scrollIntoViewIfNeeded()
      await wait(page, 900)
      const date = () => use(page, 'health/health.svelte.ts', (m) => m.health.date)
      const was = await date()
      const at = await spot(body, 0.5, 0.4)
      await swipe(page, at, { x: at.x + 130, y: at.y + 5 })
      await wait(page, 400)
      const top = await scrolled(page)
      await swipe(page, at, { x: at.x + 4, y: at.y - 170 })
      await wait(page, 400)
      return first(
        unless((await date()) === was, 'turning it turned the day'),
        unless((await scrolled(page)) > top + 60, 'a drag up on it did not scroll the page'),
      )
    },
  },
  {
    name: 'dose-taken',
    from: 'health/medications',
    async go(page) {
      const waiting = page.locator('.due', { has: page.getByRole('button', { name: /Take/ }) })
      const was = await waiting.count()
      if (was === 0) return 'no dose is waiting'
      await across(page, waiting, 'right', { far: 200, dy: 0.25 })
      return unless((await waiting.count()) < was, 'it is not marked taken')
    },
  },
]

const money = [
  {
    name: 'month-turns',
    from: 'money/budget',
    async go(page) {
      const month = () => use(page, 'money/money.svelte.ts', (m) => m.money.month)
      const was = await month()
      await swipe(page, { x: 90, y: 300 }, { x: 330, y: 305 })
      await wait(page, SETTLED)
      return unless((await month()) !== was, `it stayed on ${was}`)
    },
  },
  {
    name: 'transaction-left-out',
    from: 'money/transactions',
    async go(page) {
      const out = () =>
        use(
          page,
          'money/money.svelte.ts',
          (m) => m.money.page.txns.filter((t) => t.excluded).length,
        )
      const was = await out()
      await across(page, page.locator('.shell-stage .swipe').nth(1), 'left', { far: 200 })
      return unless((await out()) !== was, 'nothing changed')
    },
  },
]

const screentime = [
  {
    name: 'day-turns',
    async go(page) {
      const day = () => use(page, 'screentime/screentime.svelte.ts', (m) => m.screentime.anchor)
      const was = await day()
      await swipe(page, { x: 90, y: 120 }, { x: 330, y: 125 })
      await wait(page, SETTLED)
      return unless((await day()) < was, `it stayed on ${was}`)
    },
  },
]

const practice = [
  {
    name: 'card-turned-and-graded',
    from: 'practice/session-turn',
    async go(page) {
      const said = () => page.locator('.question').innerText()
      const was = await said()
      const card = page.locator('.face')
      await tapAt(page, await spot(card, 0.5, 0.3))
      await wait(page, 600)
      const turned = await said()
      if (turned === was) return 'a tap did not turn it'
      await across(page, card, 'right', { far: 220, dy: 0.3 })
      await wait(page, 500)
      return unless((await said()) !== turned, 'a swipe did not grade it')
    },
  },
]

const assistant = [
  {
    name: 'button-to-the-latest',
    from: 'assistant/conversation',
    async go(page) {
      // Short enough a screen for a short chat to be longer than it.
      await page.setViewportSize({ width: 393, height: 460 })
      await wait(page, 500)
      const log = page.locator('.log.scroll')
      const left = () => log.evaluate((e) => e.scrollHeight - e.scrollTop - e.clientHeight)
      if ((await log.evaluate((e) => e.scrollHeight - e.clientHeight)) < 200)
        return 'too short a chat to try'
      await swipe(page, { x: 200, y: 90 }, { x: 204, y: 290 })
      await wait(page, 500)
      const button = page.getByRole('button', { name: 'Scroll to the latest' })
      if (!(await has(button))) return `no button ${await left()} from the end`
      await button.tap()
      await wait(page, 500)
      return unless((await left()) < 8, `it stopped ${await left()} from the end`)
    },
  },
]

const overview = [
  {
    name: 'task-ticked',
    async go(page) {
      const row = page.locator('.task-row').first()
      await row.scrollIntoViewIfNeeded()
      await wait(page, 300)
      const name = await row.innerText()
      await across(page, row, 'right', { far: 200 })
      await wait(page, 500)
      const now = page.locator('.task-row', { hasText: name.split('\n')[0] })
      const done = !(await has(now)) || /\bdone\b/.test(await now.first().getAttribute('class'))
      return unless(done, 'it is not ticked')
    },
  },
  {
    name: 'interview-goes-back-by-question',
    async go(page) {
      await use(page, 'ui/panels.svelte.ts', (m) => m.panels.openSettings('assistant'))
      await wait(page, 900)
      await page.getByRole('button', { name: 'Help me write this' }).first().tap()
      await wait(page, 700)
      const sheet = page.getByRole('dialog').last()
      const said = () =>
        sheet
          .locator('h2, h3, legend, label')
          .allInnerTexts()
          .then((all) => all.join())
      const seen = [await said()]
      for (let i = 0; i < 2; i++) {
        await sheet
          .getByRole('button', { name: /^(Next|Skip)/ })
          .first()
          .tap()
        await wait(page, 350)
        seen.push(await said())
      }
      for (const want of [1, 0]) {
        await page.evaluate(() => history.back())
        await wait(page, 500)
        if ((await said()) !== seen[want]) return `back did not show question ${want + 1}`
      }
      await page.evaluate(() => history.back())
      await wait(page, 600)
      return unless(
        !(await has(sheet.getByRole('button', { name: /^Next/ }))),
        'back did not close it',
      )
    },
  },
  {
    name: 'card-put-in-order',
    from: 'overview/arrange',
    async go(page) {
      const order = () =>
        page
          .locator('[data-board] [data-order]')
          .evaluateAll((all) => all.map((e) => e.dataset.order).join())
      const was = await order()
      const grip = page.locator('[data-board] [data-grip]').nth(1)
      await grip.scrollIntoViewIfNeeded()
      await wait(page, 200)
      const at = await spot(grip)
      await swipe(page, at, { x: at.x, y: Math.max(120, at.y - 320) }, { ms: 500 })
      await wait(page, 900)
      return unless((await order()) !== was, 'the order is as it was')
    },
  },
]

const sessions = [
  {
    name: 'steps-put-in-order-and-removed',
    from: 'todo/session-saved',
    async go(page) {
      const steps = () => page.locator('li[data-order] .what').allInnerTexts()
      const was = await steps()
      if (was.length < 2) return `only ${was.length} steps`
      const grips = page.locator('li[data-order] [data-grip]')
      const to = await spot(grips.nth(1))
      await swipe(page, await spot(grips.first()), { x: to.x, y: to.y + 14 }, { ms: 400 })
      await wait(page, 800)
      const now = await steps()
      if (now.join() === was.join()) return 'the order is as it was'
      await across(page, page.locator('li[data-order] .swipe').first(), 'left', { far: 210 })
      await wait(page, 500)
      return unless((await steps()).length === was.length - 1, 'a swipe did not take it out')
    },
  },
  {
    name: 'panel-dragged-down',
    from: 'todo/session-now',
    async go(page) {
      const open = () => use(page, 'sessions/sessions.svelte.ts', (m) => m.sessions.expanded)
      if (!(await open())) return 'the session is not open'
      await swipe(page, { x: 200, y: 60 }, { x: 204, y: 520 })
      await wait(page, SETTLED)
      return unless(!(await open()), 'a drag down left it open')
    },
  },
]

const goals = [
  {
    name: 'tab-turns',
    from: 'todo/goals-goal',
    async go(page) {
      const tab = () => page.locator('[role=tab][aria-selected=true]').first().innerText()
      const was = await tab()
      const { y } = await spot(page.getByText('Why it matters'))
      await swipe(page, { x: 310, y }, { x: 70, y: y + 4 })
      await wait(page, SETTLED)
      return unless((await tab()) !== was, `it stayed on ${was}`)
    },
  },
]

export const GESTURES = {
  shell,
  calendar,
  todo,
  sessions,
  goals,
  journal,
  mail,
  notes,
  files,
  library,
  feed,
  reader,
  health,
  money,
  screentime,
  practice,
  assistant,
  overview,
}

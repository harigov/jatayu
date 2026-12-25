// Notes and Library: put it down once on Monday, find it again on Thursday.

import { chatWidth, dropPicture, go, goTo, LINE, newChat, NOTE, PICTURE, ready, ring, scrollTo, shutChat, suggestions, world } from '../capture/scenes/lesson-notes-library.mjs'

const by = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o }).first()
const AWAY = { x: 640, y: 36 }
// Where the camera rests: 16 by 10, and never through the middle of a book or
// a column. Near, so both windows are filmed closer than most (`DPR`).
const DPR = 2.75
const box = (x, y, w) => ({ x, y, w, h: w / 1.6 })
const near = { pad: 1, max: 3 }
/** The top of the open note. */
const PAGE = box(374, 104, 840)
/** The new chat at the right, drawn this wide, from its top. */
const CHAT = 500
/** The chat as wide as it comes, and the last book of the top row beside it. */
const BESIDE = box(727, 106, 553)
/** What is open at the right in Library, and the column of books beside it:
 *  only for a book that stands in that column itself. */
const card = (y) => box(747, y, 533)
/** The same, nearer: a person's card, with less beside it. */
const person = (y) => box(830, y, 450)
/** What is open at the right, by itself, as close as the camera goes. */
const panel = (y) => box(947, y, 333)
const close = { pad: 1, max: 4 }

/** The camera is there at once, for a screen that is new all over. */
const fresh = async (t, target, o = {}) => {
  await t.show({ on: 0 })
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, ...near, on: 0, dur: 2, ...o })
}
/** Something the library store does by itself. */
const lib = (t, f) => t.eval(async (f) => (0, eval)('(' + f + ')')((await window.__jl.mod('/src/lib/library/library.svelte.ts')).library), String(f))
const cover = (t, name) => t.page.locator(`[data-row="${name}"]`).first()

const settings = async (t) => {
  await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('keepintouch'))
  await t.page.getByRole('heading', { name: 'Keeping in touch', exact: true }).first().waitFor({ timeout: 20000 })
  // Its place in the list at the left, in sight.
  await t.page.locator('.side-row[aria-current="page"]').evaluate((el) => el.scrollIntoView({ block: 'center' }))
}

export default {
  id: 'notes-library',
  title: 'Notes and Library',
  promise: 'Put it down once. Find it again.',
  about: 'Catch what you hear in a note, keep what you read on a shelf, and get both back when they matter.',
  app: 'notes',
  symbol: 'note',
  help: ['notes', 'library'],
  // A joiner nobody sees marks the word that is said another way.
  read: { '/': 'slash', 'read\u2060': 'red' },
  open: { section: 'notes', dpr: DPR, ...world() },

  stage: async (t) => {
    await ready(t)
    // Library comes back to the shelf it was left on.
    await goTo(t, 'library', 'k-book')
    await t.wait(600)
    await goTo(t, 'notes')
    await t.eval(async () => (await window.__jl.mod('/src/lib/notes/notes.svelte.ts')).notes.openNote('note-cover'))
    await t.page.mouse.move(AWAY.x, AWAY.y)
    await t.wait(900)
  },

  beats: [
    {
      id: 'write',
      chapter: 'Write it down once',
      say: 'What you don’t write down is gone by lunch. In Notes, press C, then Enter, and type. One coffee: two errands and a book.',
      film: async (t) => {
        await t.show()
        await t.press('c', { label: 'New note', on: 'C', settle: 700 })
        await t.press('Enter', { label: 'Start writing', on: 'Enter', settle: 300 })
        await t.look(PAGE, { on: 'type', ...near, dur: 22 })
        await t.type(NOTE.loose, { on: 'type>', cps: 34, every: 3 })
      },
    },
    {
      id: 'shape',
      say: 'A number sign starts a heading. Square brackets start a checklist. Drop a picture on the note, and it goes in where you were typing.',
      film: async (t) => {
        await t.page.keyboard.press('Enter')
        t.words('#  and a space', { on: 'number', for: 2 })
        await t.type('# ' + NOTE.heading, { on: 'number', cps: 18, every: 1 })
        await t.page.keyboard.press('Enter')
        t.words('[ ]  and a space', { on: 'Square', for: 2 })
        await t.type('[] ' + NOTE.changes[0], { on: 'Square', cps: 60, every: 4 })
        await t.page.keyboard.press('Enter')
        await t.type(NOTE.changes[1], { cps: 60, every: 4 })
        await t.page.keyboard.press('Enter')
        await t.page.keyboard.press('Enter')
        await t.look(null, { on: 'Drop', dur: 16 })
        await dropPicture(t, 'picture', PICTURE)
        t.hide()
        await t.reveal(t.page.locator('.ed-content img').last(), { frames: 20 })
      },
    },
    {
      id: 'suggest',
      say: 'For the errands, press Suggest tasks and tags. Jatayu sends the note to your AI provider, and offers a title and tasks. Only what you click is added.',
      film: async (t) => {
        await go(t, PAGE, { on: 0 })
        await t.reveal(t.page.getByPlaceholder('Title').first(), { to: 'start', on: 0, frames: 18 })
        const have = await suggestions(t)
        await t.click(by(t, 'Suggest tasks and tags'), { on: 'Suggest', settle: 700, away: AWAY })
        t.hide()
        const first = await t.page.locator('.ed-content p', { hasText: 'Rita could print' }).first().boundingBox()
        const last = await t.page.locator('.ed-content li', { hasText: NOTE.changes[1] }).first().boundingBox()
        await t.mark({ x: first.x - 6, y: first.y - 2, w: first.width - 8, h: last.y + last.height - first.y + 4 }, { on: 'sends', for: 1.6 })
        await t.change(have, { on: 'and#2', settle: 900 })
        await t.click(by(t, NOTE.title), { on: 'title' })
        await t.click(by(t, 'Ask Rita for two test prints'), { on: 'Only' })
        await t.click(by(t, 'Pay Ana back for the coffee'), { on: 'click', away: AWAY })
        t.hide()
      },
    },
    {
      id: 'shelf',
      chapter: 'Give the book a shelf',
      say: 'Press G, then L, for Library: a shelf for anything. Type the title, and press Enter. Cover, author and pages come from a public catalog. It gets only the title.',
      film: async (t) => {
        await t.later(12)
        await t.look(null, { on: 0, dur: 14 })
        // Two presses are one shortcut, and a picture between them is too slow for it.
        await t.press('g', { on: 'G', do: async () => {} })
        await t.press('l', { label: 'Go to Library', on: 'L', settle: 1200, do: async () => {
          await t.page.keyboard.press('g')
          await t.page.keyboard.press('l')
        } })
        await t.look(box(80, 48, 818), { on: 'Library>', ...near, dur: 20 })
        await t.mark({ x: 94, y: 170, w: 219, h: 284 }, { on: 'shelf', for: 1 })
        await t.look(box(336, 48, 749), { on: 'Type', ...near })
        await t.type('Treasure Island', { target: t.page.getByPlaceholder('Add a book…'), on: 'title', cps: 17, every: 1 })
        await t.press('Enter', { label: 'Add', on: 'Enter', settle: 1200 })
        await t.click(cover(t, 'i-treasure'), { on: 'cover', settle: 900, away: AWAY })
        t.hide()
        await go(t, panel(151), { on: 'Cover>', dur: 18, ...close })
        await ring(t, t.page.locator('[aria-label="Creator"]').first(), { on: 'author', for: 0.5 })
        const pages = t.page.locator('dl.facts dt', { hasText: 'Pages' }).first()
        // As far up as it goes, and the camera down the rest of the way.
        await go(t, panel(272), { on: 'pages', dur: 18, ...close })
        await scrollTo(t, pages, 334, { on: 'pages', frames: 18 })
        const row = await pages.boundingBox()
        await ring(t, { x: row.x - 6, y: row.y - 3, w: 206, h: row.height + 6 }, { for: 1.2 })
        const title = t.page.getByPlaceholder('Title', { exact: true }).last()
        await go(t, panel(151), { on: 'It', dur: 16, ...close })
        await scrollTo(t, title, 176, { on: 'It', frames: 16 })
        await ring(t, title, { on: 'title#2', for: 1, pad: 2 })
      },
    },
    {
      id: 'rate',
      say: 'On a book you’re reading, E marks it read\u2060. Then give it stars, and one honest line.',
      film: async (t) => {
        await lib(t, (l) => l.open('i-kidnapped'))
        await t.eval(() => document.activeElement?.blur())
        await t.wait(900)
        // The stars, and To read, Reading and Read under them, clear of a key
        // cap. The name is on the cover beside them, through the whole beat.
        await scrollTo(t, t.page.locator('[aria-label="Creator"]').first(), 160, { now: true })
        await t.wait(300)
        await fresh(t, card(157))
        await t.press('e', { label: 'Mark it read', on: 'marks', settle: 600 })
        await t.click(t.page.locator('[aria-label="Your rating"]'), { at: { x: 0.85, y: 0.5 }, on: 'stars', settle: 500, away: AWAY })
        t.hide()
        const notes = t.page.getByPlaceholder('What you thought…')
        await scrollTo(t, notes, 290, { on: 'and', frames: 16 })
        await t.type(LINE, { target: notes, on: 'one', cps: 48, every: 2 })
      },
    },
    {
      id: 'find',
      chapter: 'Find it again',
      say: 'Thursday. The cover’s due, and Ana wanted something changed. Press /, and type a word you remember. Or open the filter: your own notes, meetings, or pages from the web.',
      film: async (t) => {
        await t.use('thursday', { section: 'notes', dpr: DPR, ...world({ thursday: true }) })
        await t.wait(1500)
        await ready(t)
        await t.eval(async () => (await window.__jl.mod('/src/lib/notes/notes.svelte.ts')).notes.openNote('note-cover'))
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.wait(900)
        await t.show({ on: 0 })
        t.words('Thursday, five past nine', { on: 0, for: 2.4 })
        await t.look(box(374, 150, 840), { on: 'The', ...near, dur: 24 })
        await t.mark(t.page.locator('.ed-content p', { hasText: 'Sales picked B' }).first(), { on: 'due', for: 1.6 })
        await t.look(box(73, 0, 853), { on: 'changed>', ...near, dur: 24 })
        await t.press('/', { label: 'Search notes', on: '/', settle: 300 })
        await t.type('waves', { on: 'type', cps: 16, every: 1, settle: 1200 })
        await ring(t, t.page.locator('button', { hasText: 'Coffee with Ana' }).first(), { on: 'you', for: 0.7 })
        await t.page.keyboard.press('Escape')
        await t.page.keyboard.press('Escape')
        await t.page.keyboard.press('Escape')
        await t.settle(500)
        await t.show({ on: 'Or' })
        await t.look(box(73, 48, 520), { on: 'Or', ...near, dur: 20 })
        await t.click(by(t, /filter/i, { exact: false }), { on: 'filter', settle: 400 })
        const row = (n) => t.page.getByRole('menuitem', { name: n }).or(t.page.getByRole('menuitemradio', { name: n })).or(t.page.getByRole('menuitemcheckbox', { name: n })).first()
        await t.mark(row(/^Written by me/), { on: 'own', for: 0.9 })
        await t.mark(row(/^Meetings/), { on: 'meetings', for: 0.8 })
        await t.mark(row(/^From the web/), { on: 'pages', for: 1.2 })
      },
    },
    {
      id: 'ask',
      pause: 1.8,
      say: 'No word comes to mind? Ask the same box: what did Ana want changed? Pick Ask Jatayu, and it answers from your notes.',
      film: async (t) => {
        await chatWidth(t, CHAT)
        await t.page.keyboard.press('Escape')
        await t.page.keyboard.press('/')
        await t.settle(300)
        await t.show({ on: 0 })
        t.hide()
        await t.look(box(330, 0, 640), { on: 0.1, ...near })
        await t.mark({ x: 462, y: 9, w: 436, h: 30 }, { on: 'same', for: 0.9 })
        await t.expectTurn({ title: 'What Ana wants changed' })
        await t.type('What did Ana want changed on the cover?', { on: 'what', cps: 26, every: 1 })
        await t.click(t.page.getByRole('option', { name: /^Ask Jatayu/ }), { on: 'Ask#2', settle: 1200, away: AWAY })
        t.hide()
        await go(t, box(1280 - CHAT, 48, CHAT))
        // A note that is read is not named on its line: `summarise` in
        // jatayu-service has nothing to say for it.
        await t.turn([{ tool: 'search', args: { query: 'Ana cover' }, summary: '3 results', took: 0.4 }], { end: false })
        await t.turn([{ tool: 'get_note', took: 0.2 }], { on: 'it', end: false })
        await t.turn(['Two things:\n\n- **Make the title cream**, so only the lantern is yellow\n- **Clear the waves** behind your name\n\nThat’s in **Coffee with Ana**, your note from Monday.'], { words: 3, fps: 16 })
      },
    },
    {
      id: 'next',
      chapter: 'Pick your next book',
      pause: 1,
      say: 'Press A, and ask what to read next. Jatayu looks at your shelf, your stars, and what you wrote: more boats.',
      film: async (t) => {
        await newChat(t)
        // Narrow enough that a whole book stands beside it.
        await chatWidth(t, 350)
        await goTo(t, 'library', 'k-book')
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.wait(1200)
        await fresh(t)
        await t.press('a', { label: 'Ask Jatayu', on: 'A', settle: 900 })
        await t.look(BESIDE, { on: 'and', ...near, dur: 22 })
        await t.expectTurn({ title: 'What to read next' })
        await t.click(by(t, 'What should I read next?'), { on: 'read', settle: 700, away: AWAY })
        t.hide()
        await t.turn([{ tool: 'list_items', summary: '6 results', took: 0.2 }], { on: 'shelf', end: false })
        await t.turn([{ tool: 'get_item', took: 0.2 }], { on: 'stars', end: false })
        await t.turn(['**Treasure Island.** You gave *Kidnapped* four and a half stars, and wrote, “Next time, more boats.” Same author, more boats. It’s been on your shelf since Monday.'], { on: 'and#2', words: 3, fps: 16 })
        // The cover: the lines under it are below the edge.
        const book = await cover(t, 'i-treasure').boundingBox()
        await t.mark({ x: book.x, y: book.y, w: book.width, h: Math.min(book.height, 268) }, { on: 'more', for: 2 })
      },
    },
    {
      id: 'read',
      say: 'Got the book as a file? Put it in Files first. Then press Attach a file, pick it, and press Attach. Read opens it, and keeps your place.',
      film: async (t) => {
        await shutChat(t)
        await goTo(t, 'library', 'k-book', 'i-treasure')
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.wait(900)
        // Attach and Read in one picture, with nothing half filled in over them.
        const attach = () => scrollTo(t, by(t, 'Attach a file…'), 176, { now: true })
        await attach()
        await t.wait(300)
        await fresh(t)
        await t.mark(by(t, 'Files'), { on: 'Files', for: 1.3, pad: 2 })
        await t.look(panel(48), { on: 'Then', ...close, dur: 16 })
        await t.click(by(t, 'Attach a file…'), { on: 'Attach', settle: 700 })
        // From the field you can type a name in to the button that attaches.
        await go(t, box(240, 198, 800), { dur: 14 })
        await t.click(t.page.getByRole('option', { name: /Treasure Island/ }).first(), { on: 'pick', settle: 400 })
        await t.click(by(t, 'Attach'), {
          on: 'press#2',
          settle: 900,
          then: async () => {
            await t.wait(700)
            await attach()
          },
        })
        await go(t, panel(48), { dur: 14, ...close })
        // Only an icon: its name shows when the pointer rests on it.
        await t.point(by(t, 'Read'), { on: 'Read', settle: 900 })
        await t.click(by(t, 'Read'), { on: 'it#3', settle: 2200, away: AWAY })
        t.hide()
        await go(t, box(618, 104, 662), { dur: 16 })
        await t.reveal(t.page.getByText('Fifteen men').first(), { on: 'keeps', to: 'center', frames: 32 })
      },
    },
    {
      id: 'people',
      chapter: 'Keep up with people',
      say: 'Friends get a shelf, too: Contacts. Give each a circle, for how often you’d like to talk. After a call, press Caught up.',
      film: async (t) => {
        await t.page.keyboard.press('Escape')
        await t.wait(500)
        await goTo(t, 'library', 'k-contact', 'i-bea')
        await lib(t, (l) => { l.setView('list'); l.setSort('titleAsc') })
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.wait(1200)
        const circle = t.page.locator('dl.facts dt', { hasText: 'Circle' }).locator('xpath=following-sibling::dd[1]//input')
        const caught = t.page.locator('.log-actions').getByRole('button', { name: 'Caught up' })
        await circle.evaluate((el) => el.scrollIntoView({ block: 'start' }))
        await t.wait(400)
        await fresh(t, box(80, 81, 608))
        await t.mark({ x: 92, y: 424, w: 223, h: 32 }, { on: 'Contacts', for: 1.1, pad: 2 })
        const at = async (l) => { const b = await l.boundingBox(); return b.y + b.height / 2 }
        await t.look(person(Math.round(await at(circle)) - 110), { on: 'Give', ...near })
        await t.type('Close', { target: circle, on: 'circle', cps: 10, every: 1 })
        // What a new vault has (KeepInTouchSettings in keepintouch.rs).
        t.words('Inner circle: 14 days. Close: 30. Occasional: 90.', { on: 'how', for: 2.5 })
        await t.change(async () => {
          await t.page.keyboard.press('Tab')
          await t.eval(() => document.activeElement?.blur())
        }, { on: 'often', settle: 900 })
        await t.look(person(Math.round(await at(caught)) - 212), { on: 'After', ...near, dur: 22 })
        await t.mark(caught, { on: 'press', for: 1.3 })
      },
    },
    {
      id: 'nudge',
      say: 'Then turn on Keep in touch in Settings. Once a night, if you’ve opened a journal to Jatayu, its new entries go to your AI provider. When it’s been too long, Jatayu suggests a task.',
      film: async (t) => {
        await lib(t, (l) => l.flush())
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await settings(t)
        await t.wait(900)
        await fresh(t)
        await t.look(box(330, 48, 950), { on: 'on', ...near, dur: 18 })
        await t.click(t.page.getByRole('switch', { name: 'Keep in touch' }), { on: 'Keep', settle: 700, away: { x: 900, y: 36 } })
        t.hide()
        const reads = t.page.getByRole('switch', { name: /^Read the journal/ })
        await t.look(box(346, 206, 914), { on: 'Once', ...near, dur: 20 })
        await t.reveal(reads, { on: 'Once', to: 'center', frames: 20 })
        await t.mark([t.page.getByText('Read the journal for who you talked to'), t.page.getByText('New entries are sent to your AI provider'), reads], { on: 'journal', for: 3.9, pad: 12 })
        t.words('Rather not? Turn this off', { on: 'Jatayu', for: 3.4 })
        await t.eval(async () => {
          window.__nlTouch()
          ;(await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings()
        })
        await goTo(t, 'overview')
        await t.wait(4500)
        await t.show({ on: 'when' })
        t.push({ kind: 'cam', rect: null, pad: 1, max: 1, on: 'when', dur: 2 })
        await t.look(box(80, 0, 605), { on: 'been', ...near, dur: 22 })
        const due = await t.page.getByText('Get in touch with Bea Calder').first().locator('xpath=ancestor::*[.//button][1]').boundingBox()
        await ring(t, { x: due.x - 2, y: due.y - 2, w: due.width + 4, h: due.height + 4 }, { on: 'too', for: 1 })
        await t.click(t.page.getByRole('button', { name: 'Accept suggestion' }).first(), {
          on: 'task',
          settle: 1100,
          // Away before the wait: the next row comes up under the pointer.
          then: () => t.page.mouse.move(900, 36),
        })
        t.hide()
      },
    },
    {
      id: 'recap',
      say: 'Write down the next thing you hear. Rate the last book you loved. Give one friend a circle.',
      recap: [
        { text: 'Press C, then Enter, and write one thing down', on: 'write' },
        { text: 'Rate the last book you loved', on: 'Rate' },
        { text: 'Give one friend a circle in Contacts', on: 'give' },
      ],
    },
  ],
}

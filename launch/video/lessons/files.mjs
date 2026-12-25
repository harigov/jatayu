// Files: a folder that is searched by what is in it, answers with the page,
// and has a book in it that can be asked about while it is read or heard.

import { openDesk } from '../capture/desk.mjs'
import { ASH, ASKED_AT, AUDIO, BOOK, CONTRACT, OPEN, TYPED_AT, WALK, WATERLOO, attachPlayer, bookBlock, folder, heardBlock } from '../capture/scenes/lesson-files.mjs'

/** A chat as wide as it comes, and all that is beside it: a folder or a page. */
const CHAT = 380
const PAGE = { x: 322, y: 42, w: 578, h: 361 }
/** A page and its chat together: down to where a question is written. */
const BOTH = { x: 326, y: 206, w: 950, h: 594 }
/** A chat to its own edges, where it begins, and the page a chat that wide
 *  leaves room for once the sidebar is away. */
const WIDE = 560
const TOP = { x: 725, y: 40, w: 555, h: 347 }
const NARROW = { x: 80, y: 42, w: 640, h: 400 }
/** The player and the chat under it, as wide as each other. */
const TALK = 700
const PLAYER = { x: 580, y: 0, w: 700, h: 437 }
/** Files beside its sidebar. */
const FILES = { x: 320, y: 0, w: 960, h: 600 }
const AWAY = { x: 560, y: 24 }

const main = (t) => t.page.locator('main')
const button = (t, name) => t.page.getByRole('button', { name, exact: true })
const box = (t) => t.page.getByPlaceholder(/Ask or tell/)

/** A new picture, seen from where it is wanted from its first frame. */
const cut = async (t, target, { on = 0, pad = 1, max = 2, fade } = {}) => {
  await t.show({ on, fade })
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad, max, on, dur: 1 })
}
const inFiles = (t, fn, arg) => t.eval(fn, arg)
/** Files as it is with nothing open in it. */
const clear = (t) => inFiles(t, async () => {
  const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts')
  const { reader } = await window.__jl.mod('/src/lib/reader/reader.svelte.ts')
  files.closeViewer()
  if (reader.open) reader.close()
  files.clearSelection()
})
const read = async (t, id, place) => {
  await inFiles(t, async ([id, place]) => {
    const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts')
    const { reader } = await window.__jl.mod('/src/lib/reader/reader.svelte.ts')
    await files.read(id, place)
    reader.panel = null
  }, [id, place])
  await t.settle(1200)
}
/** Open the chat so many pixels wide, or put it away. It reads its width as
 *  it opens. */
const chat = async (t, px) => {
  await inFiles(t, async (px) => {
    const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
    if (agent.open) await agent.toggle()
    if (!px) return
    localStorage.setItem('jatayu:assistant-width', String(px))
    await new Promise((r) => setTimeout(r, 400))
    await agent.toggle()
  }, px)
  await t.settle(700)
}
/** Drag the edge of an open chat until it is so wide, a question in it or not. */
const widen = async (t, px) => {
  const edge = t.page.getByLabel('Width of the Assistant panel')
  await edge.focus()
  for (let n = 0; n < 40; n++) {
    const width = 1280 - (await edge.boundingBox()).x
    if (Math.abs(width - px) < 9) break
    await t.page.keyboard.press(width < px ? 'ArrowLeft' : 'ArrowRight')
    await t.wait(30)
  }
  await edge.evaluate((el) => el.blur())
  await t.settle(300)
}
/** Scroll whatever holds a thing until its top is so far down the window. */
const lift = (target, y) => target.first().evaluate((el, y) => {
  let box = el.parentElement
  while (!(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
  box.scrollTop += el.getBoundingClientRect().top - y
}, y)
/** The last so many columns of the tiles in sight, and the chat beside them,
 *  as near as they go; its top edge is ours. */
const columns = async (t, n, { y, by = 2 } = {}) => {
  const at = await main(t).locator('.tile').evaluateAll((all) => [...new Set(all.map((el) => Math.round(el.getBoundingClientRect().x)))].sort((a, b) => a - b))
  const x = at.at(-n) - by
  const h = (1280 - x) * 0.625
  return { x, y: y ?? 800 - h, w: 1280 - x, h }
}
const newChat = async (t, px) => {
  await inFiles(t, async () => (await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')).agent.startThread())
  await chat(t, px)
}
/** Show a folder; without a name, the whole of it. */
const go = async (t, dir = '') => {
  await inFiles(t, async (dir) => (await window.__jl.mod('/src/lib/files/files.svelte.ts')).files.openFolder(dir), dir)
  await t.page.mouse.move(AWAY.x, AWAY.y)
  await t.settle(800)
}
/** Everything there is, the newest first. */
const recent = async (t) => {
  await inFiles(t, async () => (await window.__jl.mod('/src/lib/files/files.svelte.ts')).files.setView('recent'))
  await t.page.mouse.move(AWAY.x, AWAY.y)
  // Its tiles come after its name, and their pictures after them.
  await main(t).locator('.tile').first().waitFor()
  await t.settle(1500)
  await t.page.waitForFunction(() => [...document.querySelectorAll('main .tile img')].every((el) => el.complete && el.naturalWidth))
  await t.settle(900)
}
const sidebar = (t, on) => inFiles(t, async (on) => {
  const { sidebar } = await window.__jl.mod('/src/lib/shell/sidebar.svelte.ts')
  if (sidebar.folded('files') === on) sidebar.toggle('files')
}, on)
/** Have the player at a place in a file. */
const playAt = (t, id, ms, play = true) => inFiles(t, async ([id, ms, play]) => {
  const { player } = await window.__jl.mod('/src/lib/player/player.svelte.ts')
  const { file } = await (await window.__jl.mod('/src/lib/mock/mock-files.ts')).mockFilesInvoke('get_file', { id })
  await player.playFileAt(file, ms)
  if (!play) player.pause()
}, [id, ms, play])
const heard = (t, share) => inFiles(t, async ([id, share]) => {
  window.__fl.heard = share
  const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts')
  await files.loadContents(id)
}, [WALK, share])
/** Type a question in the chat and send it, and go to where it is answered. */
const ask = async (t, text, o = {}) => {
  await t.expectTurn({ title: o.title })
  await t.type(text, { target: box(t), on: o.on, cps: o.cps ?? 26 })
  await t.page.keyboard.press('Enter')
  await t.settle(300)
  if (o.look) t.push({ kind: 'cam', rect: await t.rect(o.look), pad: 1, max: 2, on: o.sent, dur: 14 })
  await t.show({ fade: 3, on: o.sent })
}
/** The words of a line and no more: a paragraph is as wide as its page. */
const words = (t, target) => target.first().evaluate((el) => {
  const range = document.createRange()
  range.selectNodeContents(el)
  const r = range.getBoundingClientRect()
  return { x: r.x, y: r.y, w: r.width, h: r.height }
})
/** Some of the words of a line. */
const part = (t, target, what) => target.first().evaluate((el, what) => {
  const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const at = n.data.indexOf(what)
    if (at < 0) continue
    const range = document.createRange()
    range.setStart(n, at)
    range.setEnd(n, at + what.length)
    const r = range.getBoundingClientRect()
    return { x: r.x, y: r.y, w: r.width, h: r.height }
  }
  throw new Error(`"${what}" is not on that line`)
}, what)
const talk = (t, e) => t.eval((e) => window.__fl.voice(e), e)
/** Something asked out loud, and then its answer, arriving. */
const heardAs = async (t, text, o) => t.change(async () => {
  await talk(t, { type: 'heard', text })
  await talk(t, { type: 'state', state: 'thinking' })
  await talk(t, { type: 'agent', event: { type: 'started', messageId: o.id } })
}, { on: o.on })
const speak = async (t, text, o) => {
  await talk(t, { type: 'state', state: 'speaking' })
  let gone = 0
  await t.stream(text, async (s) => { await talk(t, { type: 'agent', event: { type: 'delta', text: s.slice(gone) } }); gone = s.length }, { on: o.on, fps: o.fps ?? 7, words: 2 })
  await talk(t, { type: 'agent', event: { type: 'finished', messageId: o.id } })
  await talk(t, { type: 'state', state: 'listening' })
  await t.settle(300)
  await t.show({ fade: 3 })
}
const hangUp = (t) => t.eval(async () => {
  if (window.__fl.voice) window.__fl.voice({ type: 'ended', error: null })
})
const place = (id, at) => `files:${id}#${at}`

export default {
  id: 'files',
  title: 'Files',
  promise: 'Ask your files, your books, your recordings.',
  about: 'Search inside documents, photos and recordings, and ask about a book while you read or listen to it.',
  app: 'files',
  symbol: 'folder',
  help: ['files'],
  open: OPEN,

  stage: async (t) => {
    t.desk = await openDesk()
    await t.desk.win('folder', { title: 'Jatayu', x: 330, y: 130, w: 620, h: 430, kind: '', html: folder(['Books', 'Home', 'Photos', 'Receipts', 'Recordings', 'Studio']) })
    for (const p of [t.page, t.desk.page]) p.setDefaultTimeout(60000)
    // The bird is drawn in three dimensions by the processor alone here, ten
    // seconds a picture; standing still it costs nothing.
    await t.page.emulateMedia({ reducedMotion: 'reduce' })
    await t.eval(attachPlayer)
    await t.eval(async () => {
      const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
      app.status = { ...app.status, autoLockSeconds: 0 }
      window.__fl.tidy()
      const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts')
      await files.reload()
    })
    await newChat(t, 0)
    await t.settle(600)
  },

  beats: [
    {
      id: 'folder',
      chapter: 'Find it by what’s inside',
      say: 'You remember what a file said, but not its name. That’s enough. Files is an ordinary folder on your computer.',
      film: async (t) => {
        await t.use('desk', t.desk.surface)
        await cut(t, null)
        await t.look('#folder', { on: 'Files', pad: 1.15, max: 1.6 })
        await t.use('app')
        await cut(t, FILES, { on: 'computer' })
      },
    },
    {
      id: 'read',
      say: 'Jatayu reads the documents in it, writes down the recordings and describes the pictures, once each. Click a file, and look under Contents to see what it found.',
      film: async (t) => {
        await button(t, 'Recent').first().click()
        await t.settle(700)
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.eval(() => { window.__fl.heard = 0.55 })
        const tile = (name) => main(t).locator('.tile').filter({ hasText: name }).first()
        await cut(t, { x: 522, y: 326, w: 758, h: 474 }, { on: 'reads' })
        await t.mark(tile('frames-for-the-stall'), { on: 'documents', for: 1.3 })
        await t.mark(tile('Walk on the pier'), { on: 'recordings', for: 1.3 })
        await t.mark(tile('pier-end-lamp'), { on: 'pictures', for: 1.3 })
        // Long enough for where it is used, over its contents, to have come.
        await t.click(tile('Walk on the pier'), { on: 'Click', settle: 2500, away: AWAY })
        const contents = t.page.getByRole('region', { name: 'Contents' })
        t.hide({ on: 'look' })
        // One column of pictures, and what is known of the file.
        await t.look({ x: 740, y: 181, w: 540, h: 337 }, { on: 'file', pad: 1, max: 2.4, dur: 20 })
        await t.reveal(contents, { to: 'start', on: 'look', frames: 20 })
        await t.frames(14, (i) => heard(t, i === 13 ? 1 : 0.55 + (0.44 * i) / 13), { on: 'Contents', fps: 16 })
        await t.mark(contents.locator('.excerpt'), { on: 'what', for: 2 })
        t.hold(0.6)
      },
    },
    {
      id: 'search',
      say: 'Say you remember a crate. Press slash, type it, and press Enter. It’s in a recording, your manuscript and a photo. Open the recording, click the time, and hear yourself say it.',
      film: async (t) => {
        await clear(t)
        await go(t)
        await cut(t, FILES)
        await t.press('/', { label: 'Search', on: 'slash' })
        // A letter at a time, each photographed once its search has come
        // back: between the two the page says that no file is called that.
        await t.frames(5, async (i) => { await t.page.keyboard.type('crate'[i]); await t.wait(1100) }, { on: 'type', fps: 12, sound: 'type' })
        await t.show({ fade: 3 })
        await t.press('Enter', { label: 'Search Files', on: 'Enter', settle: 900 })
        await t.eval(() => document.activeElement?.blur?.())
        const hit = (name) => main(t).getByRole('button').filter({ hasText: name }).first()
        await t.look({ x: 320, y: 85, w: 720, h: 450 }, { on: 'Enter>', pad: 1, max: 2, dur: 20 })
        const found = async (name) => { const b = await hit(name).boundingBox(); return { x: b.x, y: b.y, w: 692, h: b.height } }
        await t.mark(await found('Walk on the pier'), { on: 'recording', for: 0.9, pad: 0 })
        await t.mark(await found('manuscript'), { on: 'manuscript', for: 0.9, pad: 0 })
        await t.mark(await found('pier-end-lamp'), { on: 'photo', for: 0.7, pad: 0 })
        await t.click(hit('Walk on the pier'), { on: 'Open', settle: 900, at: { x: 0.45, y: 0.3 }, then: async () => {
          await t.settle(500)
          await t.eval(async () => { (await window.__jl.mod('/src/lib/reader/reader.svelte.ts')).reader.panel = null })
        } })
        const time = t.page.getByRole('button', { name: /1:41/ }).first()
        const said = t.page.getByText('There’s a crate here').first()
        const at = await said.boundingBox()
        await t.look({ x: at.x - 60, y: at.y - 230, w: 720, h: 450 }, { on: 'recording#2', pad: 1, max: 1.8 })
        await t.click(time, { on: 'click', settle: 500 })
        t.hide({ on: 'time>' })
        await t.look(FILES, { on: 'time>', pad: 1, max: 1.5, dur: 22 })
        await t.mark(t.page.locator('.player').first(), { on: 'hear', for: 1.1, pad: 2 })
        await t.frames(10, () => t.eval(() => window.__fl.play(0.14)), { on: 'hear', fps: 8 })
      },
    },
    {
      id: 'ask',
      chapter: 'Get the answer and the page',
      say: 'Or press A and ask: how many cover changes does your contract allow? Two rounds. Click the page, and read the line yourself.',
      film: async (t) => {
        await t.eval(async () => (await window.__jl.mod('/src/lib/player/player.svelte.ts')).player.stop())
        await clear(t)
        await inFiles(t, async () => { const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts'); files.setSearch?.('') })
        await inFiles(t, () => localStorage.setItem('jatayu:assistant-width', '380'))
        await recent(t)
        await cut(t, FILES)
        await t.press('a', { label: 'Ask Jatayu', on: 'A', settle: 900 })
        await t.look(await columns(t, 1), { on: 'ask', pad: 1, max: 2.4, dur: 16 })
        await ask(t, 'How many cover changes does my contract allow?', { on: 'how', cps: 36, title: 'Changes to the cover' })
        await t.look(await columns(t, 1, { y: 40 }), { pad: 1, max: 2.4, dur: 16 })
        await t.turn([
          { tool: 'search_documents', args: { query: 'contract cover changes' }, summary: '3 places for "contract cover changes"', took: 0.3 },
        ], { end: false })
        await t.turn([
          `Your contract allows **two rounds** for the cover, and two for each spread. They’re included in the fee. [p. 2](${place(CONTRACT, 'p=2')})`,
        ], { words: 5, on: 'Two' })
        await t.click(t.page.getByText('p. 2').last(), { on: 'Click', settle: 1800, away: AWAY, then: async () => {
          await t.settle(1500)
          await t.eval(async () => { (await window.__jl.mod('/src/lib/reader/reader.svelte.ts')).reader.panel = null })
        } })
        const line = t.page.locator('.textLayer span').filter({ hasText: 'Two rounds of changes' }).first()
        t.hide({ on: 'page' })
        const at = await line.boundingBox()
        await t.look({ ...PAGE, y: at.y - 200 }, { on: 'page', pad: 1, max: 2.4, dur: 24 })
        await t.mark(line, { on: 'line', for: 1.1 })
        t.hold(1.3)
      },
    },
    {
      id: 'book',
      chapter: 'Read with Jatayu',
      say: 'Books work the same way. Double-click one, and ask while you read. Who’s Mortimer again? Add “no spoilers,” because Jatayu can see the whole book.',
      film: async (t) => {
        await clear(t)
        await newChat(t, CHAT)
        await go(t, 'Books')
        await t.eval(async ([id, page, block]) => (await window.__jl.mod('/src/lib/mock/mock-documents.ts')).mockDocumentsInvoke('save_reader_position', { id, page, block }), [BOOK, 26, bookBlock('this is important')])
        await cut(t, PAGE, { max: 2.4 })
        await t.click(main(t).getByText('The Hound of the Baskervilles.epub').first(), { on: 'Double-click', double: true, settle: 1200, away: AWAY, at: { x: 0.3, y: -2 }, then: async () => {
          await t.settle(900)
          await t.eval(async () => { (await window.__jl.mod('/src/lib/reader/reader.svelte.ts')).reader.panel = null })
          // Whole at the top of the page and its chat, too.
          await lift(t.page.getByText('Now, tell me, Dr. Mortimer'), 222)
        } })
        t.hide()
        await t.mark(await part(t, t.page.getByText('Now, tell me, Dr. Mortimer'), 'Dr. Mortimer'), { on: 'read', for: 1.3, pad: 4 })
        await t.look(BOTH, { on: 'Who’s', pad: 1, dur: 20 })
        await t.expectTurn({ title: 'Mortimer' })
        await t.type('Who’s Mortimer again?', { target: box(t), on: 'Who’s', cps: 18 })
        await t.type(' No spoilers.', { on: 'no', cps: 18 })
        await t.page.keyboard.press('Enter')
        await t.settle(300)
        await widen(t, WIDE)
        await cut(t, TOP, { on: 'because', max: 2.4, fade: 1 })
        await t.turn([
          { tool: 'search_document', args: { query: 'Mortimer' }, summary: '10 places in The Hound of the Baskervilles.epub for "Mortimer"', took: 0.2 },
          `The country doctor who left his stick at Holmes’s rooms in [chapter 1](${place(BOOK, 'p=2')}). He was Sir Charles Baskerville’s doctor and friend.`,
        ], { words: 4 })
        t.hold(1)
      },
    },
    {
      id: 'select',
      // Out loud, with the chat open: the caret in the question box puts the
      // selection away, and Jatayu is then told the page and not the line
      // (ui/src/components/reader/ReaderFlow.svelte, `selectionChanged`).
      say: 'With the chat still open, select a line, press the microphone and ask out loud. Jatayu knows which one you mean.',
      film: async (t) => {
        await chat(t, CHAT)
        const line = t.page.getByText(ASH).first()
        // Whole lines under the title, and at the foot of the picture.
        await lift(line, 331)
        await t.settle(500)
        await cut(t, { x: 325, y: 42, w: 573, h: 358 }, { max: 2.4 })
        const at = await words(t, line)
        await t.drag(at, at, { on: 'select', fromAt: { x: 0.004, y: 0.5 }, toAt: { x: 0.998, y: 0.5 }, frames: 14 })
        await t.click(t.page.getByRole('button', { name: 'Ask about this by voice' }).first(), { on: 'microphone', settle: 700, away: AWAY })
        t.hide()
        await t.look(BOTH, { on: 'ask', pad: 1, dur: 20 })
        await t.change(async () => { await talk(t, { type: 'state', state: 'hearing' }) }, { on: 'out' })
        await heardAs(t, 'What’s clever about this?', { on: 'loud>', id: 'said-0' })
        await speak(t, 'A cigar drops its ash every few minutes. Twice means Sir Charles stood waiting there for five or ten.', { on: 'Jatayu', id: 'said-0', fps: 9 })
        t.hold(0.4)
      },
    },
    {
      id: 'listen',
      chapter: 'Listen with Jatayu',
      say: 'To listen while you do something else, select the audiobook and press P. Jatayu writes that down, too, but a long book takes a while.',
      film: async (t) => {
        await hangUp(t)
        await clear(t)
        await newChat(t, 0)
        await go(t, 'Books')
        await cut(t, FILES)
        await t.click(main(t).getByText('The Hound of the Baskervilles.m4b').first(), { on: 'audiobook', at: { x: 0.4, y: -2 }, away: { x: 700, y: 620 }, then: async () => {
          await t.settle(900)
          await lift(t.page.getByText('Rating', { exact: true }), 240)
        } })
        t.hide()
        // The key plays it; where in the six hours it goes on from is ours.
        await t.press('p', { label: 'Play', on: 'P', do: async () => {
          await t.page.keyboard.press('p')
          await t.settle(400)
          await playAt(t, AUDIO, ASKED_AT - 45000)
        } })
        await t.mark(t.page.locator('.player').first(), { on: 'P>', for: 0.9, pad: 2 })
        await clear(t)
        // A page as narrow as a chat beside it makes it, which is out of sight.
        await sidebar(t, false)
        await chat(t, WIDE)
        await read(t, AUDIO, { block: heardBlock((52 * 60 + 19) * 1000) })
        const told = t.page.getByText('I find that before the terrible event').first()
        await lift(told, (await told.boundingBox()).y + 8)
        await t.settle(300)
        await cut(t, NARROW, { on: 'writes' })
        await t.mark(await words(t, told), { on: 'down', for: 1.2 })
        await t.mark(await words(t, t.page.locator('.reader .pane-sub')), { on: 'long', for: 1.5, pad: 4 })
        t.hold(0.4)
      },
    },
    {
      id: 'voice',
      say: 'Missed something? Press the microphone in the player, and the story waits. “What did Mortimer say about the hound?”',
      film: async (t) => {
        await clear(t)
        await newChat(t, TALK)
        await chat(t, 0)
        // The something else: a drawing made while the book is read out.
        await inFiles(t, async () => { window.__fl.draw(); await (await window.__jl.mod('/src/lib/files/files.svelte.ts')).files.reload() })
        await go(t, 'Studio/Lantern Keeper')
        await main(t).getByText('spread-2-crate').first().click()
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await playAt(t, AUDIO, ASKED_AT)
        await t.settle(500)
        const bar = t.page.locator('.player').first()
        await cut(t, null)
        await t.look(PLAYER, { on: 'Press', pad: 1, dur: 20 })
        await t.click(bar.getByRole('button', { name: 'Ask about this' }), { on: 'microphone', settle: 900, away: AWAY })
        await t.mark(bar.getByRole('button', { name: 'Play', exact: true }), { on: 'waits', for: 0.9, pad: 4 })
        t.hide()
        await t.change(async () => { await talk(t, { type: 'state', state: 'hearing' }) }, { on: 'What' })
        await heardAs(t, 'What did Mortimer say about the hound?', { on: 'hound', id: 'said-1' })
        await speak(t, 'That three men saw it on the moor, and all three describe the same huge, glowing creature.', { id: 'said-1', fps: 11 })
        t.hold(0.1)
      },
    },
    {
      id: 'time',
      say: 'Say “that’s all,” and the story goes on. Or type your question, and the answer has the time. Click it to listen again.',
      film: async (t) => {
        const bar = t.page.locator('.player').first()
        await t.change(async () => { await talk(t, { type: 'state', state: 'hearing' }) }, { on: 0 })
        await t.change(async () => { await talk(t, { type: 'ended', error: null }) }, { on: 'all>', settle: 900 })
        await t.mark(bar.getByRole('button', { name: 'Pause', exact: true }), { on: 'story', for: 1, pad: 4 })
        await playAt(t, AUDIO, TYPED_AT)
        await clear(t)
        await sidebar(t, true)
        // So wide that the last column begins where the search box ends.
        await chat(t, 475)
        await recent(t)
        await cut(t, await columns(t, 1, { by: 0 }), { on: 'Or' })
        await ask(t, 'Who’s arriving at Waterloo?', { on: 'type', cps: 34, sent: 'and#2', look: await columns(t, 1, { y: 0, by: 0 }) })
        await t.turn([
          `Sir Henry Baskerville, the heir, in an hour and a quarter. [54:07](${place(AUDIO, `t=${WATERLOO}`)})`,
        ], { words: 4, on: 'answer' })
        await t.click(t.page.getByText('54:07').last(), { on: 'Click', settle: 500, away: AWAY })
        t.hide()
        await t.mark(bar, { on: 'listen', for: 1.2, pad: 2 })
        t.hold(0.3)
      },
    },
    {
      id: 'control',
      chapter: 'Choose what it reads',
      say: 'In Settings, under Files, open Reading to leave out folders, recordings or pictures. Models on your computer keep it all there. A provider gets your recordings, a small copy of each picture and the pages you ask about.',
      film: async (t) => {
        await t.eval(async () => {
          const { player } = await window.__jl.mod('/src/lib/player/player.svelte.ts')
          player.expanded = false
          player.stop()
          const { files } = await window.__jl.mod('/src/lib/files/files.svelte.ts')
          await files.saveSettings({ ...files.settings, skipFolders: ['Receipts'] })
        })
        await newChat(t, 0)
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('files'))
        await t.settle(1500)
        const row = (name) => words(t, t.page.getByText(name, { exact: true }))
        const nav = t.page.locator('.side-row.tab').filter({ hasText: /^\s*Files\s*$/ }).first()
        await nav.evaluate((el) => el.scrollIntoView({ block: 'center' }))
        await cut(t, { x: 80, y: 40, w: 800, h: 500 }, { max: 1.6 })
        await t.mark(nav, { on: 'Files', for: 0.9, pad: 0 })
        await t.click(t.page.getByRole('tab', { name: 'Reading' }), { on: 'Reading', settle: 700, away: AWAY })
        t.hide()
        await t.look({ x: 350, y: 240, w: 900, h: 540 }, { on: 'leave', pad: 1, max: 1.5, dur: 18 })
        await t.reveal(t.page.getByText('Search index').first(), { on: 'leave', frames: 14 })
        await t.mark(await row('Folders to leave out'), { on: 'folders', for: 0.7 })
        await t.mark(await row('Transcribe recordings and videos'), { on: 'recordings', for: 0.7 })
        await t.mark(await row('Describe pictures'), { on: 'pictures', for: 1 })
        const hints = await words(t, t.page.getByText('the sound is sent there'))
        await t.look({ x: hints.x - 40, y: hints.y - 150, w: 660, h: 412 }, { on: 'provider', pad: 1, max: 2 })
        await t.mark(hints, { on: 'recordings#2', for: 1.2 })
        await t.mark(await words(t, t.page.getByText('Sends a small copy of each picture')), { on: 'small', for: 1.8 })
        t.hold(0.6)
      },
    },
    {
      id: 'encrypt',
      say: 'For a private file, right-click and choose Encrypt. It moves into your vault, and Jatayu reads it only when you ask.',
      film: async (t) => {
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings?.())
        await clear(t)
        await sidebar(t, true)
        await go(t, 'Home')
        await cut(t, { x: 80, y: 40, w: 880, h: 550 }, { max: 1.5 })
        await t.click(main(t).getByText('bank-statement').first(), { on: 'right-click', button: 'right', at: { x: 0.4, y: -2 } })
        const item = t.page.getByRole('menuitem', { name: 'Encrypt' }).first()
        await t.look({ x: 80, y: 250, w: 880, h: 550 }, { on: 'right-click>', pad: 1, max: 1.6, dur: 18 })
        await t.click(item, { on: 'Encrypt', settle: 900, at: { x: 0.75, y: 0.5 } })
        await t.look({ x: 80, y: 40, w: 880, h: 550 }, { on: 'moves', pad: 1, max: 1.5, dur: 22 })
        await t.click(t.page.locator('nav, aside').getByText('Encrypted', { exact: true }).first(), { on: 'vault', settle: 900, away: { x: 700, y: 620 } })
        t.hide({ on: 'vault>' })
        await t.look({ x: 80, y: 40, w: 760, h: 475 }, { on: 'reads', pad: 1, max: 1.7, dur: 18 })
        await t.mark(main(t).locator('.tile').filter({ hasText: 'bank-statement' }).first(), { on: 'only', for: 1.3 })
        t.hold(1.2)
      },
    },
    {
      id: 'recap',
      say: 'So search for a word you remember. Ask, then click the page. And put a book in the folder tonight.',
      recap: [
        { text: 'Search for a word you remember', on: 'search' },
        { text: 'Ask, then click the page', on: 'Ask' },
        { text: 'Put a book in the folder', on: 'put' },
      ],
    },
  ],
}

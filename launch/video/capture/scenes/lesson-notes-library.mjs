// What lessons/notes-library.mjs stages of its own, on top of Sam's week.
//
// One coffee with Ana on Monday leaves two changes to the cover, an errand
// and a book. The first half of the lesson puts them down, on Monday. The
// second half finds them again on Thursday morning, three hours before the
// cover is due: `world({ thursday: true })` is that second window, with
// everything the first half did already in it.

const svg = (body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 900" width="600" height="900">${body}</svg>`
const words = (t, y, size, fill, extra = '') => `<text x="300" y="${y}" text-anchor="middle" font-family="Georgia,serif" font-size="${size}" fill="${fill}" ${extra}>${t}</text>`
const wave = (y, stroke, w = 7) => `<path d="M-20 ${y}${Array.from({ length: 9 }, () => 'q40 -26 80 0').join('')}" fill="none" stroke="${stroke}" stroke-width="${w}"/>`

/** Jackets for the books on Sam's shelf, drawn here. All out of copyright. */
const JACKETS = {
  'i-treasure': svg('<rect width="600" height="900" fill="#e9d3a1"/><path d="M0 0H600V900H0Z" fill="none" stroke="#b98a4a" stroke-width="28"/><path d="M96 520C130 420 250 380 330 420S500 470 486 580 360 720 250 700 70 620 96 520Z" fill="#5f8f86"/><path d="M130 530C160 450 260 420 330 450S456 500 444 574 340 680 250 664 112 600 130 530Z" fill="#f4e6c2"/><path d="M180 610C230 560 250 640 310 590S380 540 398 520" fill="none" stroke="#7a4b2a" stroke-width="7" stroke-dasharray="16 14"/><path d="M382 492l40 44m0-44l-40 44" stroke="#b23a2a" stroke-width="13" stroke-linecap="round"/><path d="M206 560V486M206 490q-34 -20 -52 6M206 490q-10 -36 -42 -30M206 490q34 -20 52 6M206 490q10 -36 42 -30" fill="none" stroke="#3f5a3a" stroke-width="9" stroke-linecap="round"/>' + words('Treasure', 210, 92, '#5b3216') + words('Island', 306, 92, '#5b3216') + words('Robert Louis Stevenson', 812, 34, '#5b3216')),
  'i-kidnapped': svg('<rect width="600" height="900" fill="#27424f"/><rect y="560" width="600" height="340" fill="#1b303b"/>' + [610, 660, 712, 766].map((y) => wave(y, '#3f6675')).join('') + '<path d="M150 560H450L410 628H190Z" fill="#c9764a"/><path d="M300 548V250" stroke="#ead9b8" stroke-width="11"/><path d="M314 268C420 330 424 460 316 516ZM286 300C196 350 192 450 284 500Z" fill="#ead9b8"/><circle cx="476" cy="330" r="34" fill="#f0c36a"/>' + words('Kidnapped', 176, 94, '#f3e7cd') + words('Robert Louis Stevenson', 846, 34, '#f3e7cd')),
  'i-middlemarch': svg('<rect width="600" height="900" fill="#dfe6c8"/><path d="M0 540Q160 450 330 520T600 480V900H0Z" fill="#8fae6d"/><path d="M0 660Q220 560 600 650V900H0Z" fill="#6c9156"/><path d="M250 900C270 780 380 740 330 640S310 560 356 520" fill="none" stroke="#efe5c6" stroke-width="30"/><path d="M392 500V400h58v100ZM392 400l29 -78 29 78Z" fill="#8a5a44"/><rect x="450" y="440" width="84" height="60" fill="#a56d52"/>' + words('Middlemarch', 176, 82, '#39482c') + words('George Eliot', 238, 38, '#39482c')),
  'i-letters': svg('<rect width="600" height="900" fill="#efe6d2"/><rect x="38" y="38" width="524" height="824" fill="none" stroke="#7a2f22" stroke-width="6"/><path d="M300 470c-70 20 -96 90 -92 168 44 -6 82 -40 92 -90M300 470c70 20 96 90 92 168 -44 -6 -82 -40 -92 -90M300 440V700" fill="none" stroke="#7a2f22" stroke-width="8" stroke-linecap="round"/>' + words('Letters', 220, 84, '#3a2f22') + words('from a Stoic', 306, 66, '#3a2f22') + words('Seneca', 800, 40, '#3a2f22')),
  'i-odyssey': svg('<rect width="600" height="900" fill="#c8693f"/><path d="M0 96H600M0 804H600" stroke="#23180f" stroke-width="12"/><path d="M110 560C180 620 420 620 510 540L486 640H160Z" fill="#23180f"/><path d="M300 566V330" stroke="#23180f" stroke-width="12"/><path d="M196 350H404L388 508H212Z" fill="#23180f"/><circle cx="300" cy="430" r="34" fill="none" stroke="#c8693f" stroke-width="8"/>' + [680, 724].map((y) => wave(y, '#23180f', 8)).join('') + words('The Odyssey', 230, 84, '#23180f') + words('Homer', 868, 40, '#23180f')),
  'i-moby': svg('<rect width="600" height="900" fill="#cfdfe0"/><rect y="600" width="600" height="300" fill="#4d7f8c"/><path d="M300 640C292 540 280 500 210 456 160 424 120 430 92 402 170 356 270 380 300 446 330 380 430 356 508 402 480 430 440 424 390 456 320 500 308 540 300 640Z" fill="#fbfaf4" stroke="#33535c" stroke-width="7"/>' + [650, 706, 764].map((y) => wave(y, '#8fb8be')).join('') + words('Moby-Dick', 190, 90, '#23414a') + words('Herman Melville', 256, 38, '#23414a')),
}
const BLOB = Object.fromEntries(Object.keys(JACKETS).map((id, i) => [id, `c${i}`.repeat(32)]))

// `author` is what its row in Details has room for.
export const TREASURE = { creator: 'Robert Louis Stevenson', author: 'R. L. Stevenson', year: 1883, pages: '292', about: 'A boy, a map, and a crew that wants what’s on it.' }
export const LINE = 'I could smell the tar. Next time, more boats.'

/** The opening of Treasure Island (1883). */
const CHAPTERS = [
  [['h', 'Treasure Island'], ['p', 'Robert Louis Stevenson. 1883.']],
  [
    ['h', '1. The Old Sea-dog at the Admiral Benbow'],
    ['p', 'Squire Trelawney, Dr. Livesey, and the rest of these gentlemen having asked me to write down the whole particulars about Treasure Island, from the beginning to the end, keeping nothing back but the bearings of the island, and that only because there is still treasure not yet lifted, I take up my pen in the year of grace 17— and go back to the time when my father kept the Admiral Benbow inn and the brown old seaman with the sabre cut first took up his lodging under our roof.'],
    ['p', 'I remember him as if it were yesterday, as he came plodding to the inn door, his sea-chest following behind him in a hand-barrow—a tall, strong, heavy, nut-brown man, his tarry pigtail falling over the shoulder of his soiled blue coat, his hands ragged and scarred, with black, broken nails, and the sabre cut across one cheek, a dirty, livid white.'],
    ['p', 'I remember him looking round the cover and whistling to himself as he did so, and then breaking out in that old sea-song that he sang so often afterwards:'],
    ['p', '“Fifteen men on the dead man’s chest— Yo-ho-ho, and a bottle of rum!”'],
    ['p', 'in the high, old tottering voice that seemed to have been tuned and broken at the capstan bars. Then he rapped on the door with a bit of stick like a handspike that he carried, and when my father appeared, called roughly for a glass of rum. This, when it was brought to him, he drank slowly, like a connoisseur, lingering on the taste and still looking about him at the cliffs and up at our signboard.'],
    ['p', '“This is a handy cove,” says he at length; “and a pleasant sittyated grog-shop. Much company, mate?”'],
  ],
]

/** The picture dropped into the note: Sam's cover B, printed and lying on the
 *  table of the café, with Ana's red pencil round the title and the name. */
export const PICTURE = 'cover-with-anas-pencil.jpg'
const table = (cover) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1440 800" width="1440" height="800">
<rect width="1440" height="800" fill="#c79a6b"/>${[90, 250, 400, 545, 700].map((y, i) => `<path d="M0 ${y}Q${360 + i * 90} ${y - 16} 720 ${y + 4}T1440 ${y - 6}" fill="none" stroke="#b58858" stroke-width="${3 + (i % 2) * 2}"/>`).join('')}
<g transform="translate(470 18) rotate(-4)"><rect x="12" y="16" width="573" height="764" fill="#6f4e30" opacity=".35"/><rect x="-9" y="-9" width="591" height="782" fill="#fbf7ee"/>${cover.replace(/<svg[^>]*>/, '<svg x="0" y="0" width="573" height="764" viewBox="0 0 720 960">')}
<g fill="none" stroke="#e2402f" stroke-width="7" stroke-linecap="round"><path d="M118 104C130 30 446 18 462 96S330 186 214 180 104 146 132 78"/><path d="M196 722C200 686 372 682 384 722S300 764 236 758 184 730 214 704"/><path d="M462 96C520 92 560 80 606 52M606 52l-30 2M606 52l-14 27"/></g></g>
<circle cx="1230" cy="250" r="150" fill="#6f4e30" opacity=".25"/><circle cx="1220" cy="236" r="150" fill="#f6efe0"/><circle cx="1220" cy="236" r="96" fill="#e6dcc6"/><circle cx="1220" cy="236" r="82" fill="#5a3b2a"/><path d="M1190 210q30 -30 60 0t-60 52" fill="none" stroke="#8a6048" stroke-width="7" stroke-linecap="round"/>
<g transform="translate(150 640) rotate(-62)"><rect width="430" height="26" rx="4" fill="#d23b2b"/><rect width="430" height="9" rx="4" fill="#e8604f"/><path d="M430 0L486 13 430 26Z" fill="#edd3a8"/><path d="M468 9L486 13 468 17Z" fill="#d23b2b"/></g></svg>`

/** The end of `mock-files.ts`: the book, as a file in Sam's folder, and the
 *  picture, whichever way it comes in. */
function filesGlue(jacket, table, picture) {
  const s = db()
  const scene = table(made.get('file-cover'))
  const add = addFile
  addFile = (name, ...rest) => {
    const f = add(name, ...rest)
    if (name === picture) made.set(f.id, scene)
    return f
  }
  const pic = s.files.find((f) => f.id === 'file-cover')
  s.files.push({ ...pic, id: 'file-marked', storage: { kind: 'plain', path: 'Notes/' + picture }, name: picture, mime: 'image/jpeg', origin: 'notes', hash: 'e'.repeat(64), caption: '', tags: [], favourite: false, media: { ...pic.media, width: 1440, height: 800 } })
  made.set('file-marked', scene)
  window.__nlPicture = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(scene)
  const like = s.files.find((f) => f.id === 'file-letters')
  s.files.push({ ...like, id: 'file-treasure', storage: { kind: 'plain', path: 'Books/Treasure Island.epub' }, name: 'Treasure Island.epub', size: 388 * 1024, hash: 'c'.repeat(64), caption: '', tags: ['books'], modifiedAt: nowIso(), addedAt: nowIso(), updatedAt: nowIso() })
  made.set('file-treasure', jacket)
}
/** The end of `mock-documents.ts`: what is in it. */
function bookGlue(chapters) {
  const was = documentOf
  let mine
  documentOf = (file) => file.id !== 'file-treasure' ? was(file)
    : (mine ??= lay('epub', { ...NO_META, title: 'Treasure Island', authors: ['Robert Louis Stevenson'], language: 'en', published: '1883' }, chapters.map((c) => c.map(([k, t]) => (k === 'h' ? h(1, t) : p(t)))), chapters.map((_, i) => 'part' + i + '.xhtml')))
}

/** The end of `mock-library.ts`: jackets, two books, somebody Sam has not
 *  talked to since September, and a look-up that knows its Stevenson. */
function libraryGlue(D) {
  for (const [id, src] of Object.entries(D.jackets)) {
    COVERS[D.blob[id]] = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(src)
    const item = items.find((i) => i.id === id)
    if (item) item.cover = D.blob[id]
  }
  const monday = new Date()
  monday.setHours(12, 0, 0, 0)
  monday.setDate(monday.getDate() - ((monday.getDay() + 6) % 7))
  const on = (n) => { const d = new Date(monday); d.setDate(d.getDate() + n); return d }
  const dayOf = (n) => on(n).toISOString().slice(0, 10)
  const log = (id, itemId, event, n, note, extra = {}) => logs.push({ id, itemId, event, date: dayOf(n), tz: 'Europe/Lisbon', note, rating: null, position: null, minutes: null, createdAt: on(n).toISOString(), updatedAt: on(n).toISOString(), ...extra })
  const T = D.treasure
  const treasure = (more = {}) => ({ creator: T.creator, year: T.year, summary: T.about, cover: D.blob['i-treasure'], facts: { author: T.author, pages: T.pages }, source: 'openLibrary', ...more })
  // The seeds are Sam's (notes.mjs); a book nearly read joins them. Starred
  // books come first, so it is the second on the shelf, and the third once
  // Treasure Island is added: the column beside an open book, which is the
  // book it is open at.
  items.find((i) => i.id === 'i-odyssey').favourite = false
  items.push(seedItem({
    id: 'i-kidnapped', kindId: 'k-book', title: 'Kidnapped', creator: T.creator, year: 1886, status: D.thursday ? 'done' : 'active', cover: D.blob['i-kidnapped'],
    summary: 'A stolen inheritance, a shipwreck, and a long walk home across the Highlands.', tags: ['sea'], facts: { author: T.creator, pages: '246' }, favourite: true,
    progress: { position: 246, total: 246, unit: 'page' }, startedOn: dayOf(-19), finishedOn: D.thursday ? dayOf(0) : null,
    rating: D.thursday ? 90 : null, notes: D.thursday ? D.line : '', createdAt: on(-52).toISOString(), updatedAt: on(D.thursday ? 0 : -1).toISOString(),
  }))
  log('nl-l-1', 'i-kidnapped', 'started', -19, '')
  if (D.thursday) {
    log('nl-l-2', 'i-kidnapped', 'finished', 0, '')
    items.unshift(seedItem({ id: 'i-treasure', kindId: 'k-book', title: 'Treasure Island', ...treasure(), createdAt: on(0).toISOString(), updatedAt: on(0).toISOString() }))
  }
  items.push(seedItem({
    id: 'i-bea', kindId: 'k-contact', title: 'Bea Calder', status: 'active', subtitle: 'Bookbinder', summary: 'Shared a flat in Bristol for three years. In Porto now.',
    facts: { relationship: 'Friend', phone: '+44 7700 900142' }, createdAt: on(-210).toISOString(), updatedAt: on(-86).toISOString(),
  }))
  log('nl-l-3', 'i-bea', 'contact', -86, 'New job, new cat.', { via: 'call' })
  log('nl-l-4', 'i-bea', 'contact', -140, 'Sent a photo of the old kitchen.', { via: 'message' })
  keepInTouch.settings.enabled = false
  keepInTouch.lastRun = null
  keepInTouch.lastReport = null

  const hits = [
    { title: 'Treasure Island', creator: T.creator, year: T.year, summary: T.about, facts: { author: T.creator, pages: T.pages } },
    { title: 'The Story of the Treasure Seekers', creator: 'E. Nesbit', year: 1899, summary: '', facts: { author: 'E. Nesbit', pages: '208' } },
    { title: 'The Treasure Finders', creator: 'Various', year: 1911, summary: '', facts: {} },
  ].map((x, i) => ({ subtitle: '', url: 'https://books.example.com/' + i, imageUrl: '', rating: null, ratingCount: null, source: 'openLibrary', ...x }))
  const was = mockLibrary
  mockLibrary = (cmd, args) => {
    if (cmd === 'lookup_metadata' && /^tre/i.test(args.query ?? '')) return hits.filter((x) => x.title.toLowerCase().includes(String(args.query).trim().toLowerCase()))
    if (cmd === 'add_item' && /^treasure island/i.test(args.title ?? '')) {
      const now = new Date().toISOString()
      const item = seedItem({ id: 'i-treasure', kindId: args.kindId, title: 'Treasure Island', ...treasure(), createdAt: now, updatedAt: now })
      items.unshift(item)
      return { item, lookedUp: true }
    }
    return was(cmd, args)
  }
}

/** The end of `mock.ts`: a note saved from the web, and on Thursday the one
 *  written on Monday. */
function notesGlue(D) {
  const monday = new Date()
  monday.setHours(0, 0, 0, 0)
  monday.setDate(monday.getDate() - ((monday.getDay() + 6) % 7))
  const at = (n, h, m) => { const d = new Date(monday); d.setDate(d.getDate() + n); d.setHours(h, m); return d.toISOString() }
  const text = (t) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] })
  const head = (t) => ({ type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: t }] })
  const base = { tags: [], pinned: false, purpose: null, attachments: [] }
  notes.push({ ...base, id: 'nl-web', title: 'How to price a print', tags: ['market'], origin: 'web', createdAt: at(-3, 18, 20), updatedAt: at(-3, 18, 20),
    body: { type: 'doc', content: [text('Count the paper, the ink and the sleeve. Then count the hour you spent packing it, which everybody forgets.'), head('Three prices, not one'), text('People at a stall like to choose. Give them a small, a large and something for three euros.')] } })
  if (!D.thursday) return
  notes.push({ ...base, id: 'nl-ana', title: D.note.title, origin: 'own', createdAt: at(0, 8, 21), updatedAt: at(0, 8, 26), body: D.note.body })
  // Three days have gone by since Sam's week was written down: the cover's own
  // list was finished on Wednesday, and what came in on Sunday night is Sunday's.
  const cover = notes.find((n) => n.id === 'note-cover')
  const tick = (b) => {
    if (b.type === 'taskItem') b.attrs = { ...b.attrs, checked: true }
    b.content?.forEach(tick)
  }
  tick(cover.body)
  cover.updatedAt = at(2, 17, 5)
  Object.assign(notes.find((n) => n.id === 'n-job-cards'), { createdAt: at(-1, 21, 52), updatedAt: at(-1, 21, 52) })
}

/** The end of `mock-proposals.ts`: what Jatayu suggests once Keep in touch is
 *  on. Held back until the lesson says so. */
function touchGlue(days) {
  proposals.length = 0
  window.__nlTouch = () => {
    const now = new Date().toISOString()
    const last = 'Last caught up September 12, 2026 by phone: New job, new cat.'
    proposals.push({
      id: 'prop-bea', kind: 'task', payload: { type: 'create', record: { kind: 'task', value: seedTask({ id: 't-prop-bea', title: 'Get in touch with Bea Calder', notes: last }) } },
      caption: 'Get in touch with Bea Calder', why: 'Every 30 days, and it has been ' + days + '. ' + last, about: { kind: 'item', id: 'i-bea' }, madeBy: { type: 'keepInTouch' },
      madeAt: now, expiresAt: new Date(Date.now() + 6 * 86400000).toISOString(), outcome: { type: 'pending' }, seen: true, updatedAt: now,
    })
  }
}

// ── What is written, and what comes of it ────────────────────────────────

const run = (t) => [{ type: 'text', text: t }]
const para = (t) => ({ type: 'paragraph', content: run(t) })
const todo = (list) => ({ type: 'taskList', content: list.map((t) => ({ type: 'taskItem', attrs: { checked: false }, content: [para(t)] })) })
export const NOTE = {
  title: 'Coffee with Ana',
  loose: 'Rita could print two tests on Wednesday, if I ask. I still owe Ana for the coffee. And I have to read Treasure Island, says Ana, again.',
  heading: 'Changes to the cover',
  // Short enough to stay clear of the line the app writes over a drop.
  changes: ['Cream title, so only the lantern is yellow', 'Clear the waves behind my name'],
}
const BODY = { type: 'doc', content: [para(NOTE.loose), { type: 'heading', attrs: { level: 1 }, content: run(NOTE.heading) }, todo(NOTE.changes), { type: 'media', attrs: { file: 'file-marked', kind: 'image', mime: 'image/jpeg', filename: PICTURE, caption: '', width: 1440, height: 800 } }] }

export const TASKS = [
  { title: 'Ask Rita for two test prints', dueDate: '2026-12-09' },
  { title: 'Pay Ana back for the coffee', dueDate: null },
  { title: 'Read Treasure Island', dueDate: null },
]

const answers = {
  // No bird in the chat: drawn sixty times a second, it is most of the work of a picture.
  agent_settings: 'async (a, was) => ({ ...(await was()), companion: null })',
  // Held back until the lesson says so (`suggestions`).
  quick_note_title: `async () => (await window.__nlRead, ${JSON.stringify(NOTE.title)})`,
  quick_note_tasks: `async () => (await window.__nlRead, ${JSON.stringify(TASKS.map((t) => ({ dueTime: null, priority: null, estimateMinutes: null, tags: [], ...t })))})`,
  quick_note_labels: `async () => ({ tags: ['lantern'], purpose: null })`,
}

export const world = ({ thursday = false } = {}) => ({
  ...(thursday ? { now: '2026-12-10T09:05:00Z' } : {}),
  answers,
  append: {
    'mock-files.ts': `;(${filesGlue})(${JSON.stringify(JACKETS['i-treasure'])}, ${table}, ${JSON.stringify(PICTURE)});`,
    'mock-documents.ts': `;(${bookGlue})(${JSON.stringify(CHAPTERS)});`,
    'mock-library.ts': `;(${libraryGlue})(${JSON.stringify({ jackets: JACKETS, blob: BLOB, treasure: TREASURE, line: LINE, thursday })});`,
    'mock.ts': `;(${notesGlue})(${JSON.stringify({ thursday, note: { title: NOTE.title, body: BODY } })});`,
    'mock-proposals.ts': `;(${touchGlue})(${thursday ? 89 : 86});`,
  },
})

// ── What the lesson does behind the scenes ───────────────────────────────

/** Nothing locks, nothing flutters, and the next chat is an empty one. */
export const ready = async (t) => {
  await t.page.emulateMedia({ reducedMotion: 'reduce' })
  await t.eval(async () => {
    const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
    app.status = { ...app.status, autoLockSeconds: 0 }
    const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
    await agent.load()
    await agent.startThread()
    if (agent.open) await agent.toggle()
  })
  await t.wait(800)
}
export const shutChat = (t) => t.eval(async () => {
  const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
  if (agent.open) await agent.toggle()
})
/** Shut, and the next time it opens it is a new chat. */
export const newChat = async (t) => {
  await shutChat(t)
  await t.eval(async () => (await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')).agent.startThread())
}
/** Jatayu is still reading the note until the function this gives back is called. */
export const suggestions = async (t) => {
  await t.eval(() => { window.__nlRead = new Promise((r) => (window.__nlHave = r)) })
  return () => t.eval(() => window.__nlHave())
}
/** How wide the chat at the right is: its edge can be dragged, and it comes
 *  back as it was left. For the next time it is opened. */
export const chatWidth = (t, px) => t.eval((px) => localStorage.setItem('jatayu:assistant-width', String(px)), px)
/** `t.look` and `t.mark` without the picture they may take first. Where a click
 *  has just taken one, a second (a hover fading out) only makes what comes next
 *  late. */
export const go = async (t, target, o = {}) => t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad: 1, max: 3, dur: 22, ...o })
export const ring = async (t, target, o = {}) => t.push({ kind: 'mark', rect: await t.rect(target), pad: 6, for: 1.8, ...o })
/** Scroll what holds a target until the top of the target is at `y`; with
 *  `now`, before anything is shown. */
export const scrollTo = async (t, target, y, { now, ...o }) => {
  const dy = await target.evaluate((el, y) => {
    let box = el.parentElement
    while (box && !(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement
    document.querySelectorAll('[data-nl-scroll]').forEach((e) => e.removeAttribute('data-nl-scroll'))
    box.setAttribute('data-nl-scroll', '')
    const to = box.scrollTop + el.getBoundingClientRect().top - y
    return Math.max(0, Math.min(box.scrollHeight - box.clientHeight, to)) - box.scrollTop
  }, y)
  if (now) return t.page.locator('[data-nl-scroll]').evaluate((el, dy) => void (el.scrollTop += dy), dy)
  await t.scroll('[data-nl-scroll]', dy, o)
}
/** To an app, and in Library to a shelf and one thing on it. */
export const goTo = (t, section, kind, item) => t.eval(async ([section, kind, item]) => {
  const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
  await app.goTo(section)
  if (section !== 'library') return
  const { library } = await window.__jl.mod('/src/lib/library/library.svelte.ts')
  await library.start()
  for (let i = 0; i < 40 && !library.kinds.length; i++) await new Promise((r) => setTimeout(r, 100))
  if (kind) await library.selectShelf(kind)
  if (item) await library.open(item)
}, [section, kind, item])
/** The picture comes in with the pointer, from outside the window, and is let
 *  go over the page. On the line where the writing stopped: the app draws its
 *  mark under the pointer, but puts the picture in at the text cursor, and
 *  there the two agree. Let go under the last line, nothing takes it. */
export const dropPicture = async (t, on, name) => {
  await t.eval(async (name) => {
    const img = new Image()
    img.src = window.__nlPicture
    await img.decode()
    const c = document.createElement('canvas')
    c.width = 1440
    c.height = 800
    c.getContext('2d').drawImage(img, 0, 0)
    const blob = await new Promise((r) => c.toBlob(r, 'image/jpeg', 0.92))
    const g = document.createElement('div')
    g.id = 'nl-ghost'
    g.style.cssText = 'position:fixed;z-index:99999;width:150px;height:83px;border-radius:8px;opacity:.92;pointer-events:none;box-shadow:0 10px 30px rgba(30,20,10,.35);background:url(' + JSON.stringify(c.toDataURL('image/jpeg', 0.9)) + ') center/cover'
    window.__nlDrag = (type, x, y) => {
      const dt = new DataTransfer()
      dt.items.add(new File([blob], name, { type: 'image/jpeg' }))
      const el = document.elementFromPoint(x, y) ?? document.body
      el.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: dt, clientX: x, clientY: y }))
      if (type === 'drop') return g.remove()
      if (!g.isConnected) document.body.append(g)
      g.style.left = x + 8 + 'px'
      g.style.top = y + 8 + 'px'
    }
  }, name)
  const from = { x: 1270, y: 620 }
  const to = { x: 700, y: 520 }
  const n = 20
  await t.frames(n, async (i) => {
    const k = 1 - Math.pow(1 - (i + 1) / n, 3)
    const p = { x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k }
    await t.eval(([x, y]) => window.__nlDrag('dragover', x, y), [p.x, p.y])
    return p
  }, { on })
  await t.eval(([x, y]) => window.__nlDrag('drop', x, y), [to.x, to.y])
  await t.wait(1200)
  await t.show({ fade: 4 })
}

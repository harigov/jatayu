// What the lesson on Files (lessons/files.mjs) stages of its own, over Sam's
// folder in capture/sam/files.mjs: the book of the winter evenings, as an
// EPUB and as an audiobook of the same name; the walk on the pier, caught
// while it is being written down; and a player and a conversation out loud
// that go when the lesson says so (`window.__fl`).
//
// The book is The Hound of the Baskervilles (A. Conan Doyle, 1902), in its
// own words: chapter I, and the part of chapter III that is on screen.

// Links in an answer name a file by its id, and only an id written as the
// vault writes them is a link (ui/src/lib/files/documents.ts, FILE_LINK).
export const CONTRACT = '0198f000-0000-7000-8000-00000000c0a1'
export const WALK = 'file-walk'
export const BOOK = '0198f000-0000-7000-8000-0000000b0001'
export const AUDIO = '0198f000-0000-7000-8000-0000000b0002'

const min = (m, s = 0) => (m * 60 + s) * 1000

/** Chapter, the page it begins on, and when it is read. */
const CHAPTERS = [
  ['Mr. Sherlock Holmes', 2, min(0)],
  ['The Curse of the Baskervilles', 11, min(17, 10)],
  ['The Problem', 23, min(41)],
  ['Sir Henry Baskerville', 34, min(61, 40)],
  ['Three Broken Threads', 48, min(87, 30)],
  ['Baskerville Hall', 60, min(111, 20)],
  ['The Stapletons of Merripit House', 73, min(135, 10)],
  ['First Report of Dr. Watson', 90, min(167, 25)],
  ['Second Report of Dr. Watson', 99, min(184, 50)],
  ['Extract from the Diary of Dr. Watson', 119, min(222, 55)],
  ['The Man on the Tor', 131, min(246, 45)],
  ['Death on the Moor', 148, min(279)],
  ['Fixing the Nets', 164, min(309, 20)],
  ['The Hound of the Baskervilles', 180, min(339, 40)],
  ['A Retrospection', 196, min(369, 20)],
]
const PAGES = 207
const LENGTH = min(391, 55)

const ONE = [
  'Mr. Sherlock Holmes, who was usually very late in the mornings, save upon those not infrequent occasions when he was up all night, was seated at the breakfast table. I stood upon the hearth-rug and picked up the stick which our visitor had left behind him the night before. It was a fine, thick piece of wood, bulbous-headed, of the sort which is known as a “Penang lawyer.” Just under the head was a broad silver band nearly an inch across. “To James Mortimer, M.R.C.S., from his friends of the C.C.H.,” was engraved upon it, with the date “1884.” It was just such a stick as the old-fashioned family practitioner used to carry—dignified, solid, and reassuring.',
  '“Well, Watson, what do you make of it?”',
  'Holmes was sitting with his back to me, and I had given him no sign of my occupation.',
  '“How did you know what I was doing? I believe you have eyes in the back of your head.”',
  '“I have, at least, a well-polished, silver-plated coffee-pot in front of me,” said he. “But, tell me, Watson, what do you make of our visitor’s stick?”',
]

/** [page, words] of chapter III. */
const THREE = [
  [23, 'I confess at these words a shudder passed through me. There was a thrill in the doctor’s voice which showed that he was himself deeply moved by that which he told us. Holmes leaned forward in his excitement and his eyes had the hard, dry glitter which shot from them when he was keenly interested.'],
  [23, '“You saw this?”'],
  [23, '“As clearly as I see you.”'],
  [23, '“And you said nothing?”'],
  [23, '“What was the use?”'],
  [23, '“How was it that no one else saw it?”'],
  [23, '“The marks were some twenty yards from the body and no one gave them a thought. I don’t suppose I should have done so had I not known this legend.”'],
  [24, '“There are many sheep-dogs on the moor?”'],
  [24, '“No doubt, but this was no sheep-dog.”'],
  [24, '“You say it was large?”'],
  [24, '“Enormous.”'],
  [24, '“But it had not approached the body?”'],
  [24, '“No.”'],
  [24, '“What sort of night was it?”'],
  [24, '“Damp and raw.”'],
  [24, '“But not actually raining?”'],
  [24, '“No.”'],
  [25, '“What is the alley like?”'],
  [25, '“There are two lines of old yew hedge, twelve feet high and impenetrable. The walk in the centre is about eight feet across.”'],
  [25, '“Is there anything between the hedges and the walk?”'],
  [25, '“Yes, there is a strip of grass about six feet broad on either side.”'],
  [25, '“I understand that the yew hedge is penetrated at one point by a gate?”'],
  [25, '“Yes, the wicket-gate which leads on to the moor.”'],
  [26, '“Now, tell me, Dr. Mortimer—and this is important—the marks which you saw were on the path and not on the grass?”'],
  [26, '“No marks could show on the grass.”'],
  [26, '“Were they on the same side of the path as the moor-gate?”'],
  [26, '“Yes; they were on the edge of the path on the same side as the moor-gate.”'],
  [26, '“You interest me exceedingly. Another point. Was the wicket-gate closed?”'],
  [26, '“Closed and padlocked.”'],
  [26, '“And what marks did you see by the wicket-gate?”'],
  [26, '“None in particular.”'],
  [26, '“Good heaven! Did no one examine?”'],
  [26, '“Yes, I examined, myself.”'],
  [26, '“And found nothing?”'],
  [26, '“It was all very confused. Sir Charles had evidently stood there for five or ten minutes.”'],
  [26, '“How do you know that?”'],
  [26, '“Because the ash had twice dropped from his cigar.”'],
  [27, '“Excellent! This is a colleague, Watson, after our own heart. But the marks?”'],
  [27, '“He had left his own marks all over that small patch of gravel. I could discern no others.”'],
  [27, 'Sherlock Holmes struck his hand against his knee with an impatient gesture.'],
  [27, '“If I had only been there!” he cried. “It is evidently a case of extraordinary interest, and one which presented immense opportunities to the scientific expert.”'],
  [28, '“There is a realm in which the most acute and most experienced of detectives is helpless.”'],
  [28, '“You mean that the thing is supernatural?”'],
  [28, '“I did not positively say so.”'],
  [28, '“No, but you evidently think it.”'],
  [28, '“Since the tragedy, Mr. Holmes, there have come to my ears several incidents which are hard to reconcile with the settled order of Nature.”'],
]
/** What to ask about: the ash. */
export const ASH = 'Because the ash had twice dropped from his cigar'

/** What each other chapter opens with, so that a neighbour is never empty. */
const FIRST = {
  1: '“I have in my pocket a manuscript,” said Dr. James Mortimer.',
  3: 'Our breakfast table was cleared early, and Holmes waited in his dressing-gown for the promised interview.',
}

const doc = () => {
  const chapters = [{ page: 1, blocks: [['h', 1, 'The Hound of the Baskervilles'], ['p', 'Arthur Conan Doyle'], ['p', 'Another adventure of Sherlock Holmes']] }]
  CHAPTERS.forEach(([title, page], i) => {
    const blocks = i === 0 ? ONE.map((t) => ['p', t]) : i === 2 ? THREE.map(([pg, t]) => ['p', t, pg]) : [['p', FIRST[i] ?? '']]
    chapters.push({ page, blocks: [['h', 1, `Chapter ${i + 1}. ${title}`], ...blocks] })
  })
  return chapters
}

const at = (m, sec, text) => [min(m, sec), 'p', text]
/** Chapter III, read out: about the minute this lesson asks after. */
const HEARD = [
  at(49, 52, '“Good heaven! Did no one examine?”'),
  at(49, 56, '“Yes, I examined, myself.”'),
  at(49, 59, '“And found nothing?”'),
  at(50, 2, '“It was all very confused. Sir Charles had evidently stood there for five or ten minutes.”'),
  at(50, 9, '“How do you know that?”'),
  at(50, 12, '“Because the ash had twice dropped from his cigar.”'),
  at(51, 50, '“There is a realm in which the most acute and most experienced of detectives is helpless.”'),
  at(51, 58, '“You mean that the thing is supernatural?”'),
  at(52, 2, '“I did not positively say so.”'),
  at(52, 5, '“No, but you evidently think it.”'),
  at(52, 9, '“Since the tragedy, Mr. Holmes, there have come to my ears several incidents which are hard to reconcile with the settled order of Nature.”'),
  at(52, 19, '“For example?”'),
  at(52, 21, '“I find that before the terrible event occurred several people had seen a creature upon the moor which corresponds with this Baskerville demon, and which could not possibly be any animal known to science. They all agreed that it was a huge creature, luminous, ghastly, and spectral. I have cross-examined these men, one of them a hard-headed countryman, one a farrier, and one a moorland farmer, who all tell the same story.”'),
  at(52, 58, '“And you, a trained man of science, believe it to be supernatural?”'),
  at(53, 4, '“I do not know what to believe.”'),
  at(53, 8, 'Holmes shrugged his shoulders. “I have hitherto confined my investigations to this world,” said he.'),
  at(53, 40, '“But now, Dr. Mortimer, tell me this. If you hold these views, why have you come to consult me at all?”'),
  at(54, 4, '“Then, how can I assist you?”'),
  at(54, 7, '“By advising me as to what I should do with Sir Henry Baskerville, who arrives at Waterloo Station”—Dr. Mortimer looked at his watch—“in exactly one hour and a quarter.”'),
  at(54, 21, '“He being the heir?”'),
  at(54, 24, '“Yes. On the death of Sir Charles we inquired for this young gentleman and found that he had been farming in Canada.”'),
]
/** Where it has got to when somebody asks out loud, and when they type. */
export const ASKED_AT = min(53, 1)
export const TYPED_AT = min(54, 40)
/** Where Waterloo is said. */
export const WATERLOO = min(54, 7) / 1000

const said = () => CHAPTERS.flatMap(([title, , start], i) => [
  [start, 'h', `Chapter ${i + 1}. ${title}`],
  ...(i === 0 ? [[start + 4000, 'p', ONE[0]]] : i === 2 ? HEARD : []),
])

// ── The drawing ─────────────────────────────────────────────────────────
// What the crate was for: she stands on it, and reaches the lamp. In the
// shapes of Sam's other pictures (capture/sam/files.mjs, DRAW).

const ripples = Array.from({ length: 26 }, (_, i) => `<path d="M${(i * 263) % 1100} ${560 + i * 9.4}q30 -7 60 0t60 0" fill="none" stroke="#e9b75c" stroke-width="3" stroke-linecap="round" opacity=".5"/>`).join('')
const SKETCH = `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800" viewBox="0 0 1200 800"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1b2547"/><stop offset="1" stop-color="#4b6a8c"/></linearGradient></defs><rect width="1200" height="800" fill="url(#s)"/>${Array.from({ length: 22 }, (_, i) => `<circle cx="${(i * 197) % 1180 + 10}" cy="${(i * 71) % 330 + 20}" r="${i % 3 ? 2 : 3}" fill="#f4ede0" opacity=".7"/>`).join('')}<rect y="540" width="1200" height="260" fill="#263a58"/>${ripples}<path d="M0 560H800V600H0Z" fill="#6d5440"/>${Array.from({ length: 14 }, (_, i) => `<rect x="${24 + i * 56}" y="596" width="14" height="${110 + (i % 3) * 16}" fill="#4d3b2e"/>`).join('')}<rect x="700" y="190" width="18" height="372" fill="#0d1224"/><path d="M709 196H620" stroke="#0d1224" stroke-width="14" stroke-linecap="round"/><g transform="translate(622 300) scale(1.25)"><circle r="150" fill="#ffd36b" opacity=".14"/><circle r="86" fill="#ffd36b" opacity=".26"/><path d="M0 -84V-60" stroke="#0d1224" stroke-width="6"/><path d="M-40 -40L-26 -58H26L40 -40Z" fill="#2b241f"/><rect x="-32" y="-40" width="64" height="78" rx="8" fill="#ffe39a" stroke="#2b241f" stroke-width="7"/><path d="M0 -18c16 18 12 34 0 38c-12-4-16-20 0-38Z" fill="#ef8a2b"/><rect x="-42" y="38" width="84" height="14" rx="5" fill="#2b241f"/></g><g><rect x="440" y="482" width="104" height="78" fill="#a98561" stroke="#6d5440" stroke-width="6"/><path d="M440 508H544M440 534H544" stroke="#6d5440" stroke-width="5"/></g><g transform="translate(492 452) scale(1.35)"><rect x="-20" y="-4" width="13" height="26" fill="#2f3d52"/><rect x="7" y="-4" width="13" height="26" fill="#2f3d52"/><path d="M-34 0L0 -96L34 0Z" fill="#c4533f"/><circle cy="-108" r="24" fill="#e9b893"/><path d="M-26 -112a26 26 0 0 1 52 0q-26 -14 -52 0Z" fill="#5a3b2a"/><path d="M8 -74L60 -100" stroke="#e9b893" stroke-width="10" stroke-linecap="round"/></g></svg>`
const CRATE = 'file-crate'

// ── Glue: runs in the page, at the end of the mock's modules ────────────

function filesGlue(D) {
  const s = db()
  // The contract by an id that a link can name.
  const contract = s.files.find((f) => f.id === 'file-contract')
  contract.id = D.CONTRACT
  const day = (d, h) => {
    const t = new Date(Date.now() - d * 86400000)
    t.setHours(h, 5, 0, 0)
    return t.toISOString()
  }
  const like = s.files.find((f) => f.id === 'file-letters')
  MIME.m4b = 'audio/mp4'
  const add = (id, path, d, kb, media, more = {}) => {
    const name = baseName(path)
    const mime = mimeOf(name)
    s.files.push({
      ...like, id, storage: { kind: 'plain', path }, name, kind: kindOf(mime, name), mime, size: kb * 1024, hash: hexHash('content:' + path),
      modifiedAt: day(d, 20), addedAt: day(d, 20), updatedAt: day(d, 20), media, caption: '', tags: [], favourite: false, ...more,
    })
  }
  add(D.BOOK, 'Books/The Hound of the Baskervilles.epub', 2, 612, {}, { tags: ['books'] })
  add(D.AUDIO, 'Books/The Hound of the Baskervilles.m4b', 3, 184320, { durationMs: D.LENGTH, codec: 'aac' }, { tags: ['books'] })
  // October's, come in the first days of November.
  add('file-bank', 'Home/bank-statement-october.pdf', 34, 118, { pages: 3 })
  add('file-lease', 'Home/apartment-lease.pdf', 180, 244, { pages: 6 })
  const fl = (window.__fl ??= {})
  /** What the Feed keeps here is another lesson's. */
  fl.tidy = () => {
    const keep = s.files.filter((f) => !f.storage.path?.startsWith('Feed/'))
    s.files.splice(0, s.files.length, ...keep)
  }
  /** The drawing the crate was wanted for, once it is made. */
  fl.draw = () => {
    if (s.files.some((f) => f.id === D.CRATE)) return
    made.set(D.CRATE, D.SKETCH)
    add(D.CRATE, 'Studio/Lantern Keeper/spread-2-crate.png', 0, 702, { width: 2400, height: 1600 }, { tags: ['lantern keeper', 'spread'] })
  }
  const url = mockFileUrl
  mockFileUrl = (id) => (id === D.CRATE ? 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(D.SKETCH) : url(id === D.CONTRACT ? 'file-contract' : id))
}

function documentsGlue(D) {
  const fl = (window.__fl ??= {})
  const made = new Map()
  const words = (doc) => doc.blocks.reduce((n, b) => n + b.text.split(/\s+/).filter(Boolean).length, 0)
  const book = () => {
    const chapters = D.doc.map((c) => c.blocks.map((b) => (b[0] === 'h' ? h(b[1], b[2]) : p(b[1]))))
    const out = lay('epub', { ...NO_META, title: 'The Hound of the Baskervilles', authors: ['Arthur Conan Doyle'], language: 'en', published: '1902' }, chapters, chapters.map((_, i) => 'ch' + i + '.xhtml'))
    let i = 0
    for (const c of D.doc) for (const b of c.blocks) out.blocks[i++].page = b[0] === 'p' && b[2] ? b[2] : c.page
    for (const x of out.sections) x.page = out.blocks[x.block].page
    out.pages = D.PAGES
    return out
  }
  const audio = (file) => {
    const out = transcript(file, 'audiobook', D.said.map(([ms, k, text]) => at(ms, k === 'h' ? h(1, text) : p(text))), D.LENGTH, D.LENGTH)
    out.meta.authors = ['Arthur Conan Doyle']
    out.media.source = 'Transcribed by Harbor 3'
    return out
  }
  // As the app cuts them (crates/jatayu-core/src/documents.rs, `snippet`):
  // never in the middle of a word.
  snippet = (text, wanted) => {
    const flat = text.replace(/\s+/g, ' ').trim()
    const found = wanted.map((w) => flat.toLowerCase().indexOf(w)).filter((i) => i >= 0)
    const at = found.length ? Math.min(...found) : 0
    let from = Math.max(0, at - 66)
    let to = Math.min(flat.length, from + 200)
    if (from > 0) from = flat.indexOf(' ', from) + 1
    if (to < flat.length) to = flat.lastIndexOf(' ', to)
    return `${from > 0 ? '…' : ''}${flat.slice(from, to)}${to < flat.length ? '…' : ''}`
  }
  const was = documentOf
  documentOf = (file) => {
    if (file.id === D.BOOK || file.id === D.AUDIO) {
      if (!made.has(file.id)) made.set(file.id, file.id === D.BOOK ? book() : audio(file))
      return made.get(file.id)
    }
    const doc = was(file.id === D.CONTRACT ? { ...file, id: 'file-contract' } : file)
    // As far as it has been heard.
    if (file.id === D.WALK && fl.heard < 1) return { ...doc, blocks: doc.blocks.filter((b) => b.at < doc.media.durationMs * fl.heard), sections: doc.sections.filter((x) => x.atMs < doc.media.durationMs * fl.heard) }
    return doc
  }
  fl.heard = 1
  const plans = planOf
  planOf = (file, format) => {
    if (file.id === D.AUDIO) return { state: 'ready', kind: 'audiobook', totalMs: D.LENGTH, doneMs: D.LENGTH }
    const plan = plans(file, format)
    if (file.id === D.CRATE) return { state: 'ready', kind: 'picture', totalMs: 0, doneMs: 0 }
    return file.id === D.WALK && fl.heard < 1 ? { ...plan, state: 'working', doneMs: plan.totalMs * fl.heard } : plan
  }
  // A folder left out of the reading is not counted as searchable either.
  const counted = indexed
  indexed = (file) => counted(file) && !mockFilesInvoke('files_status', {}).settings.skipFolders.some((dir) => file.storage.path.startsWith(dir + '/'))
  const all = contents
  contents = (file, advance) => {
    const out = all(file, advance)
    // The whole of the book is not written out here.
    if (file.id === D.BOOK || file.id === D.AUDIO) out.words = 59_214
    return out
  }
}

/** The conversation out loud, one event at a time. */
function voiceGlue() {
  const fl = (window.__fl ??= {})
  mockVoiceStart = async (_conversation, _onScreen, onEvent) => {
    fl.voice = onEvent
    onEvent({ type: 'state', state: 'listening' })
  }
  mockVoiceStop = () => {
    const say = fl.voice
    fl.voice = null
    say?.({ type: 'ended', error: null })
  }
}

const D = { CONTRACT, WALK, BOOK, AUDIO, CRATE, SKETCH, PAGES, LENGTH, doc: doc(), said: said() }

export const OPEN = {
  section: 'files',
  // The camera comes close to a chat, and a chat is as wide as somebody who
  // dragged its edge would have it.
  dpr: 3,
  init: `try { localStorage.setItem('jatayu:assistant-width', '560') } catch {}`,
  append: {
    'mock-files.ts': `;(${filesGlue})(${JSON.stringify(D)});`,
    'mock-documents.ts': `;(${documentsGlue})(${JSON.stringify(D)});`,
    'mock-voice.ts': `;(${voiceGlue})();`,
  },
}

// ── The same folder, as the computer shows it ───────────────────────────

const FOLDER = '<svg viewBox="0 0 64 52" width="84" height="68"><path d="M4 8a5 5 0 0 1 5-5h15l6 7h25a5 5 0 0 1 5 5v29a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5Z" fill="#8fb0cf"/><path d="M4 19h56v25a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5Z" fill="#a9c5de"/></svg>'
export const folder = (names) => `<style>.fm { display: grid; grid-template-columns: repeat(3, 1fr); gap: 30px 12px; padding: 38px 30px; font-size: 16px; font-weight: 500; text-align: center } .fm svg { display: block; margin: 0 auto 8px }</style><div class="fm">${names.map((n) => `<div>${FOLDER}${n}</div>`).join('')}</div>`

/** A player with its own clock: the audiobook is six hours long, and is
 *  wherever the lesson says. As `WebAudioPlayer` behaves
 *  (ui/src/lib/audio/web.ts), with no sound. */
export const attachPlayer = async () => {
  const { player } = await window.__jl.mod('/src/lib/player/player.svelte.ts')
  const fake = {
    runsItself: false, loaded: false, positionMs: 0, durationMs: 0, paused: true, ended: false, seeking: false, speed: 1, failure: null,
    listen(events) { this.events = events; return () => {} },
    async load(track, { play }) {
      Object.assign(this, { loaded: true, positionMs: track.startMs, durationMs: track.durationMs ?? 0, speed: track.speed })
      this.events.measured()
      this.events.tick()
      if (play) this.play()
    },
    play() { this.paused = false; this.events.buffering(false); this.events.started() },
    pause() { if (this.paused) return; this.paused = true; this.events.paused() },
    seek(ms) { this.positionMs = ms; this.events.tick(); this.events.seeked() },
    jumpOver(span) { this.seek(span.endMs) },
    setSpeed(s) { this.speed = s; this.events.speedChanged() },
    setVolume() {}, setMuted() {}, unload() { this.loaded = false; this.paused = true }, async finish() {}, async flush() {}, plan() {}, async adopt() { return null }, showPosition() {}, offerSkipAd() {},
  }
  player.attach(document.createElement('audio'), { all: [fake], for: () => fake })
  /** Let it play for so many seconds. */
  window.__fl.play = (s) => {
    if (fake.paused) return
    fake.positionMs += s * 1000
    fake.events.tick()
  }
}

/** Which block of the audiobook's transcript is said at a time, and which of
 *  the book's holds some words. */
export const heardBlock = (ms) => D.said.findIndex(([t, k]) => t === ms && k === 'p')
export const bookBlock = (words) => D.doc.flatMap((c) => c.blocks).findIndex((b) => b[0] === 'p' && b[1].includes(words))

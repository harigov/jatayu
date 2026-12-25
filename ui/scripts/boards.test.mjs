// Behaviour checks for `boards.svelte.ts`: the pages of cards the vault holds,
// and what happens to the pages older builds kept in `localStorage`.
//
// The vault is a stub here (`api.boards`, `api.saveBoard`, `api.resetBoard`),
// so each case says what the vault holds and what it was asked. The pure half
// of the carry-over is checked without a store at all.

import { makeCheck, load, stubBrowser } from './harness.mjs'

const { check, ok, finish } = makeCheck()

/** A `localStorage` that keeps what it is given, so a key removed is seen to go. */
const memory = new Map()
const storage = {
  getItem: (key) => memory.get(key) ?? null,
  setItem: (key, value) => void memory.set(key, String(value)),
  removeItem: (key) => void memory.delete(key),
}
Object.defineProperty(globalThis, 'localStorage', {
  value: storage,
  configurable: true,
  writable: true,
})

stubBrowser({
  window: globalThis,
  matchMedia: true,
  document: {
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [boardsModule, apiModule, dashboard, types, customModule],
  close,
} = await load(
  [
    '/src/lib/boards/boards.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/boards/dashboard.ts',
    '/src/lib/types.ts',
    '/src/lib/boards/custom-cards.svelte.ts',
    // Not used below, but loaded so the Overview listens for the pages.
    '/src/lib/overview/overview.svelte.ts',
  ],
  { svelte: true },
)
const { boards, carryOver, oldPage, PageCards } = boardsModule
const { api } = apiModule
const { defaultBoard, defaultLayout, INTRODUCED, widget } = dashboard
const { VaultError } = types

const LAYOUT = 'jatayu.overview.layout'
const SEEN = 'jatayu.overview.introduced'

// ── the pure half ────────────────────────────────────────────────────

{
  const read = (key) => memory.get(key) ?? null
  memory.clear()
  check('nothing stored carries nothing', carryOver({}, read), { carry: [], drop: [] })

  const mine = [widget('karma'), widget('todayTasks')]
  memory.set(LAYOUT, JSON.stringify(mine))
  memory.set(SEEN, JSON.stringify(['karma', 7]))
  const old = oldPage('overview', read)
  check(
    'the Overview page is read back',
    old?.cards.map((w) => w.type),
    ['karma', 'todayTasks'],
  )
  check('with the cards it had been shown', old?.introduced, ['karma'])

  // An app's page keeps only the cards that app offers, however it got there.
  memory.set('jatayu.board.mail', JSON.stringify([widget('mailCounts'), widget('healthGlance')]))
  check(
    'an app page is filtered to what the app offers',
    oldPage('mail', read)?.cards.map((w) => w.type),
    ['mailCounts'],
  )
  memory.set('jatayu.board.feed', JSON.stringify([widget('healthGlance')]))
  check('a page with nothing the app offers is nothing', oldPage('feed', read), null)
  memory.set('jatayu.board.health', 'not json')
  check('a page that does not parse is nothing', oldPage('health', read), null)

  const both = carryOver({ overview: { cards: [], introduced: [], updatedAt: 'x' } }, read)
  check('a board the vault has is dropped, not carried', both.drop, ['overview'])
  check(
    'and the others are carried',
    both.carry.map((c) => c.board),
    ['mail'],
  )
  memory.clear()
}

// ── a stub vault ─────────────────────────────────────────────────────

/** What the vault holds, and every save and reset it was sent. */
let vault = {}
let sent = []
let failSaves = false
/** When set, a save waits for `release()` before it answers. */
let hold = null

function deferred() {
  let release
  const promise = new Promise((resolve) => (release = resolve))
  return { promise, release }
}

api.boards = async () => structuredClone(vault)
api.saveBoard = async (board, cards, introduced) => {
  sent.push({ call: 'save', board, types: cards.map((c) => c.type), introduced })
  if (hold) await hold.promise
  if (failSaves) throw new Error('the vault said no')
  const page = {
    cards,
    introduced: introduced ?? vault[board]?.introduced ?? [],
    updatedAt: `t${sent.length}`,
  }
  vault[board] = page
  return structuredClone(page)
}
api.resetBoard = async (board) => {
  sent.push({ call: 'reset', board })
  delete vault[board]
}

/** Start from a clean store, vault and window. */
function fresh(held = {}) {
  boards.clear()
  vault = held
  sent = []
  failSaves = false
  hold = null
  memory.clear()
}
const tick = () => new Promise((resolve) => setTimeout(resolve, 0))

// ── loading ──────────────────────────────────────────────────────────

{
  fresh({ mail: { cards: [widget('mailNoisy')], introduced: [], updatedAt: 'a' } })
  ok('nothing is ready before the pages are read', !boards.ready)
  const cards = new PageCards('mail', () => defaultBoard('mail'))
  check('and nothing is drawn', cards.get(), [])
  await boards.ensure()
  ok('ready once they are', boards.ready)
  check(
    'the vault page is the board',
    cards.get().map((w) => w.type),
    ['mailNoisy'],
  )
  check('a board never arranged has no page', boards.page('feed'), null)
  const feed = new PageCards('feed', () => defaultBoard('feed'))
  check(
    'and follows the default',
    feed.get().map((w) => w.type),
    defaultBoard('feed').map((w) => w.type),
  )
}

// ── carrying an old page over ────────────────────────────────────────

{
  fresh()
  memory.set(LAYOUT, JSON.stringify([widget('karma')]))
  memory.set(SEEN, JSON.stringify(['karma']))
  memory.set('jatayu.board.mail', JSON.stringify([widget('mailCounts')]))
  await boards.ensure()
  // The Overview then tops its old page with the cards it had not been shown,
  // which is a save of its own after these two.
  check(
    'an old page is saved to the vault',
    sent.slice(0, 2).map((s) => [s.board, s.types, s.introduced]),
    [
      ['overview', ['karma'], ['karma']],
      ['mail', ['mailCounts'], undefined],
    ],
  )
  ok('and its keys are forgotten', ![LAYOUT, SEEN, 'jatayu.board.mail'].some((k) => memory.has(k)))
  check(
    'the carried card is on the page, under the newcomers put on top of it',
    boards.page('overview')?.cards.at(-1)?.type,
    'karma',
  )
}

{
  fresh({ overview: { cards: [widget('todayTasks')], introduced: INTRODUCED, updatedAt: 'a' } })
  memory.set(LAYOUT, JSON.stringify([widget('karma')]))
  memory.set(SEEN, JSON.stringify(['karma']))
  await boards.ensure()
  check('nothing is saved over a page the vault has', sent, [])
  ok('and the old keys are dropped', !memory.has(LAYOUT) && !memory.has(SEEN))
  check('the vault page wins', boards.page('overview')?.cards[0]?.type, 'todayTasks')
}

{
  fresh()
  failSaves = true
  memory.set('jatayu.board.feed', JSON.stringify([widget('feedGlance')]))
  await boards.ensure()
  ok('a failed carry keeps the key', memory.has('jatayu.board.feed'))
  check('uses the old page for the session', boards.page('feed')?.cards[0]?.type, 'feedGlance')
  ok('and the window still opens', boards.ready)
  failSaves = false
  // The page this window holds is newer than the vault's nothing: a reload
  // does not take it away.
  await boards.reload()
  check('a reload leaves it', boards.page('feed')?.cards[0]?.type, 'feedGlance')
}

// ── saving: one at a time, the latest after ──────────────────────────

{
  fresh()
  await boards.ensure()
  sent = []
  hold = deferred()
  boards.save('mail', [widget('mailCounts')])
  boards.save('mail', [widget('mailNoisy')])
  boards.save('mail', [widget('mailArrivals'), widget('mailCounts')])
  check(
    'one save is in flight, and only it',
    sent.map((s) => s.types),
    [['mailCounts']],
  )
  check(
    'what is drawn is the latest change already',
    boards.page('mail')?.cards.map((c) => c.type),
    ['mailArrivals', 'mailCounts'],
  )
  const release = hold.release
  hold = null
  release()
  await tick()
  await tick()
  check(
    'then only the latest change is sent',
    sent.map((s) => s.types),
    [['mailCounts'], ['mailArrivals', 'mailCounts']],
  )
  check(
    'and the vault ends on it',
    vault.mail.cards.map((c) => c.type),
    ['mailArrivals', 'mailCounts'],
  )

  // Another board is not held up by this one.
  sent = []
  boards.save('feed', [widget('feedGlance')])
  check(
    'a different board saves on its own',
    sent.map((s) => s.board),
    ['feed'],
  )

  // Going back to the default is a change like any other, and goes in order.
  sent = []
  boards.reset('mail')
  await tick()
  check('a reset is sent', sent, [{ call: 'reset', board: 'mail' }])
  check('and the page is gone', boards.page('mail'), null)
}

// ── reloading ────────────────────────────────────────────────────────

{
  fresh({ mail: { cards: [widget('mailCounts')], introduced: [], updatedAt: 'a' } })
  await boards.ensure()
  const heard = []
  boards.onChange((board, why) => heard.push(`${board}:${why}`))

  hold = deferred()
  boards.save('mail', [widget('mailNoisy')])
  // Meanwhile somebody else arranged both mail and health.
  vault = {
    mail: { cards: [widget('mailArrivals')], introduced: [], updatedAt: 'b' },
    health: { cards: [widget('healthGlance')], introduced: [], updatedAt: 'b' },
  }
  await boards.reload()
  check(
    'a board with a save on its way keeps what it has',
    boards.page('mail')?.cards.map((c) => c.type),
    ['mailNoisy'],
  )
  check('another board follows the vault', boards.page('health')?.cards[0]?.type, 'healthGlance')
  check('and only it is announced', heard, ['health:changed'])

  heard.length = 0
  await boards.reload()
  check('a reload that finds nothing new announces nothing', heard, [])

  // A page arranged elsewhere and put back to the default is gone here too.
  hold.release()
  hold = null
  await tick()
  vault = {}
  await boards.reload()
  check('a page the vault no longer has is dropped', boards.page('health'), null)
  check('and announced', heard, ['health:changed', 'mail:changed'])
}

// ── the Overview's introduced cards ──────────────────────────────────

{
  // An arranged page that predates the newest cards gets them once, at the top.
  fresh({
    overview: { cards: [widget('todayTasks')], introduced: [], updatedAt: 'a' },
  })
  await boards.ensure()
  await tick()
  const mine = sent.filter((s) => s.board === 'overview')
  check('an arranged Overview is topped once', mine.length, 1)
  check('with every card it had not been shown', mine[0]?.introduced, INTRODUCED)
  ok('and the page it had is kept', mine[0]?.types.includes('todayTasks'))

  sent = []
  await boards.reload()
  await tick()
  check('and not again', sent, [])
}

{
  // A page nobody arranged is not a page to top with newcomers.
  fresh({})
  await boards.ensure()
  await tick()
  check('an unarranged Overview is left alone', sent, [])
  const overviewCards = new PageCards('overview', defaultLayout)
  check(
    'and follows the default',
    overviewCards.get().map((w) => w.type),
    defaultLayout().map((w) => w.type),
  )
}

{
  // Arranging a page nobody had arranged says every card has been shown.
  fresh({})
  await boards.ensure()
  boards.save('overview', [widget('karma')], [...INTRODUCED])
  await tick()
  check('its first save carries the introduced list', sent[0]?.introduced, INTRODUCED)
}

// ── nothing before the read, and what a read may not undo ────────────

{
  // A change made to the empty list drawn before the pages are read would put
  // that over the real page.
  fresh({
    overview: {
      cards: [widget('todayTasks'), widget('karma')],
      introduced: [...INTRODUCED],
      updatedAt: 'a',
    },
  })
  boards.save('overview', [widget('brief')])
  boards.reset('mail')
  await tick()
  check('nothing is saved before the pages are read', sent, [])
  await boards.ensure()
  check(
    'and the page is the vault one',
    boards.page('overview')?.cards.map((c) => c.type),
    ['todayTasks', 'karma'],
  )
}

{
  // Two builds open at once: the list of cards shown only grows, so neither
  // saves the other's away in turn.
  fresh({
    overview: {
      cards: [widget('todayTasks')],
      introduced: [...INTRODUCED, 'aCardFromLater'],
      updatedAt: 'a',
    },
  })
  await boards.ensure()
  await tick()
  check('a newer build list of shown cards is not cut back', sent, [])
}

{
  // A card this build does not know stays on the page, where it was.
  const later = { id: 'fromLater:1', type: 'fromLater', size: 'medium', subject: null, days: null }
  fresh({
    mail: {
      cards: [widget('mailNoisy'), later, widget('mailCounts')],
      introduced: [],
      updatedAt: 'a',
    },
  })
  await boards.ensure()
  const cards = new PageCards('mail', () => defaultBoard('mail'))
  check(
    'a card this build does not know is not drawn',
    cards.get().map((w) => w.type),
    ['mailNoisy', 'mailCounts'],
  )
  cards.save(cards.get().filter((w) => w.type !== 'mailCounts'))
  await tick()
  check(
    'and is saved back where it was',
    vault.mail.cards.map((c) => c.type),
    ['mailNoisy', 'fromLater'],
  )
}

{
  // A server older than the pages of cards: each window keeps its own, as before.
  fresh()
  const real = api.boards
  api.boards = async () => {
    throw new VaultError('unknown_command', 'there is no command called boards')
  }
  memory.set('jatayu.board.mail', JSON.stringify([widget('mailCounts')]))
  await boards.ensure()
  ok('a server that keeps no pages still opens the window', boards.ready)
  check('on the page the window kept', boards.page('mail')?.cards[0]?.type, 'mailCounts')
  boards.save('mail', [widget('mailNoisy')])
  check(
    'a change is kept in the window',
    JSON.parse(memory.get('jatayu.board.mail')).map((c) => c.type),
    ['mailNoisy'],
  )
  boards.save('screentime', [widget('screenTop')])
  check(
    "Screen time's page too, though the vault always had it",
    oldPage('screentime', (key) => memory.get(key) ?? null)?.cards.map((c) => c.type),
    ['screenTop'],
  )
  check('and not sent', sent, [])
  api.boards = real
}

{
  // A read that set out before a save is not drawn over it.
  fresh({ mail: { cards: [widget('mailCounts')], introduced: [], updatedAt: 'a' } })
  await boards.ensure()
  const real = api.boards
  const reading = deferred()
  const before = structuredClone(vault)
  api.boards = async () => {
    await reading.promise
    return before
  }
  const reloaded = boards.reload()
  boards.save('mail', [widget('mailNoisy')])
  await tick()
  await tick()
  reading.release()
  await reloaded
  check(
    'a save made while a read was out stands',
    boards.page('mail')?.cards.map((c) => c.type),
    ['mailNoisy'],
  )
  api.boards = real
}

{
  // A first read that fails is tried again, as live does when the stream
  // comes back.
  fresh({ mail: { cards: [widget('mailNoisy')], introduced: [], updatedAt: 'a' } })
  const real = api.boards
  let calls = 0
  api.boards = async () => {
    calls += 1
    if (calls === 1) throw new Error('offline')
    return structuredClone(vault)
  }
  await boards.ensure()
  ok('a failed first read is not ready', !boards.ready)
  await boards.reload()
  await tick()
  await tick()
  ok('a reload reads again', boards.ready)
  check('and draws the page', boards.page('mail')?.cards[0]?.type, 'mailNoisy')
  api.boards = real
}

{
  // A change heard while the first read is on its way is read once it is in.
  fresh({ mail: { cards: [widget('mailNoisy')], introduced: [], updatedAt: 'a' } })
  const real = api.boards
  const reading = deferred()
  const first = structuredClone(vault)
  api.boards = async () => {
    await reading.promise
    return first
  }
  const loading = boards.ensure()
  await boards.reload()
  api.boards = real
  vault = { mail: { cards: [widget('mailArrivals')], introduced: [], updatedAt: 'b' } }
  reading.release()
  await loading
  await tick()
  await tick()
  check(
    'a change heard during the first read is read after it',
    boards.page('mail')?.cards[0]?.type,
    'mailArrivals',
  )
}

{
  // A save from before a lock sends nothing queued after the unlock.
  fresh({ mail: { cards: [widget('mailCounts')], introduced: [], updatedAt: 'a' } })
  await boards.ensure()
  const before = deferred()
  hold = before
  boards.save('mail', [widget('mailNoisy')])
  boards.clear()
  const after = deferred()
  hold = after
  await boards.ensure()
  boards.save('mail', [widget('mailArrivals')])
  boards.save('mail', [widget('mailCounts')])
  before.release()
  await tick()
  await tick()
  const saves = () => sent.filter((s) => s.call === 'save').map((s) => s.types[0])
  check('the save from before the lock stops there', saves(), ['mailNoisy', 'mailArrivals'])
  hold = null
  after.release()
  await tick()
  await tick()
  await tick()
  check('and the change after the unlock goes once the one before it is in', saves(), [
    'mailNoisy',
    'mailArrivals',
    'mailCounts',
  ])
}

{
  // A page carried from before that the vault never took gives way once the
  // vault has a page of its own.
  fresh()
  failSaves = true
  memory.set('jatayu.board.feed', JSON.stringify([widget('feedGlance')]))
  await boards.ensure()
  failSaves = false
  vault = { feed: { cards: [widget('feedBacklog')], introduced: [], updatedAt: 'b' } }
  await boards.reload()
  check(
    'the vault page wins over a carry that failed',
    boards.page('feed')?.cards[0]?.type,
    'feedBacklog',
  )
  ok('and the old key goes', !memory.has('jatayu.board.feed'))
}

// ── the custom cards on them ─────────────────────────────────────────

{
  const { customCards, putBack } = customModule
  const drawn = (id) => ({ card: { id, name: id, html: '', heading: false } })
  const names = () => customCards.cards.map((c) => c.card.id)
  const saves = (id) => (api.saveCustomCard = async () => drawn(id))
  const draft = { id: null, name: 'new', html: '', heading: false }

  // A list that did not come is not a list of one.
  customCards.clear()
  let vault = ['a', 'b']
  let down = true
  api.customCards = async () => {
    if (down) throw new VaultError('offline', 'no')
    return vault.map(drawn)
  }
  await customCards.ensure()
  check('a first read that fails is said', [customCards.ready, customCards.failed], [false, true])
  saves('new')
  await customCards.save(draft)
  ok('a save does not make a list of one card', !customCards.ready && customCards.failed)
  down = false
  vault = ['a', 'b', 'new']
  await customCards.save(draft)
  check('and reads the rest once it can', names(), ['a', 'b', 'new'])

  // A read on its way when a save lands was asked before it.
  let answer
  const slow = new Promise((resolve) => (answer = resolve))
  let reads = 0
  api.customCards = () => {
    reads += 1
    return reads === 1 ? slow : Promise.resolve(['a', 'b', 'new', 'theirs', 'mine'].map(drawn))
  }
  const reading = customCards.reload()
  saves('mine')
  await customCards.save(draft)
  answer(['a', 'b', 'new', 'theirs'].map(drawn))
  await reading
  check('it is asked again, and nothing is lost', names(), ['a', 'b', 'new', 'theirs', 'mine'])

  // A change that arrives while the first read is on its way is read after it.
  customCards.clear()
  reads = 0
  let first
  api.customCards = () => {
    reads += 1
    return reads === 1
      ? new Promise((resolve) => (first = resolve))
      : Promise.resolve(['a', 'theirs'].map(drawn))
  }
  const opening = customCards.ensure()
  const told = customCards.reload()
  first(['a'].map(drawn))
  await Promise.all([opening, told])
  check('a change during the first read is not missed', names(), ['a', 'theirs'])

  // A page can name a card before the list has it: it is looked for before it
  // is said to be gone.
  api.customCards = async () => ['a', 'theirs', 'late'].map(drawn)
  ok('missing is not gone', !customCards.gone('late'))
  await customCards.look('late')
  ok('it was only late', customCards.get('late') && !customCards.gone('late'))
  await Promise.all([customCards.look('never'), customCards.look('nor this')])
  ok('gone is gone', customCards.gone('never') && customCards.gone('nor this'))
  ok('and so is a card that names nothing', customCards.gone(null))

  // Undo puts back the card and leaves what was arranged since.
  const at = (id, subject = null) => ({ id, type: subject ? 'custom' : id, subject })
  const was = [at('x', 'card'), at('brief'), at('y', 'card'), at('karma'), at('z', 'card')]
  check(
    'each goes after the card it came after',
    putBack(was, [at('karma'), at('added'), at('brief')], 'card').map((c) => c.id),
    ['x', 'karma', 'z', 'added', 'brief', 'y'],
  )
  check('and only once', putBack(was, was, 'card'), was)
}

await close()
finish('boards')
process.exit(process.exitCode ?? 0)

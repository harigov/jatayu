// Behaviour checks for the phone's own player, as the page sees it:
// `audio/native.ts` and what `player.svelte.ts` does with a player that runs
// itself.
//
// What is pinned: that orders reach the shell one at a time and in the order
// made; that the states it sends become what the store expects, and no
// progress is reported from the page; that a track it moves on to is taken up
// without being loaded; that an end slept through starts nothing; that a file
// it cannot play is played by the page, from the same place; that the sleep
// timer is handed over and not run here; and what it is told comes next, with
// autoplay on and off.
//
// The shell is a stand-in given to the player, which keeps the orders and says
// what it is told to say; the media element is as in `player-store.test.mjs`.

import { load, makeCheck, stubBrowser } from './harness.mjs'

const stored = new Map()
const localStorage = {
  getItem: (key) => stored.get(key) ?? null,
  setItem: (key, value) => stored.set(key, String(value)),
  removeItem: (key) => stored.delete(key),
}

stubBrowser({
  window: globalThis,
  localStorage,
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
  modules: [playerModule, stateModule, upnextModule, sleepModule, apiModule, native, choose],
  close,
} = await load(
  [
    '/src/lib/player/player.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/feed/upnext.svelte.ts',
    '/src/lib/player/sleep.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/audio/native.ts',
    '/src/lib/audio/choose.ts',
  ],
  { svelte: true },
)
const { player } = playerModule
const { app } = stateModule
const { upnext, refKey } = upnextModule
const { sleep } = sleepModule
const { api } = apiModule

const { check, ok, finish } = makeCheck()

const reports = []
const record = api.recordProgress
api.recordProgress = async (progress) => {
  reports.push(structuredClone(progress))
  return record(progress)
}
const drain = () => new Promise((resolve) => setTimeout(resolve, 50))

/** A media element, as far as the player reaches into one. */
function fakeMedia() {
  const handlers = new Map()
  return {
    currentTime: 0,
    duration: Number.NaN,
    paused: true,
    ended: false,
    seeking: false,
    error: null,
    volume: 1,
    muted: false,
    playbackRate: 1,
    defaultPlaybackRate: 1,
    preload: 'auto',
    src: '',
    plays: 0,
    addEventListener(name, fn) {
      if (!handlers.has(name)) handlers.set(name, [])
      handlers.get(name).push(fn)
    },
    removeEventListener(name, fn) {
      handlers.set(
        name,
        (handlers.get(name) ?? []).filter((f) => f !== fn),
      )
    },
    emit(name) {
      for (const fn of handlers.get(name) ?? []) fn()
    },
    play() {
      this.plays += 1
      this.paused = false
      this.emit('play')
      this.emit('playing')
      return Promise.resolve()
    },
    pause() {
      if (this.paused) return
      this.paused = true
      this.emit('pause')
    },
    getAttribute(name) {
      return name === 'src' ? this.src || null : null
    },
    removeAttribute(name) {
      if (name === 'src') this.src = ''
    },
    load() {},
  }
}

/** The shell: the orders it was sent, and a way to say a state. */
const orders = []
let say = () => {}
let now = null
let running = 0
let overlapped = false
const bridge = {
  async order(sent) {
    if (running > 0) overlapped = true
    running += 1
    await new Promise((resolve) => setTimeout(resolve, 1))
    orders.push(...JSON.parse(JSON.stringify(sent)))
    running -= 1
  },
  async snapshot() {
    return now
  },
  listen(state) {
    say = (s) => {
      now = s
      state(s)
    }
    return () => {}
  },
}

const state = (track, over = {}) => ({
  track,
  positionMs: 0,
  durationMs: 494_000,
  playing: true,
  buffering: false,
  endedAt: null,
  slept: false,
  failure: null,
  sleepAtMs: null,
  sleepAtEnd: false,
  skipped: null,
  ...over,
})
const sentOf = (kind) => orders.filter((o) => o.do === kind)
const loadedTrack = () => sentOf('load').at(-1).track

await app.start()
await upnext.loadSettings()
await upnext.load()

const el = fakeMedia()
player.attach(el, choose.choosePlayers(el, new native.NativeAudioPlayer(bridge)))

const recording = {
  what: { type: 'file', id: 'file-ep-st-17' },
  fileId: 'file-ep-st-17',
  kind: 'audio',
  title: 'A recording',
  source: 'Files',
  startMs: 30_000,
  durationMs: 494_000,
}

// ── orders, and what the states become ───────────────────────────────────

await player.play(recording)
ok('a phone plays it natively, not in the element', player.runsItself && el.plays === 0)
ok('shown as playing while it waits for the first sound', player.playing && player.buffering)
player.seek(60_000)
player.pause()
player.resume()
await drain()
check(
  'orders, in the order made',
  orders.map((o) => o.do),
  ['load', 'sleep', 'seek', 'pause', 'play'],
)
ok('one at a time', !overlapped)
check(
  'from where it was asked',
  [loadedTrack().startMs, loadedTrack().fileId],
  [30_000, 'file-ep-st-17'],
)

const first = loadedTrack()
say(state(first, { positionMs: 60_000 }))
ok('playing', player.playing && !player.buffering)
// The clock goes on from what was said, so a millisecond or two may have gone.
ok('where it says', player.positionMs >= 60_000 && player.positionMs < 60_500)
check('and how long it is', player.durationMs, 494_000)
say(state(first, { positionMs: 61_000, playing: false }))
ok('paused by the system', !player.playing)
say(state(first, { positionMs: 61_000 }))
ok('and played again by it', player.playing)
await app.flushAll()
check('the page reports nothing: the phone does', reports.length, 0)

// ── written down before it is needed ─────────────────────────────────────

check('a flush reaches the phone', orders.at(-1).do, 'flush')

// ── the sleep timer is the phone's ───────────────────────────────────────

sleep.set(15)
await drain()
const timer = sentOf('sleep').at(-1)
check('the timer is handed over', [timer.atMs, timer.atEnd], [sleep.endsAt, false])
say(state(first, { positionMs: 62_000, sleepAtMs: timer.atMs }))
const pauses = sentOf('pause').length
say(state(first, { positionMs: 63_000, playing: false }))
await drain()
ok('it stopped the sound, and the page forgets it', !sleep.on && !player.playing)
check('without pausing it from here', sentOf('pause').length, pauses)

// ── what comes next ──────────────────────────────────────────────────────

/** Up Next's files with sound, from the top, as far as the first of another kind. */
function playable() {
  const keys = []
  for (const item of upnext.items) {
    if (!item.play && item.story?.media) continue
    if (item.play?.kind !== 'audio' || keys.length === 10) break
    keys.push(refKey(item.entry.what))
  }
  return keys
}

await player.replan()
await drain()
const planned = sentOf('next').at(-1).tracks
const expected = playable()
if (expected.length > 0) {
  check(
    'Up Next, in order',
    planned.map((t) => refKey(t.what)),
    expected,
  )
}
ok('something is to come', planned.length > 0)

const on = upnext.settings
upnext.settings = { ...on, autoplay: false }
await player.replan()
await drain()
check('autoplay off: nothing', sentOf('next').at(-1).tracks, [])
upnext.settings = on
await player.replan()
await drain()

const show = planned.find((t) => t.what.type === 'story')
if (show) {
  const story = api.story
  const ads = [{ startMs: 5_000, endMs: 9_000, sponsor: 'Somebody' }]
  api.story = async (id) => ({ ...(await story(id)), topics: { topics: [], ads } })
  const skipsOf = () => {
    const track = sentOf('next')
      .at(-1)
      .tracks.find((t) => refKey(t.what) === refKey(show.what))
    return track.skips
  }
  upnext.settings = { ...on, skipAds: true, topics: true }
  await player.replan()
  await drain()
  check('with the ads to step over', skipsOf(), [{ startMs: 5_000, endMs: 9_000 }])
  upnext.settings = { ...on, skipAds: false }
  await player.replan()
  await drain()
  check('and none with the setting off', skipsOf(), [])
  api.story = story
  upnext.settings = on
  await player.replan()
  await drain()
}

// ── moved on by itself ───────────────────────────────────────────────────

const [next] = sentOf('next').at(-1).tracks
const loads = sentOf('load').length
player.expanded = true
say(state(next, { positionMs: 1_000 }))
await drain()
ok('the next one is what is loaded', player.isCurrent(next.what) && player.playing)
ok('the panel stays', player.expanded)
check('and nothing was loaded for it', sentOf('load').length, loads)
say(state(first, { positionMs: 63_000 }))
ok('a late word on the one before is not heeded', player.isCurrent(next.what))

// ── an end slept through ─────────────────────────────────────────────────

say(state(next, { positionMs: 494_000, playing: false, endedAt: Date.now() - 60_000 }))
await drain()
ok('nothing starts an hour later', player.isCurrent(next.what) && !player.playing)
check('nothing was loaded', sentOf('load').length, loads)
check('and nothing reported from here', reports.length, 0)

// ── a file the phone cannot play ─────────────────────────────────────────

await player.play(recording)
await drain()
const failing = loadedTrack()
say(state(failing, { positionMs: 45_000, buffering: true }))
const failure = { reason: 'unsupported', message: 'no' }
say(state(failing, { positionMs: 45_000, playing: false, failure }))
await drain()
ok('the page plays it instead', !player.runsItself && el.src !== '' && el.plays === 1)
el.emit('loadedmetadata')
check('from the same place', el.currentTime, 45)
ok('and the phone let go of it', orders.at(-1).do === 'unload')
const natively = sentOf('load').length
player.stop()
await player.play(recording)
await drain()
ok('and does so again without trying', !player.runsItself)
check('nothing more asked of the phone’s player', sentOf('load').length, natively)

// ── found playing after a reload ─────────────────────────────────────────

player.stop()
await drain()
const until = Date.now() + 600_000
now = state(
  { ...first, key: 'before', fileId: 'file-kept' },
  { positionMs: 9_000, sleepAtMs: until },
)
const phone = new native.NativeAudioPlayer(bridge)
player.attach(el, choose.choosePlayers(el, phone))
const before = sentOf('load').length
await player.restore()
ok('it is taken up as it plays', player.runsItself && player.playing)
check('without being loaded again', sentOf('load').length, before)
check('with the timer it had', sleep.endsAt, until)
await drain()
check('and the volume this page shows', sentOf('volume').at(-1).volume, player.volume)

upnext.settings = { ...on, skipForwardS: 60 }
phone.plan({ skipLengths: upnext.skipLengths })
await drain()
check('the skip buttons follow the setting', sentOf('skipLengths').at(-1).forwardMs, 60_000)
upnext.settings = on

// ── the vault left behind ────────────────────────────────────────────────

player.detach()
await drain()
ok('the sound stops with it', orders.at(-1).do === 'unload' && player.current === null)

app.lock()
finish('native-player')
await close()
process.exit(process.exitCode ?? 0)

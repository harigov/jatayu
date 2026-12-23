// The phone app's own player, as an `AudioPlayer`, through the shell
// (`crates/jatayu-app/src/phone/player`, `docs/plans/native-player.md`).
//
// It runs itself: the page says what it wants (`PageOrder`) and is told the
// whole state each time (`Snapshot`), since it may have been asleep for any
// number of them. What the store expects to hear is worked out here, by
// comparing each state with the last.

import { shellInvoke } from '../api'
import { errorMessage } from '../state.svelte'
import type { Consumption, ContentRef, FileId, Span } from '../types'
import type {
  Adopted,
  AudioEvents,
  AudioFailure,
  AudioPlan,
  AudioPlayer,
  AudioTrack,
  LoadOptions,
  SkipLengths,
} from './player'

/** An end older than this was slept through, and must not start anything. */
const ENDED_FRESH_MS = 10_000
/** How near a state's position must be to a seek's target to be of after it. */
const AGREES_MS = 3_000
/** How long a seek or a pause is believed over states that say otherwise. */
const HOLD_MS = 5_000

/** A track as the shell has it (`deck.rs`, `Track`). */
export interface ShellTrack {
  key: string
  what: ContentRef
  fileId: FileId
  title: string
  source: string
  artwork?: string | null
  startMs: number
  durationMs?: number | null
  speed: number
  fromQueue: boolean
  skips?: Span[]
}

export type PageOrder =
  | {
      do: 'load'
      track: ShellTrack
      play: boolean
      volume: number
      skipBackMs: number
      skipForwardMs: number
    }
  | { do: 'play' }
  | { do: 'pause' }
  | { do: 'seek'; ms: number }
  | { do: 'jumpOver'; span: Span }
  | { do: 'speed'; speed: number }
  | { do: 'volume'; volume: number }
  | { do: 'next'; tracks: ShellTrack[] }
  | { do: 'skips'; key: string; spans: Span[] }
  | { do: 'sleep'; atMs: number | null; atEnd: boolean }
  | { do: 'skipLengths'; backMs: number; forwardMs: number }
  | { do: 'finish' }
  | { do: 'flush' }
  | { do: 'unload' }

export interface Snapshot {
  track: ShellTrack | null
  positionMs: number
  durationMs: number | null
  playing: boolean
  buffering: boolean
  endedAt: number | null
  slept: boolean
  failure: { reason: 'read' | 'unsupported' | 'other'; message: string } | null
  sleepAtMs: number | null
  sleepAtEnd: boolean
  skipped: Span | null
}

/** The way to the shell. A test has one of its own. */
export interface NativeBridge {
  order(orders: PageOrder[]): Promise<unknown>
  snapshot(): Promise<Snapshot>
  /** Hear its states, and the records its reports were answered with. */
  listen(state: (s: Snapshot) => void, progress: (record: Consumption) => void): () => void
}

export function shellBridge(): NativeBridge {
  return {
    order: (orders) => shellInvoke('player_order', { orders }),
    snapshot: () => shellInvoke<Snapshot>('player_snapshot'),
    listen(state, progress) {
      const offs = import('@tauri-apps/api/event')
        .then(({ listen }) =>
          Promise.all([
            listen<Snapshot>('phone-player', (e) => state(e.payload)),
            listen<Consumption>('phone-player-progress', (e) => progress(e.payload)),
          ]),
        )
        .catch(() => [])
      return () => void offs.then((all) => all.forEach((off) => off()))
    },
  }
}

export interface NativeOptions {
  /** How far the system's skip buttons go. */
  skips?: () => SkipLengths
  /** A report the shell sent was answered with this record. */
  progress?: (record: Consumption) => void
}

function shellTrack(track: AudioTrack): ShellTrack {
  return {
    key: track.key,
    what: track.what,
    fileId: track.fileId,
    title: track.title,
    source: track.source,
    artwork: track.artwork,
    startMs: Math.max(0, Math.round(track.startMs)),
    durationMs: track.durationMs === null ? null : Math.round(track.durationMs),
    speed: track.speed,
    fromQueue: track.fromQueue,
    skips: track.skips ?? [],
  }
}

/** Only audio is played this way. */
function audioTrack(track: ShellTrack): AudioTrack {
  return {
    ...track,
    kind: 'audio',
    artwork: track.artwork ?? null,
    durationMs: track.durationMs ?? null,
  }
}

export class NativeAudioPlayer implements AudioPlayer {
  readonly runsItself = true

  #bridge: NativeBridge
  #options: NativeOptions
  #events: AudioEvents | null = null
  /** What is loaded, as far as this page knows. */
  #track: AudioTrack | null = null
  /** Which load is the newest: an answer asked for before it is not heeded. */
  #generation = 0
  /** A state has named what is loaded, so what was said before it is past. */
  #confirmed = false
  /** Keys that were loaded and are not now. A state naming one is an old one. */
  #retired = new Set<string>()
  /** Keys handed over as next since the load: what it may move on to unseen. */
  #planned = new Set<string>()
  /** Orders on their way, one behind another: commands run side by side. */
  #sent: Promise<void> = Promise.resolve()

  #playing = false
  #buffering = false
  /** `started` was said, and no pause since. */
  #sounding = false
  #positionMs = 0
  /** When it was at `#positionMs`. */
  #positionAt = 0
  #durationMs = 0
  #speed = 1
  #volume = 1
  #muted = false
  #ended = false
  /** The end already heard of. */
  #endedAt: number | null = null
  #failure: AudioFailure | null = null
  #slept = false
  /** The sleep timer's instant as last handed over. */
  #sleepAt: number | null = null
  /** A state has shown it, so that its going is the timer's work. */
  #sleepSeen = false
  #skipped: Span | null = null
  /** A seek no state has caught up with yet. */
  #soughtUntil: number | null = null
  #pausedUntil: number | null = null

  constructor(bridge: NativeBridge, options: NativeOptions = {}) {
    this.#bridge = bridge
    this.#options = options
  }

  listen(events: AudioEvents): () => void {
    this.#events = events
    const off = this.#bridge.listen(
      (state) => this.#apply(state),
      (record) => this.#options.progress?.(record),
    )
    // States said while the page slept are lost: ask for the newest.
    const shown = () => {
      if (document.visibilityState === 'visible') void this.#ask()
    }
    const page = typeof document === 'undefined' ? null : document
    page?.addEventListener('visibilitychange', shown)
    return () => {
      off()
      page?.removeEventListener?.('visibilitychange', shown)
      this.#events = null
    }
  }

  load(track: AudioTrack, options: LoadOptions): Promise<void> {
    this.#reset(track)
    this.#playing = options.play
    this.#buffering = options.play
    const generation = this.#generation
    const skips = this.#options.skips?.() ?? { backMs: 15_000, forwardMs: 30_000 }
    return this.#send({
      do: 'load',
      track: shellTrack(track),
      play: options.play,
      volume: this.#effectiveVolume(),
      skipBackMs: skips.backMs,
      skipForwardMs: skips.forwardMs,
    }).then(() => {
      // Taken up: it is meant to be playing, sound or not yet.
      if (generation === this.#generation && this.#playing) {
        this.#events?.buffering(this.#buffering)
      }
    })
  }

  play(): void {
    if (!this.#track) return
    this.#pausedUntil = null
    this.#playing = true
    void this.#send({ do: 'play' })
  }

  pause(): void {
    if (!this.#track) return
    void this.#send({ do: 'pause' })
    if (!this.#playing) return
    this.#pausedUntil = Date.now() + HOLD_MS
    this.#hold(this.positionMs)
    this.#playing = false
    this.#buffering = false
    this.#sounding = false
    this.#events?.paused()
  }

  seek(ms: number): void {
    if (!this.#track) return
    const to = Math.max(0, Math.round(ms))
    this.#moved(to)
    void this.#send({ do: 'seek', ms: to })
  }

  jumpOver(span: Span): void {
    if (!this.#track) return
    this.#moved(span.endMs)
    void this.#send({ do: 'jumpOver', span: { startMs: span.startMs, endMs: span.endMs } })
  }

  setSpeed(speed: number): void {
    this.#hold(this.positionMs)
    this.#speed = speed
    if (this.#track) void this.#send({ do: 'speed', speed })
  }

  setVolume(volume: number): void {
    this.#volume = volume
    this.#sendVolume()
  }

  setMuted(muted: boolean): void {
    this.#muted = muted
    this.#sendVolume()
  }

  unload(): void {
    if (!this.#track) return
    this.#reset(null)
    void this.#send({ do: 'unload' })
  }

  finish(): Promise<void> {
    return this.#track ? this.#send({ do: 'finish' }) : Promise.resolve()
  }

  flush(): Promise<void> {
    return this.#track ? this.#send({ do: 'flush' }) : Promise.resolve()
  }

  plan(plan: AudioPlan): void {
    if (plan.next) {
      for (const track of plan.next) this.#planned.add(track.key)
      void this.#send({ do: 'next', tracks: plan.next.map(shellTrack) })
    }
    if (plan.skips && this.#track) {
      void this.#send({ do: 'skips', key: this.#track.key, spans: plan.skips })
    }
    if (plan.skipLengths && this.#track) {
      void this.#send({ do: 'skipLengths', ...plan.skipLengths })
    }
    if (plan.sleep) {
      this.#sleepAt = plan.sleep.at
      this.#sleepSeen = false
      void this.#send({ do: 'sleep', atMs: plan.sleep.at, atEnd: plan.sleep.atEnd })
    }
  }

  async adopt(): Promise<Adopted | null> {
    if (this.#track) return null
    const generation = this.#generation
    let state: Snapshot
    try {
      state = await this.#bridge.snapshot()
    } catch {
      return null
    }
    if (generation !== this.#generation || this.#track) return null
    if (!state.track || state.failure) return null
    const track = audioTrack(state.track)
    this.#reset(track)
    this.#confirmed = true
    this.#take(state)
    this.#sounding = state.playing && !state.buffering
    this.#durationMs = state.durationMs ?? track.durationMs ?? 0
    this.#endedAt = state.endedAt
    this.#slept = state.slept
    this.#sleepAt = state.sleepAtMs
    this.#sleepSeen = state.sleepAtMs !== null
    this.#skipped = state.skipped
    // The page that turned it down is gone, and this one shows its own volume.
    this.#sendVolume()
    return { track, sleep: { at: state.sleepAtMs, atEnd: state.sleepAtEnd } }
  }

  get loaded(): boolean {
    return this.#track !== null
  }

  get positionMs(): number {
    if (!this.#sounding) return this.#positionMs
    const at = this.#positionMs + Math.round((Date.now() - this.#positionAt) * this.#speed)
    return this.#durationMs > 0 ? Math.min(at, this.#durationMs) : at
  }

  get durationMs(): number {
    return this.#durationMs
  }

  get paused(): boolean {
    return !this.#playing
  }

  get ended(): boolean {
    return this.#ended
  }

  get seeking(): boolean {
    return false
  }

  get speed(): number {
    return this.#speed
  }

  get failure(): AudioFailure | null {
    return this.#failure
  }

  // The system is told where it is, and offered its buttons, natively.
  showPosition(): void {}
  offerSkipAd(): void {}

  /** Forget what was known of what was loaded, and take up `track`. */
  #reset(track: AudioTrack | null): void {
    if (this.#track) this.#retired.add(this.#track.key)
    this.#generation += 1
    this.#track = track
    this.#confirmed = false
    this.#planned.clear()
    this.#playing = false
    this.#buffering = false
    this.#sounding = false
    this.#positionMs = track?.startMs ?? 0
    this.#positionAt = Date.now()
    this.#durationMs = track?.durationMs ?? 0
    this.#speed = track?.speed ?? this.#speed
    this.#ended = false
    this.#endedAt = null
    this.#failure = null
    this.#slept = false
    this.#skipped = null
    this.#soughtUntil = null
    this.#pausedUntil = null
  }

  #hold(ms: number): void {
    this.#positionMs = ms
    this.#positionAt = Date.now()
  }

  /** Asked to go to `ms`: said to be there until a state agrees. */
  #moved(ms: number): void {
    this.#hold(ms)
    this.#soughtUntil = Date.now() + HOLD_MS
    this.#ended = false
  }

  /** Where `state` says it is and what it is doing, but for what it has not caught up with. */
  #take(state: Snapshot): void {
    const now = Date.now()
    if (this.#soughtUntil !== null) {
      if (now >= this.#soughtUntil || Math.abs(state.positionMs - this.positionMs) <= AGREES_MS) {
        this.#soughtUntil = null
      }
    }
    if (this.#soughtUntil === null) this.#hold(state.positionMs)
    if (!state.playing || (this.#pausedUntil !== null && now >= this.#pausedUntil)) {
      this.#pausedUntil = null
    }
    this.#playing = state.playing && this.#pausedUntil === null
    this.#buffering = this.#playing && state.buffering
    this.#ended = state.endedAt !== null && this.#soughtUntil === null
  }

  #apply(state: Snapshot): void {
    const events = this.#events
    const loaded = this.#track
    if (!events || !loaded) return
    if (!state.track) {
      if (!this.#confirmed || !this.#playing) return
      this.#hold(this.positionMs)
      this.#playing = false
      this.#sounding = false
      events.paused()
      return
    }
    if (state.track.key !== loaded.key) {
      const key = state.track.key
      if (this.#retired.has(key) || !(this.#confirmed || this.#planned.has(key))) return
      const planned = new Set(this.#planned)
      planned.delete(key)
      const track = audioTrack(state.track)
      this.#reset(track)
      this.#planned = planned
      this.#confirmed = true
      // As much as the store reads as it takes it up.
      this.#hold(state.positionMs)
      this.#playing = state.playing
      this.#durationMs = state.durationMs ?? track.durationMs ?? 0
      events.movedOn(track)
    }
    this.#confirmed = true

    // The sleep timer, ahead of the end: an end it waited for starts nothing.
    const sleptNow = state.slept && !this.#slept
    this.#slept = state.slept
    const timerGone = this.#sleepSeen && this.#sleepAt !== null && state.sleepAtMs === null
    if (this.#sleepAt !== null && state.sleepAtMs === this.#sleepAt) this.#sleepSeen = true
    if (timerGone) {
      this.#sleepAt = null
      this.#sleepSeen = false
    }

    if (state.failure) {
      if (this.#failure) return
      this.#failure = { reason: state.failure.reason, message: state.failure.message }
      this.#playing = false
      this.#buffering = false
      this.#sounding = false
      events.failed(this.#failure)
      return
    }
    this.#failure = null

    const wasPlaying = this.#playing
    const wasBuffering = this.#buffering
    const wasSounding = this.#sounding
    const duration = state.durationMs ?? this.#durationMs
    const measured = duration !== this.#durationMs
    this.#durationMs = duration
    this.#take(state)
    this.#sounding = this.#playing && !this.#buffering
    const endedNow = state.endedAt !== null && state.endedAt !== this.#endedAt
    this.#endedAt = state.endedAt
    const skipped = state.skipped
    const steppedOver =
      skipped !== null &&
      (skipped.startMs !== this.#skipped?.startMs || skipped.endMs !== this.#skipped?.endMs)
    this.#skipped = skipped

    if (measured) events.measured()
    if (this.#buffering !== wasBuffering) events.buffering(this.#buffering)
    if (this.#sounding && !wasSounding) events.started()
    if (!this.#playing && wasPlaying) events.paused()
    events.tick()
    if (steppedOver) events.steppedOver(skipped)
    if (sleptNow || timerGone) events.slept()
    else if (endedNow && !state.slept && Date.now() - state.endedAt! <= ENDED_FRESH_MS) {
      events.ended()
    }
  }

  async #ask(): Promise<void> {
    const generation = this.#generation
    await this.#sent
    let state: Snapshot
    try {
      state = await this.#bridge.snapshot()
    } catch {
      return
    }
    if (generation === this.#generation) this.#apply(state)
  }

  /** Send `order` after the ones before it. A refusal is said as a failure. */
  #send(order: PageOrder): Promise<void> {
    const generation = this.#generation
    this.#sent = this.#sent
      .then(() => this.#bridge.order([order]))
      .then(
        () => {},
        (e: unknown) => {
          if (generation !== this.#generation || !this.#track) return
          this.#failure = { reason: 'other', message: errorMessage(e) }
          this.#playing = false
          this.#sounding = false
          this.#events?.failed(this.#failure)
        },
      )
    return this.#sent
  }

  #effectiveVolume(): number {
    return this.#muted ? 0 : this.#volume
  }

  #sendVolume(): void {
    if (this.#track) void this.#send({ do: 'volume', volume: this.#effectiveVolume() })
  }
}

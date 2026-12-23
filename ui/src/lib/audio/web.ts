// The page's media element and `navigator.mediaSession`, as an `AudioPlayer`:
// the desktop, web access, and every film. It only makes sound; the store
// does the rest from what it says (`player.ts`).

import { playUrl } from '../api'
import { isIOS } from '../platform'
import { errorMessage } from '../state.svelte'
import type { Span } from '../types'
import type { AudioEvents, AudioFailure, AudioPlayer, AudioTrack, LoadOptions } from './player'

/** How near a seek's target a `seeking` must be to be that seek's own. */
const OWN_SEEK_MS = 500

/** What the element says went wrong, in words. */
function mediaFailure(error: MediaError | null): AudioFailure {
  switch (error?.code) {
    case 1:
      return { reason: 'stopped', message: 'Playback was stopped.' }
    case 2:
      return { reason: 'read', message: 'The file could not be read.' }
    case 3:
      return {
        reason: 'damaged',
        message: 'The file is damaged, or is not something this window can decode.',
      }
    case 4:
      return { reason: 'unsupported', message: 'This is not a kind of file this window can play.' }
    default:
      return { reason: 'other', message: 'This could not be played.' }
  }
}

function mediaSession(): MediaSession | null {
  return typeof navigator !== 'undefined' && 'mediaSession' in navigator
    ? navigator.mediaSession
    : null
}

function setAction(action: MediaSessionAction, handler: MediaSessionActionHandler | null): void {
  try {
    mediaSession()?.setActionHandler(action, handler)
  } catch {
    // An action this webview does not know.
  }
}

function setSessionState(state: MediaSessionPlaybackState): void {
  const session = mediaSession()
  if (session) session.playbackState = state
}

/** What the lock screen and the keyboard's media keys show. */
function describe(track: AudioTrack): void {
  const session = mediaSession()
  if (!session || typeof MediaMetadata === 'undefined') return
  try {
    session.metadata = new MediaMetadata({
      title: track.title,
      artist: track.source,
      artwork: track.artwork ? [{ src: track.artwork }] : [],
    })
  } catch {
    // A picture the system will not take is not a reason not to play.
  }
}

export class WebAudioPlayer implements AudioPlayer {
  readonly runsItself = false

  #el: HTMLMediaElement
  #events: AudioEvents | null = null
  #track: AudioTrack | null = null
  /** Where to jump once the file's length is known: set before it is. */
  #pendingStart: number | null = null
  /** Which load is the newest, so an older one's refusal is not said. */
  #run = 0
  /** The store's idea of whether it waits for data, to be said again at a play. */
  #buffering = false
  /** Where the last seek was to, so that its own `seeking` is not passed on. */
  #sought: number | null = null
  /** Where the clock last said it was. */
  #said = 0

  constructor(element: HTMLMediaElement) {
    this.#el = element
  }

  listen(events: AudioEvents): () => void {
    this.#events = events
    const element = this.#el
    const on: [string, () => void][] = [
      // Not loaded far enough to have taken its start: the element's clock is
      // not where it is yet.
      [
        'timeupdate',
        () => {
          if (this.#pendingStart !== null) return
          this.#said = this.positionMs
          events.tick()
        },
      ],
      ['durationchange', () => events.measured()],
      ['loadedmetadata', () => this.#loaded()],
      ['play', () => events.buffering(this.#buffering)],
      ['playing', () => this.#started()],
      [
        'pause',
        () => {
          setSessionState('paused')
          events.paused()
        },
      ],
      ['waiting', () => this.#wait(true)],
      ['canplay', () => this.#wait(false)],
      [
        'seeking',
        () => {
          const own = this.#sought
          if (own !== null && Math.abs(element.currentTime * 1000 - own) < OWN_SEEK_MS) return
          events.seeking(this.#said)
        },
      ],
      [
        'seeked',
        () => {
          this.#sought = null
          this.#said = this.positionMs
          events.seeked()
        },
      ],
      [
        'ended',
        () => {
          setSessionState('paused')
          events.ended()
        },
      ],
      [
        'error',
        () => {
          // Unloading a file is itself reported by some webviews, and is not
          // a fault.
          if (!this.loaded) return
          events.failed(mediaFailure(element.error))
        },
      ],
      ['ratechange', () => events.speedChanged()],
    ]
    for (const [name, handler] of on) element.addEventListener(name, handler)
    this.#setSessionActions(events)
    return () => {
      for (const [name, handler] of on) element.removeEventListener(name, handler)
      this.#clearSessionActions()
      this.#events = null
    }
  }

  async load(track: AudioTrack, options: LoadOptions): Promise<void> {
    const run = ++this.#run
    const src = track.url ?? (await playUrl(track.fileId))
    if (run !== this.#run) return
    const el = this.#el
    this.#track = track
    this.#pendingStart = track.startMs > 0 ? track.startMs : null
    this.#sought = null
    this.#said = track.startMs
    this.#buffering = options.play
    // In full to play it; only its header for one that waits, so that a phone
    // need not fetch an episode over the network for having been reloaded.
    el.preload = options.play ? 'auto' : 'metadata'
    el.defaultPlaybackRate = track.speed
    el.src = src
    el.playbackRate = track.speed
    // Not every webview takes a start before the length is known; the
    // `loadedmetadata` handler makes sure of it.
    describe(track)
    if (!options.play) {
      setSessionState('paused')
      return
    }
    try {
      await el.play()
    } catch (e) {
      // A newer load interrupting this one is not a failure.
      if (run !== this.#run || (e instanceof DOMException && e.name === 'AbortError')) return
      this.#events?.failed({
        reason: 'refused',
        message:
          e instanceof DOMException && e.name === 'NotAllowedError'
            ? 'Press play to start.'
            : errorMessage(e),
      })
    }
  }

  play(): void {
    void this.#el.play().catch((e: unknown) => {
      if (e instanceof DOMException && e.name === 'AbortError') return
      this.#events?.failed({ reason: 'refused', message: errorMessage(e) })
    })
  }

  pause(): void {
    this.#el.pause()
  }

  seek(ms: number): void {
    this.#sought = ms
    this.#el.currentTime = ms / 1000
    // Not loaded far enough yet to have taken a start -- just restored, and
    // not played: this, and not the start it was waiting for, is where it is
    // to begin.
    if (this.#pendingStart !== null) this.#pendingStart = ms > 0 ? ms : null
  }

  jumpOver(span: Span): void {
    this.seek(span.endMs)
  }

  setSpeed(speed: number): void {
    this.#el.defaultPlaybackRate = speed
    this.#el.playbackRate = speed
  }

  setVolume(volume: number): void {
    this.#el.volume = volume
  }

  setMuted(muted: boolean): void {
    this.#el.muted = muted
  }

  unload(): void {
    this.#run += 1
    const el = this.#el
    el.pause()
    // Not `src = ''`, which some webviews answer with an error.
    el.removeAttribute('src')
    el.load()
    this.#track = null
    this.#pendingStart = null
    const session = mediaSession()
    if (!session) return
    session.metadata = null
    session.playbackState = 'none'
  }

  finish(): Promise<void> {
    return Promise.resolve()
  }

  flush(): Promise<void> {
    return Promise.resolve()
  }

  plan(): void {}

  adopt(): Promise<null> {
    return Promise.resolve(null)
  }

  get loaded(): boolean {
    return !!this.#el.getAttribute('src')
  }

  get positionMs(): number {
    return this.#pendingStart ?? Math.round(this.#el.currentTime * 1000)
  }

  get durationMs(): number {
    const seconds = this.#el.duration
    return Number.isFinite(seconds) && seconds > 0 ? Math.round(seconds * 1000) : 0
  }

  get paused(): boolean {
    return this.#el.paused
  }

  get ended(): boolean {
    return this.#el.ended
  }

  get seeking(): boolean {
    return this.#el.seeking
  }

  get speed(): number {
    return this.#el.playbackRate
  }

  get failure(): AudioFailure | null {
    return this.#el.error ? mediaFailure(this.#el.error) : null
  }

  showPosition(positionMs: number, durationMs: number, speed: number): void {
    const session = mediaSession()
    if (!session || durationMs <= 0 || positionMs > durationMs) return
    try {
      session.setPositionState({
        duration: durationMs / 1000,
        position: positionMs / 1000,
        playbackRate: speed,
      })
    } catch {
      // Refused for a length the system does not believe yet.
    }
  }

  offerSkipAd(skip: (() => void) | null): void {
    // A lock screen with no Skip ad: the player's own button is still there.
    setAction('skipad', skip)
  }

  /** The file's header is read: now a start can be taken. */
  #loaded(): void {
    this.#events?.measured()
    if (this.#pendingStart === null) return
    this.#sought = this.#pendingStart
    this.#el.currentTime = this.#pendingStart / 1000
    this.#pendingStart = null
  }

  /** Sound is coming out. */
  #started(): void {
    this.#buffering = false
    // Said again on every start, not only the first: an iPhone's lock screen
    // that has lost track of a page after a pause takes it up again from
    // what it is told now.
    if (this.#track) describe(this.#track)
    setSessionState('playing')
    this.#events?.started()
  }

  #wait(on: boolean): void {
    this.#buffering = on
    this.#events?.buffering(on)
  }

  #setSessionActions(events: AudioEvents): void {
    const controls = events.controls
    setAction('play', () => controls.play())
    // An iPhone's lock screen can miss a change and still show Pause on
    // something paused; pressing it then means play. Only there: elsewhere
    // a second Pause -- a headset's as it disconnects -- must not start it.
    const staleLockScreen = isIOS()
    setAction('pause', () => {
      if (staleLockScreen && this.#el.paused) controls.play()
      else controls.pause()
    })
    setAction('stop', () => controls.stop())
    setAction('seekbackward', () => controls.skip('back'))
    setAction('seekforward', () => controls.skip('forward'))
    setAction('seekto', (details) => {
      if (details.seekTime !== undefined && details.seekTime !== null) {
        controls.seek(details.seekTime * 1000)
      }
    })
    setAction('nexttrack', () => controls.next())
  }

  #clearSessionActions(): void {
    for (const action of [
      'play',
      'pause',
      'stop',
      'seekbackward',
      'seekforward',
      'seekto',
      'nexttrack',
    ] as const) {
      setAction(action, null)
    }
  }
}

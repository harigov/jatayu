// The one interface the player store plays through.
//
// Nothing here, or in the store, names a platform. A web page's media element
// (`web.ts`) and the phone's own player (`native.ts`) each implement it in a
// file of their own, and `choose.ts` is the one place that says which plays a
// thing. A new platform is one more file and one more line there. See
// `docs/plans/native-player.md`.
//
// Two kinds of player hide behind it, and `runsItself` says which:
//
//   - `false`: it only makes sound. The store writes progress down, moves on
//     at the end, steps over ads and minds the sleep timer, from the events.
//   - `true`: it does all of that by itself, because this page may be asleep
//     when it is due. The store tells it what it needs to (`plan`), and draws
//     what it is told.

import type { ContentRef, EnclosureKind, FileId, Span } from '../types'

/** Something to play, as a player needs it. */
export interface AudioTrack {
  /** Names this playing of it: two plays of one episode have two. */
  key: string
  what: ContentRef
  fileId: FileId
  kind: EnclosureKind
  title: string
  /** The show, the folder. */
  source: string
  artwork: string | null
  startMs: number
  durationMs: number | null
  speed: number
  fromQueue: boolean
  /** The ads to step over by themselves, for one in `AudioPlan.next`. */
  skips?: Span[]
  /** Where to play it from, when that is not the file's own address: a reading aloud. */
  url?: string
}

/** How a load begins. */
export interface LoadOptions {
  /** Play as soon as it can; else wait, paused at its start, having read no more than it must. */
  play: boolean
}

/** Why it could not play. */
export interface AudioFailure {
  /**
   * `read`: the bytes could not be had. `unsupported`: not a kind of file
   * this player can play. `stopped`: cut off. `refused`: the system wants a
   * press first.
   */
  reason: 'read' | 'unsupported' | 'damaged' | 'stopped' | 'refused' | 'other'
  message: string
}

/** What a player says. Each is about what is loaded, and none comes before `load` resolves. */
export interface AudioEvents {
  /** The clock moved. */
  tick(): void
  /** The length became known or changed. */
  measured(): void
  /** Sound is coming out. */
  started(): void
  /** It stopped, by `pause`, the system's controls, or at the end. */
  paused(): void
  /**
   * Waiting for data (`true`), or no longer. Also said as a play is taken up,
   * before there is sound: a player that is not `paused` is meant to be
   * playing, and the store shows it so.
   */
  buffering(on: boolean): void
  /** Something other than `seek` is moving it: what was heard ends at `fromMs`. */
  seeking(fromMs: number): void
  seeked(): void
  ended(): void
  failed(failure: AudioFailure): void
  speedChanged(): void

  /** The system's controls, for a player that does not run itself. */
  controls: AudioControls

  /** Only from a player that runs itself: */

  /** It moved on to another track by itself. */
  movedOn(track: AudioTrack): void
  /** It stepped over this ad by itself. */
  steppedOver(span: Span): void
  /** Its sleep timer stopped the sound. */
  slept(): void
}

/** The lock screen's and the headset's buttons. */
export interface AudioControls {
  play(): void
  pause(): void
  stop(): void
  /** By `seconds`, back when negative; `null` for as far as the settings say. */
  skip(direction: 'back' | 'forward'): void
  seek(ms: number): void
  next(): void
}

/** The sleep timer: an instant (Unix ms), or the end of what is playing. */
export interface AudioSleep {
  at: number | null
  atEnd: boolean
}

export interface SkipLengths {
  backMs: number
  forwardMs: number
}

/** What a player had loaded already. */
export interface Adopted {
  track: AudioTrack
  sleep: AudioSleep
}

/** What a player that runs itself needs told ahead of time. */
export interface AudioPlan {
  /** What plays after this one, in order; empty for nothing. */
  next?: AudioTrack[]
  /** The ads of what is loaded to step over by themselves. */
  skips?: Span[]
  sleep?: AudioSleep
  /** How far the system's skip buttons go. */
  skipLengths?: SkipLengths
}

export interface AudioPlayer {
  /** It reports, moves on, steps over ads and sleeps by itself. See above. */
  readonly runsItself: boolean

  /** Say what it says. Answers the way to stop listening. */
  listen(events: AudioEvents): () => void

  /** Load `track` in place of what is there. Resolves once it is accepted; a failure comes as `failed`. */
  load(track: AudioTrack, options: LoadOptions): Promise<void>
  play(): void
  pause(): void
  /** Go to `ms`. Never answered with `seeking`. */
  seek(ms: number): void
  /** Step over `span`. A player that runs itself reports it as heard. */
  jumpOver(span: Span): void
  setSpeed(speed: number): void
  /** From 0 to 1. */
  setVolume(volume: number): void
  setMuted(muted: boolean): void
  /** Let go of what is loaded, and take the system's controls down. */
  unload(): void

  /**
   * What is loaded is said to be finished, by a button. Resolves once that is
   * written down. Only for a player that runs itself.
   */
  finish(): Promise<void>
  /**
   * Write down what has been played and wait until it is, for a few seconds at
   * most. Only for a player that runs itself.
   */
  flush(): Promise<void>
  /** What it needs to run by itself; what is left out stands. Nothing for one that does not. */
  plan(plan: AudioPlan): void
  /**
   * What is loaded in it already, when this page did not load it: it played
   * on while the page was reloaded. `null` for nothing, and for a player that
   * goes with its page.
   */
  adopt(): Promise<Adopted | null>

  /** Something is loaded. */
  readonly loaded: boolean
  /** Where it is now, asked of the player and not of the last event. */
  readonly positionMs: number
  /** 0 until it is known. */
  readonly durationMs: number
  readonly paused: boolean
  readonly ended: boolean
  readonly seeking: boolean
  readonly speed: number
  readonly failure: AudioFailure | null

  /** What to say to the system about where it is, for one that does not say it itself. */
  showPosition(positionMs: number, durationMs: number, speed: number): void
  /** The lock screen's Skip ad, while an ad plays; `null` takes it away. */
  offerSkipAd(skip: (() => void) | null): void
}

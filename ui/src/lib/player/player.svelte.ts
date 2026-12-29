// The one player: every podcast episode, every recording and film in Files,
// the daily podcast. One media element for the whole window, mounted once by
// `PlayerHost.svelte` in `App.svelte` and handed here with `attach`, so
// switching apps never stops what is playing.
//
// It talks to an `AudioPlayer` (`audio/player.ts`) and never to the element:
// on a phone the sound may be the phone's own player's, which `runsItself` --
// writes progress down, moves on, and minds the sleep timer while this page
// sleeps -- and is told ahead of time what plays next (`replan`).
//
// It plays files only -- `playUrl(id)`, which answers `Range`: the files
// protocol, or on Linux the shell's loopback server, since WebKitGTK plays no
// media from a custom scheme -- never a remote address: an episode is
// downloaded first. An
// article in Up Next is heard through Listen (`listen.svelte.ts`) instead,
// and the queue moves on when either ends.
//
// Progress goes to the service with `record_progress` every 15 s while
// playing, on pause, on seek and at the end, so where something was left and
// what of it was heard are remembered -- see `docs/plans/podcasts.md`. What
// is loaded is also kept on this device, as ids and a place, so that a
// reload or an unlock brings it back, paused where it was (`restore`); and a
// reading aloud writes down the sentence it is at, so the next Listen of the
// article begins there (`docs/plans/podcast-topics.md`).
//
// Three rules shape most of what is below:
//
//   1. What was *heard* is the contiguous stretch played since the last
//      report. A seek closes it, so a jump over twenty minutes is never
//      counted as twenty minutes listened to.
//   2. Reports are sent in order, one after another. A pause and a periodic
//      tick can fall within a moment of each other, and the service keeps the
//      position of whichever arrives last.
//   3. The queue moves on from what was heard to the end and from nothing
//      else. Stop, an error, a lock and a replaced session do not advance it.
//
// A conversation with the assistant out loud shares the speakers, so a voice
// session pauses whatever is playing -- this and Listen -- and, when it ends,
// picks it up where it was (`pauseForVoice`, `resumeAfterVoice`; Settings →
// Feed says whether to). `voice.svelte.ts` calls them: this file cannot
// import it, since the voice store reads the screen and the screen reads
// this. And `playingAt` is what is playing, sent with every message so
// "what did he just say?" has a place in a recording to be answered from.
//
// CONTRACT (laid by the supervisor; agent F implements the bodies, agents G1
// and G2 code against the public names): keep every public name and
// signature below.

import { untrack } from 'svelte'
import { api, listenAudioUrl, listenTimelineUrl, mediaUrl, newRequestId, playUrl } from '../api'
import { pinned } from '../shell/appwindow'
import { video } from '../help/video.svelte'
import { choosePlayers, type Players } from '../audio/choose'
import type { AudioEvents, AudioFailure, AudioPlayer, AudioTrack } from '../audio/player'
import { dictation } from '../voice/dictation.svelte'
import { isReadable } from '../files/documents'
import { isPodcastSource, sourceLabel } from '../feed/feed'
import { feed } from '../feed/feed.svelte'
import { library } from '../library/library.svelte'
import { listening } from './listen.svelte'
import {
  fetchTimeline,
  newStreamName,
  resumeSentence,
  sentenceAt,
  type Timeline,
} from './listen-stream'
import { notify } from '../ui/notify.svelte'
import { nextEpisode, playRequestForEpisode, playRequestForFile } from './podcast'
import { reader } from '../reader/reader.svelte'
import { sleep } from './sleep.svelte'
import { app } from '../state.svelte'
import { debounce } from '../store/debounce'
import {
  VaultError,
  type Consumption,
  type ContentRef,
  type EnclosureKind,
  type FileEntry,
  type FileId,
  type ListenSource,
  type NewsSource,
  type PlayingAt,
  type ProgressReport,
  type QueueItem,
  type Span,
  type Story,
} from '../types'
import { refKey, upnext } from '../feed/upnext.svelte'
import { handedOver } from '../shell/handed-over'

/** The speeds the player offers. */
export const PLAYER_SPEEDS = [0.8, 1, 1.2, 1.5, 1.75, 2, 2.5] as const

/** Where the chosen speed is kept, on this device. See `listen.svelte.ts`. */
const SPEED_KEY = 'jatayu.player.speed'

/** How much playing passes between two reports, in real time. */
const REPORT_EVERY_MS = 15_000

/**
 * How far playback may move between two clock ticks and still be one
 * stretch. A tick is a quarter of a second of real time -- up to a second of
 * the recording at the fastest speed -- and a coarser clock still is well
 * inside this; a jump the element did not announce is not.
 */
const GAP_MS = 5_000

/** The shortest stretch worth writing down. */
const MIN_HEARD_MS = 1_000

/** A start this close to the end is the end: start from the top. */
const NEAR_END_MS = 3_000

/** Fallback skips, until Settings → Feed is read. */
const SKIP_BACK_S = 15
const SKIP_FORWARD_S = 30

/** How many of what comes next a player that runs itself is told. */
const PLAN_MOST = 10

/** How long changes to what comes next are gathered before it is worked out. */
const PLAN_SETTLE_MS = 500

/** How often a reading in a browser tells the server where it is. */
const READING_REPORT_MS = 5_000

/**
 * How often a reading in a browser writes down the sentence it is at while
 * it plays, so the next Listen picks it up there. Its pauses, a stop and the
 * page going say it at once.
 */
const READING_PLACE_MS = 30_000

/** Where what is loaded is kept on this device, to be found again after a reload. */
const NOW_KEY = 'jatayu.player.now'

/** The speed kept from last time, or normal speed. */
function savedSpeed(): number {
  try {
    const kept = Number(localStorage.getItem(SPEED_KEY))
    return Number.isFinite(kept) && kept >= 0.5 && kept <= 3 ? kept : 1
  } catch {
    return 1
  }
}

/**
 * What is loaded, kept on this device so that a reload -- or an unlock --
 * finds it again (`restore`): ids and a place, and never a title or a show's
 * name. localStorage is not sealed, and what somebody listens to is theirs;
 * an id says nothing to anyone without the vault.
 */
interface Kept {
  what: ContentRef
  fileId: FileId
  kind: EnclosureKind
  fromQueue: boolean
  positionMs: number
  /** When it was at `positionMs`, in ms since the epoch: weighed against the server's `lastAt`. */
  at: number
}

/**
 * Only the main window keeps it. A window of one app has a player too, but
 * the main window is where it is looked for after a reload, and two windows
 * writing the one key would each bring back the other's.
 */
const KEEPS = pinned === null

function readKept(): Kept | null {
  if (!KEEPS) return null
  try {
    const raw = localStorage.getItem(NOW_KEY)
    return raw ? keptFrom(JSON.parse(raw)) : null
  } catch {
    return null
  }
}

/** `value` when it is what `writeKept` writes, else `null`: a key from an older build, or garbled. */
function keptFrom(value: unknown): Kept | null {
  if (!value || typeof value !== 'object') return null
  const v = value as Record<string, unknown>
  const what = v.what as Record<string, unknown> | null | undefined
  const types: unknown[] = ['story', 'file', 'item']
  if (!what || !types.includes(what.type) || typeof what.id !== 'string' || !what.id) return null
  if (typeof v.fileId !== 'string' || !v.fileId) return null
  if (v.kind !== 'audio' && v.kind !== 'video') return null
  const positionMs = Number(v.positionMs)
  const at = Number(v.at)
  if (!Number.isFinite(positionMs) || positionMs < 0 || !Number.isFinite(at)) return null
  return {
    what: { type: what.type, id: what.id } as ContentRef,
    fileId: v.fileId,
    kind: v.kind,
    fromQueue: v.fromQueue === true,
    positionMs: Math.round(positionMs),
    at,
  }
}

function writeKept(kept: Kept | null): void {
  if (!KEEPS) return
  try {
    if (kept) localStorage.setItem(NOW_KEY, JSON.stringify(kept))
    else localStorage.removeItem(NOW_KEY)
  } catch {
    // Not kept: a reload starts with nothing loaded, as it always did.
  }
}

/** The vault says the thing is not there any more. */
function isGone(e: unknown): boolean {
  return e instanceof VaultError && e.code === 'not_found'
}

/**
 * A reading aloud, played as an audio file the server is still making (web
 * access; see `listen-stream.ts`): what is read, the sentence it began at,
 * and the stream's name, to ask where its sentences begin.
 */
export interface Reading {
  source: ListenSource
  from: number
  stream: string
}

/** What to play. */
export interface PlayRequest {
  /** What it is: for progress, Up Next and "is this playing". */
  what: ContentRef
  fileId: FileId
  kind: EnclosureKind
  title: string
  /** The show, the folder. */
  source: string
  /** A picture to show beside it: an address the webview may load. */
  artwork?: string | null
  /** Where to start, in ms. Absent: where it was left, else `introMs`, else the start. */
  startMs?: number | null
  /**
   * Where to start when there is nowhere to resume from: the end of a show's
   * intro. Unlike `startMs`, never over a place it was left at -- whether
   * there is one is the server's word, asked as it is played, and not a
   * list's that may not have been read yet.
   */
  introMs?: number | null
  durationMs?: number | null
  /** The show's own speed, over the player's. */
  speed?: number | null
  /** Played from Up Next: when it ends, the next entry plays (if autoplay). */
  fromQueue?: boolean
  /** A reading aloud rather than a file: `fileId` is then empty. */
  reading?: Reading | null
}

/** What the fallback tree chose to play next. */
type NextPlay = { kind: 'play'; request: PlayRequest } | { kind: 'listen'; item: QueueItem }

/** Up Next as it stood before the finish report: what follows, and what was already there. */
interface QueueSnapshot {
  inQueue: boolean
  successor: string | null
  refs: Set<string>
}

/** A Feed story as the queue's shape, for reading an article aloud. */
function storyItem(story: Story, sourceTitle: string): QueueItem {
  const item: QueueItem = {
    entry: {
      id: '',
      what: { type: 'story', id: story.id },
      title: story.title.trim() || 'Untitled',
      source: sourceTitle,
      mode: 'listen',
      durationMs: story.media?.durationMs ?? null,
      addedBy: 'recommended',
      addedAt: new Date().toISOString(),
      sortOrder: 0,
    },
    story,
    sourceTitle,
    downloading: false,
  }
  return item
}

/** What to play for an Up Next entry that has a file. */
function itemRequest(
  item: QueueItem,
  play: NonNullable<QueueItem['play']>,
  show: { speed: number | null; artwork: string | null },
): PlayRequest {
  const entry = item.entry
  return {
    what: entry.what,
    fileId: play.fileId,
    kind: play.kind,
    title: entry.title,
    source: entry.source || item.sourceTitle,
    artwork: show.artwork,
    startMs: play.startMs ?? null,
    durationMs: play.durationMs ?? entry.durationMs ?? null,
    speed: show.speed,
    fromQueue: true,
  }
}

/** A show's own speed, and its picture. */
function showLook(show: NewsSource | null): { speed: number | null; artwork: string | null } {
  return {
    speed: isPodcastSource(show) ? (show?.podcast?.speed ?? null) : null,
    artwork: show?.icon ? mediaUrl(show.icon) : null,
  }
}

class Player {
  /** What is loaded; `null` when nothing is. */
  current = $state<PlayRequest | null>(null)
  playing = $state(false)
  /** Waiting for data. */
  buffering = $state(false)
  positionMs = $state(0)
  durationMs = $state(0)
  /** The chosen speed, kept on this device. */
  speed = $state(savedSpeed())
  volume = $state(1)
  muted = $state(false)
  /** The panel is open: Up Next, the controls, and a video's picture. */
  expanded = $state(false)
  /** Why it could not play. */
  error = $state<string | null>(null)

  #players: Players | null = null
  /** The one playing, or that last did; the page's own until something is. */
  #audio = $state.raw<AudioPlayer | null>(null)
  #detach: (() => void) | null = null
  /** The speed this device chose, apart from a show's own for what is loaded. */
  #deviceSpeed = savedSpeed()
  /** It was last asked, or seen, to play: what to do if the other player has to take over. */
  #wanted = false
  /** The position last written down on this device. */
  #keptMs: number | null = null
  /** Which working out of what comes next is the newest. */
  #planRun = 0
  #planSoon = debounce(() => void this.replan(), PLAN_SETTLE_MS)
  /** Whom to tell that a player that runs itself stepped over an ad. */
  #steppedOver = new Set<(span: Span) => void>()
  /** Which `play` is the newest. A slow lookup for an older one must not start it. */
  #token = 0
  /** Bumped by a pause, voice or dictation: a fallback lookup must not start after one. */
  #pauseEpoch = 0

  /** The stretch being played, in ms of the recording. `null` while none is. */
  #heardFrom: number | null = null
  #heardTo = 0
  /** Something has played, or moved, since the last report. */
  #unsent = false
  #lastSentAt = 0
  /** Reports sent and not yet answered, so a flush can wait for them. */
  #sending: Promise<unknown> = Promise.resolve()

  /**
   * What is loaded was brought back by `restore` and nobody has pressed
   * anything since: a file that will not load then is let go of without a
   * word, as if it had never come back.
   */
  #restored = false

  /**
   * The newest timeline of the reading playing (web access), as the server
   * answered the page's word on where it is (`#tellReading`) -- every few
   * seconds while it plays, and at each pause. What says which sentence it is
   * at without asking for the timeline again.
   */
  #timeline: { stream: string; line: Timeline } | null = null
  /** When the timeline was last asked for only to say where a reading is. */
  #timelineAskedAt = 0

  /** What the queue is playing aloud through Listen, so its end is the queue's. */
  #listened: ContentRef | null = null

  /**
   * What a voice session paused, to be picked up when it ends: the media
   * that was playing and the story Listen was reading, either or neither.
   */
  #held: { media: ContentRef | null; listen: ListenSource | null } | null = null
  /**
   * The second the media is at, whole. Read by `playingAt`, so what is
   * on screen is told again when the position has moved on -- once a second,
   * where `positionMs` changes four times a second -- and the position sent
   * with a typed message is never more than a second old.
   */
  #second = $state(0)

  constructor() {
    app.onLock(() => this.#lock())
    // Before a lock or the window closing: where it is is written first.
    app.onFlush(() => this.#flush())
    // Reading aloud and playing cannot share the speakers.
    listening.onStart((source) => this.#listenStarting(source))
    listening.onEnded((source) => void this.#listenEnded(source))
    // Nor can playing and dictating: what plays would be taken down.
    dictation.onListening((on) => this.#dictating(on))
    // The sleep timer pauses it, and turns it down over its last seconds.
    // A player that runs itself is handed the timer, and stops itself.
    sleep.register({
      pause: () => {
        if (!this.#audio?.runsItself) this.pause()
      },
      fade: (level) => this.#fade(level),
      set: (at, atEnd) => this.#handSleep(at, atEnd),
    })
    // What comes next is worked out ahead for a player that runs itself: as
    // something starts, and as Up Next or the settings change.
    $effect.root(() => {
      $effect(() => {
        void this.current
        void upnext.items
        void upnext.settings
        untrack(() => this.#planSoon.call())
      })
    })
    // The lock screen's skip buttons go as far as the settings say.
    $effect.root(() => {
      $effect(() => {
        const skipLengths = upnext.skipLengths
        untrack(() => {
          if (this.#audio?.runsItself) this.#audio.plan({ skipLengths })
        })
      })
    })
    // In a browser, reading aloud is this player's: Listen asks it to, and
    // is told what it is doing.
    if (listening.streamed) {
      listening.streamThrough({
        start: (source, title) => this.playListen(source, title),
        stop: () => {
          if (this.current?.reading) this.stop()
        },
        pause: () => this.pause(),
        resume: () => this.resume(),
        skip: (by) => void this.#readingSkip(by),
        setSpeed: (speed) => this.setSpeed(speed),
      })
      $effect.root(() => {
        $effect(() => {
          const current = this.current
          const reading = current?.reading
          listening.reflect(
            reading && current
              ? {
                  source: reading.source,
                  title: current.title,
                  state: this.buffering ? 'preparing' : this.playing ? 'playing' : 'paused',
                }
              : null,
          )
        })
      })
    }
  }

  /** Whether what is loaded is a reading aloud, which moves by sentences. */
  get reading(): boolean {
    return !!this.current?.reading
  }

  /** This window can play: anywhere the files protocol serves files. */
  get available(): boolean {
    return true
  }

  /** What is loaded is a video. */
  get video(): boolean {
    return this.current?.kind === 'video'
  }

  /** Whether `what` is what is loaded (playing or paused). */
  isCurrent(what: ContentRef): boolean {
    const c = this.current?.what
    return !!c && c.type === what.type && c.id === what.id
  }

  /** Whether `what` is playing now. */
  isPlaying(what: ContentRef): boolean {
    return this.playing && this.isCurrent(what)
  }

  // ── the players ──────────────────────────────────────────────────────

  /** Hand over the one media element (`PlayerHost.svelte`). */
  attach(element: HTMLMediaElement, players: Players = choosePlayers(element)): void {
    this.detach()
    this.#players = players
    this.#audio = players.for('video', '', false)
    const off = players.all.map((audio) => {
      audio.setVolume(this.volume)
      audio.setMuted(this.muted)
      return audio.listen(this.#eventsOf(audio))
    })
    this.#detach = () => {
      for (const stop of off) stop()
    }
  }

  /**
   * The page's player is going: a lock, or the vault left behind. The sound of
   * a player that runs itself would not go with it, so it is let go of here.
   */
  detach(): void {
    if (this.current && this.#audio?.runsItself) {
      this.#token += 1
      this.#unload()
    }
    this.#detach?.()
    this.#detach = null
    this.#players = null
    this.#audio = null
  }

  /** What is loaded is in a player that reports, moves on and sleeps by itself. */
  get runsItself(): boolean {
    return this.#audio?.runsItself === true
  }

  /** Say when a player that runs itself steps over an ad. */
  onSteppedOver(listener: (span: Span) => void): void {
    this.#steppedOver.add(listener)
  }

  /** The ads of what is loaded for a player that runs itself to step over. */
  planSkips(skips: Span[]): void {
    if (this.current && this.#audio?.runsItself) this.#audio.plan({ skips })
  }

  /** The lock screen's Skip ad, while an ad plays; `null` takes it away. */
  offerSkipAd(skip: (() => void) | null): void {
    for (const audio of this.#players?.all ?? []) audio.offerSkipAd(skip)
  }

  /** What `audio` says, heeded only while it is the one playing. */
  #eventsOf(audio: AudioPlayer): AudioEvents {
    const mine =
      <A extends unknown[]>(heed: (...args: A) => void) =>
      (...args: A) => {
        if (audio === this.#audio) heed(...args)
      }
    return {
      tick: mine(() => this.#tick()),
      measured: mine(() => this.#measured()),
      started: mine(() => this.#started()),
      paused: mine(() => this.#paused()),
      buffering: mine((on: boolean) => {
        this.buffering = on
        if (!audio.paused) this.playing = true
      }),
      seeking: mine(() => this.#seeking()),
      seeked: mine(() => this.#seeked()),
      ended: mine(() => void this.#ended()),
      failed: mine((failure: AudioFailure) => this.#failed(failure)),
      speedChanged: mine(() => this.#rated()),
      controls: {
        play: () => this.resume(),
        pause: () => this.pause(),
        stop: () => this.stop(),
        skip: (direction) =>
          this.skip(
            direction === 'back'
              ? -(upnext.settings?.skipBackS ?? SKIP_BACK_S)
              : (upnext.settings?.skipForwardS ?? SKIP_FORWARD_S),
          ),
        seek: (ms) => this.seek(ms),
        next: () => void this.playNext(),
      },
      movedOn: mine((track: AudioTrack) => this.#movedOn(track)),
      steppedOver: mine((span: Span) => {
        for (const listener of this.#steppedOver) listener(span)
      }),
      slept: mine(() => sleep.slept()),
    }
  }

  /** Play on `audio` from here on, letting go of what the other had. */
  #use(audio: AudioPlayer): void {
    if (this.#audio && this.#audio !== audio) this.#audio.unload()
    this.#audio = audio
  }

  #handSleep(at: number | null, atEnd: boolean): void {
    if (this.#audio?.runsItself) this.#audio.plan({ sleep: { at, atEnd } })
  }

  /** `request` as a player needs it, from `startMs`. */
  #trackOf(request: PlayRequest, startMs: number, speed: number, url?: string): AudioTrack {
    return {
      key: newRequestId(),
      what: request.what,
      fileId: request.fileId,
      kind: request.kind,
      title: request.title,
      source: request.source,
      artwork: request.artwork ?? null,
      startMs,
      durationMs: request.durationMs ?? null,
      speed,
      fromQueue: !!request.fromQueue,
      url,
    }
  }

  /** What a player that runs itself has loaded, as the store holds it. */
  #requestOf(track: AudioTrack): PlayRequest {
    return {
      what: track.what,
      fileId: track.fileId,
      kind: track.kind,
      title: track.title,
      source: track.source,
      artwork: track.artwork,
      startMs: track.startMs,
      durationMs: track.durationMs,
      speed: track.speed,
      fromQueue: track.fromQueue,
    }
  }

  /** Take up what `audio` has already, moved on to or found playing. */
  #adopt(audio: AudioPlayer, track: AudioTrack): void {
    this.#audio = audio
    this.current = this.#requestOf(track)
    this.positionMs = audio.positionMs
    this.#second = Math.floor(this.positionMs / 1000)
    this.durationMs = audio.durationMs || (track.durationMs ?? 0)
    this.speed = track.speed
    this.playing = !audio.paused
    this.#wanted = this.playing
    this.buffering = false
    this.error = null
    this.#restored = false
    this.#unsent = false
    this.#keep(this.current, this.positionMs, Date.now())
  }

  /** It went on to the next by itself: the panel stays, and Up Next is read again. */
  #movedOn(track: AudioTrack): void {
    const audio = this.#audio
    if (!audio) return
    this.#adopt(audio, track)
    void upnext.load()
  }

  // ── playing ──────────────────────────────────────────────────────────

  /** Load `request` and play it, ending whatever was loaded (its progress reported first). */
  async play(request: PlayRequest): Promise<void> {
    await this.#play(request, true)
  }

  /** `play`, or with `autoplay` off, load it to wait for one. */
  async #play(request: PlayRequest, autoplay: boolean): Promise<void> {
    const token = ++this.#token
    this.error = null
    this.#restored = false
    this.#wanted = autoplay
    const audio = this.#players?.for(request.kind, request.fileId, !!request.reading) ?? null

    // What is already loaded, and is the same: carry on rather than start over.
    const loaded = this.current
    const same = request.reading
      ? loaded?.reading?.stream === request.reading.stream
      : !loaded?.reading && loaded?.fileId === request.fileId
    if (audio && audio === this.#audio && loaded && this.isCurrent(request.what) && same) {
      this.#listened = null
      // Asked for again from somewhere else -- Up Next, after the Feed -- it
      // takes on the new request's say over what follows it and how fast.
      this.current = { ...loaded, ...request, startMs: loaded.startMs }
      if (request.speed != null) {
        audio.setSpeed(request.speed)
        if (audio.runsItself) this.speed = request.speed
      }
      if (request.startMs != null) this.seek(request.startMs)
      this.resume()
      return
    }

    // The thing before it: where it got to is written down, and it stops.
    this.#sync()
    this.#report()
    this.#listened = null
    // A reading on the desktop's speakers ends; one in a browser is this
    // player's own, and is being replaced right here.
    if (listening.active && !listening.streamed) listening.stop()
    this.#audio?.pause()

    if (!audio) {
      this.error = 'The player isn’t ready yet. Try again.'
      return
    }
    // The server's word on where it was left, unless a place was asked for.
    // Looked up before anything is changed, so a slow answer leaves the last
    // thing playing a moment longer rather than a silent player.
    // A reading begins where it was asked to, at a sentence, never at a time.
    const start = request.reading ? 0 : (request.startMs ?? (await this.#resumeAt(request)))
    // A player that runs itself reads the file through the shell, by its id.
    const url = audio.runsItself
      ? undefined
      : request.reading
        ? listenAudioUrl(request.reading.source, request.reading.from, request.reading.stream)
        : await playUrl(request.fileId)
    if (token !== this.#token) return

    this.#use(audio)
    this.#resetStretch()
    this.current = request
    this.positionMs = start
    this.durationMs = request.durationMs ?? 0
    this.playing = false
    this.buffering = autoplay
    this.#unsent = false
    const speed = request.speed ?? this.#deviceSpeed
    this.speed = speed
    this.#timeline = null
    // Kept to be found again after a reload; a reading is not (its place is
    // a sentence, kept with the article), and so what it replaced is not
    // either -- it is no longer what is loaded. As of no time: nothing has
    // been played here yet, so the server's word on it, when it has one, is
    // the newer.
    if (request.reading) writeKept(null)
    else this.#keep(request, start, 0)
    if (!upnext.settings) void upnext.loadSettings()
    // Pausing the one before cleared it.
    this.#wanted = autoplay
    const loading = audio.load(this.#trackOf(request, start, speed, url), { play: autoplay })
    this.#handSleep(sleep.endsAt, sleep.atEnd)
    await loading
  }

  /**
   * Read `source` aloud in this player (web access): an audio file the
   * server makes as it is played, from sentence `from` -- absent, where an
   * article was left, or its top. Asked again for what it is already
   * reading, it carries on rather than starting over.
   */
  async playListen(
    source: ListenSource,
    title: string,
    from?: number,
    fromQueue = false,
  ): Promise<void> {
    const loaded = this.current?.reading
    if (loaded && sameSource(loaded.source, source) && !from) {
      this.resume()
      return
    }
    // Only an article keeps where it was read to: a mail thread's briefing
    // and a brief are made again each time.
    if (from === undefined) {
      from =
        source.type === 'story'
          ? resumeSentence(await upnext.lookup({ type: 'story', id: source.storyId }))
          : 0
    }
    await this.play({
      what: readingRef(source),
      fileId: '',
      kind: 'audio',
      title,
      source: source.type === 'story' ? 'Read aloud' : source.type === 'brief' ? 'Brief' : 'Mail',
      startMs: 0,
      durationMs: null,
      // Up Next's only when it asked: an article started by hand does not
      // inherit the queue's claim from the reading it replaces.
      fromQueue,
      reading: { source, from, stream: newStreamName() },
    })
  }

  /**
   * Move a reading by `by` sentences: from the one playing, which the
   * stream's timeline says, start a new stream. Also how a reading whose
   * connection went during a long pause is picked up (`by` 0).
   */
  async #readingSkip(by: number): Promise<void> {
    const current = this.current
    const reading = current?.reading
    if (!current || !reading) return
    // Presses that land while the place is still being worked out, or before
    // the stream they asked for has begun to play, add up: two forwards are
    // two sentences, and one new stream.
    this.#skipBy += by
    if (this.#skipping) return
    this.#skipping = true
    let at: number
    if (this.#skipFrom !== null) {
      at = this.#skipFrom
    } else {
      const ms = this.#audio?.positionMs ?? 0
      const line = await fetchTimeline(reading.stream)
      at = line ? sentenceAt(line, ms) : reading.from
    }
    this.#skipping = false
    const total = this.#skipBy
    this.#skipBy = 0
    if (this.current !== current) return
    const from = Math.max(0, at + total)
    this.#skipFrom = from
    await this.play({
      ...current,
      startMs: 0,
      reading: { ...reading, from, stream: newStreamName() },
    })
  }

  /** Sentences asked to move by while the place was being worked out. */
  #skipBy = 0
  #skipping = false
  /** Where the last skip asked to begin, until its stream plays. */
  #skipFrom: number | null = null

  /**
   * Tell the server where a reading has got to, and whether it is playing:
   * what keeps it making sentences only about a minute ahead
   * (`jatayu_server::listen_stream`). Every few seconds while it plays, and
   * at once at a pause or a start.
   */
  #tellReading(force = false): void {
    const reading = this.current?.reading
    const audio = this.#audio
    if (!reading || !audio) return
    const now = Date.now()
    if (!force && now - this.#toldAt < READING_REPORT_MS) return
    this.#toldAt = now
    const stream = reading.stream
    const url = `${listenTimelineUrl(stream)}&at=${audio.positionMs}&playing=${audio.paused ? 0 : 1}`
    // The answer is the stream's timeline, kept: what says which sentence is
    // playing when that is to be written down, with no request of its own.
    void fetch(url, { cache: 'no-store', keepalive: true })
      .then(async (res) => {
        if (!res.ok) return
        const line = (await res.json()) as Timeline
        if (this.current?.reading?.stream === stream) this.#timeline = { stream, line }
      })
      .catch(() => {})
  }
  #toldAt = 0

  /** Play an Up Next entry: its file in the player, or an article through Listen. */
  async playItem(item: QueueItem): Promise<void> {
    const entry = item.entry
    const what = entry.what

    if (item.play) {
      const play = item.play
      await this.play(itemRequest(item, play, await this.#showOf(item)))
      return
    }

    // An episode with no file yet cannot be played; it is fetched, not streamed.
    if (item.story?.media) {
      if (!item.downloading) void upnext.download(item.story.id)
      notify.info('Downloading this episode. You can play it when that’s done.')
      return
    }

    // An article is heard through Listen, or read where Listen cannot.
    if (what.type === 'story') {
      await this.#listen(item)
      return
    }

    // What is to be read, not played: opened, and the queue stops there.
    if (what.type === 'file' && item.file) {
      if (isReadable(item.file)) await reader.openFile(item.file.id)
      else if (handedOver('files', `show:${item.file.id}`)) return
      else if (await app.goTo('files')) notify.info('Open Files to find it.')
      return
    }
    if (what.type === 'item') {
      if (handedOver('library', `item:${what.id}`)) return
      if (!(await app.goTo('library'))) return
      await library.open(what.id)
    }
  }

  /**
   * Play a recording or a film from Files at `ms`, or jump there when it is
   * the one already loaded -- a transcript's time, a chapter, a `#t=` link.
   * `false` for a file with nothing to play (not a recording, or gone).
   * `play` does the seeking for the loaded file, so a click on a time in
   * what is playing does not start it over.
   */
  async playFileAt(file: FileEntry, ms: number): Promise<boolean> {
    const request = playRequestForFile(file)
    if (!request) return false
    const start = Number.isFinite(ms) ? Math.max(0, Math.round(ms)) : 0
    await this.play({ ...request, startMs: start })
    return true
  }

  /** Play what comes after the current thing, by the fallback tree. */
  async playNext(): Promise<void> {
    const current = this.current
    const token = this.#token
    const epoch = this.#pauseEpoch
    const what = current?.what ?? this.#listened
    const next = this.#nextOf(what)
    if (next) {
      await this.playItem(next)
      return
    }
    if (what) {
      const fallback = await this.#fallback(current, what, token)
      if (this.#token !== token || this.#pauseEpoch !== epoch) return
      if (current && this.current !== current) return
      if (fallback) {
        await this.#start(fallback)
        return
      }
    }
    this.stop()
  }

  pause(): void {
    this.#pauseEpoch += 1
    this.#wanted = false
    this.#audio?.pause()
  }

  resume(): void {
    const audio = this.#audio
    if (!audio || !this.current) return
    this.error = null
    this.#restored = false
    this.#wanted = true
    // A reading whose connection went while it was paused, or that ended
    // with nothing left to send: picked up again from the sentence it was at.
    if (this.current.reading && audio.failure) {
      void this.#readingSkip(0)
      return
    }
    // Played to the end and pressed again: from the top.
    if (audio.ended) audio.seek(0)
    audio.play()
  }

  toggle(): void {
    if (this.playing) this.pause()
    else this.resume()
  }

  /** Jump to `ms`. */
  seek(ms: number): void {
    const audio = this.#audio
    if (!audio || !this.current) return
    // A reading has no length to seek in; it moves by sentences.
    if (this.current.reading) return
    const longest = this.durationMs > 0 ? this.durationMs : Number.POSITIVE_INFINITY
    const to = Math.round(Math.min(Math.max(0, ms), longest))
    // What was heard up to here is written down before the jump, and the
    // stretch ends: where it lands is a new one.
    this.#sync()
    this.#report()
    this.#moveTo(to, () => audio.seek(to))
  }

  /** `move` the player to `to` ms, and say so, once what was heard before it is reported. */
  #moveTo(to: number, move: () => void): void {
    // Somebody moved it -- the scrubber, a skip, a topic, Skip ad: what was
    // brought back after a reload is theirs now, and a file that will not
    // load is said, not let go of in silence.
    this.#restored = false
    // Closed whether or not the report took it: a stretch begun by the last
    // report and not yet played on is nothing, and where this lands is a new one.
    this.#resetStretch()
    move()
    this.positionMs = to
    this.#unsent = true
    if (this.current && this.#audio?.runsItself) this.#keep(this.current, to, Date.now())
  }

  /**
   * Step over `span` -- an ad -- to its end, counting it as heard: what was
   * stepped over on purpose is not what keeps an episode from being finished.
   * Nothing for a reading, or when nothing is loaded.
   */
  jumpOver(span: Span): void {
    const audio = this.#audio
    const current = this.current
    if (!audio || !current || current.reading) return
    const longest = this.durationMs > 0 ? this.durationMs : Number.POSITIVE_INFINITY
    const to = Math.round(Math.min(Math.max(0, span.endMs), longest))
    const from = Math.round(Math.min(Math.max(0, span.startMs), to))
    // What was played up to here is written down first and the stretch ends,
    // as at any jump; then the stretch stepped over, as heard and with where
    // it ends as the place. In that order, after whatever is on its way. A
    // player that runs itself writes both down itself.
    this.#sync()
    this.#report()
    if (to > from && !audio.runsItself) {
      void this.#queue(current, to, { startMs: from, endMs: to }, false)
    }
    this.#moveTo(to, () => audio.jumpOver({ startMs: from, endMs: to }))
  }

  /**
   * After a reload or an unlock: load what was playing when the page went,
   * paused where it was left, so the player is there to press Play on. Kept
   * on this device as ids and a position only. Nothing when nothing was, or
   * when it is gone or finished.
   */
  async restore(): Promise<void> {
    const players = this.#players
    if (!players || this.current) return
    // A player that runs itself may be playing on from before the reload: that
    // is what is loaded, and nothing is loaded over it.
    const own = players.all.find((audio) => audio.runsItself)
    if (own) {
      const before = this.#token
      const found = await own.adopt().catch(() => null)
      if (before !== this.#token || this.current || this.#players !== players) return
      if (found) {
        this.#adopt(own, found.track)
        sleep.adopt(found.sleep.at, found.sleep.atEnd)
        if (!upnext.settings) void upnext.loadSettings()
        return
      }
    }
    const kept = readKept()
    if (!kept) return
    // A play, a stop or a lock while this is looking things up wins.
    const token = ++this.#token
    try {
      await this.#restore(players, kept, token)
    } catch {
      // Quietly: a player that did not come back is one somebody presses
      // Play on, as before there was any of this. What is kept stays for
      // the next try; only what is gone or finished is let go of.
    }
  }

  async #restore(players: Players, kept: Kept, token: number): Promise<void> {
    const overtaken = () =>
      token !== this.#token || this.current !== null || this.#players !== players
    // The server's word on it, which another device may have moved on.
    const stored = await upnext.lookup(kept.what)
    if (overtaken()) return
    if (stored?.finished) {
      writeKept(null)
      return
    }
    let request: PlayRequest | null
    try {
      request = await this.#requestFor(kept, stored)
    } catch (e) {
      if (isGone(e)) writeKept(null)
      throw e
    }
    if (overtaken()) return
    if (!request) {
      writeKept(null)
      return
    }

    // The newer place: this device's, when its last report never arrived --
    // the page went first -- else the server's.
    const told = stored ? Date.parse(stored.lastAt) : Number.NaN
    const mine = !stored || !Number.isFinite(told) || kept.at > told
    let position = mine ? kept.positionMs : (stored?.positionMs ?? 0)
    const length = request.durationMs ?? stored?.durationMs ?? 0
    // Left at its very end: from the top, as `#resumeAt` would start it.
    if (length > 0 && position >= length - NEAR_END_MS) position = 0

    const audio = players.for(request.kind, request.fileId, false)
    const url = audio.runsItself ? undefined : await playUrl(request.fileId)
    if (overtaken()) return

    // Loaded as `play` loads it, and not played: a page may not start sound
    // by itself, and nobody asked it to. `resume` plays it from here.
    this.#use(audio)
    this.#resetStretch()
    this.current = request
    this.positionMs = position
    this.#second = Math.floor(position / 1000)
    this.durationMs = request.durationMs ?? 0
    this.playing = false
    this.buffering = false
    this.error = null
    this.#unsent = false
    this.#wanted = false
    const speed = request.speed ?? this.#deviceSpeed
    this.speed = speed
    this.#timeline = null
    this.#restored = true
    const loading = audio.load(this.#trackOf(request, position, speed, url), { play: false })
    this.#handSleep(sleep.endsAt, sleep.atEnd)
    audio.showPosition(this.positionMs, this.durationMs, this.speed)
    this.#keep(request, position, mine ? kept.at : told)
    // This device's place was the newer, and the server never heard it. Not
    // a place it was only loaded at, where nothing was played to tell of.
    if (mine && kept.at > 0 && position > 0 && position !== stored?.positionMs) {
      void this.#queue(request, position, null, false)
    }
    await loading
  }

  /**
   * What to play for what was kept, looked up afresh -- the show's speed and
   * picture now, the file the story links now. `null` when there is nothing
   * to play: the download was removed, the file trashed.
   */
  async #requestFor(kept: Kept, stored: Consumption | undefined): Promise<PlayRequest | null> {
    const what = kept.what
    let request: PlayRequest | null
    if (what.type === 'story') {
      const story = await api.story(what.id)
      const show = await this.#sourceQuietly(story)
      request = playRequestForEpisode(
        story,
        show ? sourceLabel(show) : '',
        isPodcastSource(show) ? show?.podcast : null,
        show?.icon ? mediaUrl(show.icon) : null,
        true,
      )
    } else if (what.type === 'file') {
      request = playRequestForFile((await api.getFile(what.id)).file)
    } else {
      // A Library item has no request of its own to make: what the record
      // says of it, with the file that was playing.
      request = stored
        ? {
            what,
            fileId: kept.fileId,
            kind: kept.kind,
            title: stored.title,
            source: stored.source,
            durationMs: stored.durationMs ?? null,
          }
        : null
    }
    return request && { ...request, fromQueue: kept.fromQueue }
  }

  /** Jump by `seconds`, back when negative. */
  skip(seconds: number): void {
    if (this.current?.reading) {
      void this.#readingSkip(Math.sign(seconds))
      return
    }
    this.seek(this.positionMs + seconds * 1000)
  }

  setSpeed(speed: number): void {
    this.#deviceSpeed = speed
    this.speed = speed
    try {
      localStorage.setItem(SPEED_KEY, String(speed))
    } catch {
      // Not kept; this session still has it.
    }
    this.#audio?.setSpeed(speed)
    this.#planSoon.call()
  }

  setVolume(volume: number): void {
    this.volume = Math.min(1, Math.max(0, volume))
    for (const audio of this.#players?.all ?? []) audio.setVolume(this.volume)
    // Raising it again is what somebody pressing "louder" on a muted player means.
    if (this.volume > 0 && this.muted) this.toggleMute()
  }

  toggleMute(): void {
    this.muted = !this.muted
    for (const audio of this.#players?.all ?? []) audio.setMuted(this.muted)
  }

  /** Mark what is loaded finished and move on. */
  async finish(): Promise<void> {
    const current = this.current
    if (!current) return
    const token = this.#token
    const epoch = this.#pauseEpoch
    const snapshot = this.#queueSnapshot(current.what)
    const asleep = sleep.takeEnd()
    const autoplay = upnext.settings?.autoplay ?? true
    if (this.#audio?.runsItself) {
      writeKept(null)
      await this.#audio.finish()
    } else {
      await this.#reportFinished(current, this.positionMs)
    }
    // Asked for something else while the report was on its way: leave it be.
    if (this.current !== current || this.#token !== token || this.#pauseEpoch !== epoch) return
    if (asleep || !autoplay) {
      if (this.current === current) this.stop()
      return
    }
    await upnext.load()
    if (this.current !== current || this.#token !== token || this.#pauseEpoch !== epoch) return
    const next = this.#nextQueueItem(snapshot)
    if (next) {
      await this.playItem(next)
      return
    }
    const fallback = await this.#fallback(current, current.what, token)
    if (this.current !== current || this.#token !== token || this.#pauseEpoch !== epoch) return
    if (fallback) await this.#start(fallback)
    else if (this.current === current) this.stop()
  }

  /** Stop and unload, reporting progress first. */
  stop(): void {
    this.#token += 1
    this.#sync()
    this.#report()
    // Put away on purpose: nothing to bring back after a reload.
    writeKept(null)
    this.#unload()
  }

  // ── what the player reports ──────────────────────────────────────────

  /** The clock moved. */
  #tick(): void {
    const audio = this.#audio
    if (!audio || !this.current) return
    // A phone slows the page's own clocks to a crawl while it is locked, but
    // keeps telling it where playback is: the sleep timer looks here too.
    sleep.check()
    this.#tellReading()
    const ms = audio.positionMs
    this.positionMs = ms
    this.#second = Math.floor(ms / 1000)
    // A player that runs itself reports for itself; only this device's note of
    // the place is the page's.
    if (audio.runsItself) {
      if (!audio.ended && ms !== this.#keptMs) this.#keep(this.current, ms, Date.now())
      return
    }
    if (this.playing && !audio.seeking) {
      if (this.#heardFrom === null) {
        this.#heardFrom = ms
        this.#heardTo = ms
      } else if (ms >= this.#heardTo && ms - this.#heardTo <= GAP_MS) {
        this.#heardTo = ms
      } else {
        // A jump that was not announced: what came before it ends where it was.
        this.#unsent = true
        this.#report({ at: this.#heardTo })
        this.#heardFrom = ms
        this.#heardTo = ms
      }
      this.#unsent = true
      // A reading's place is a sentence, worth writing down less often.
      const every = this.current.reading ? READING_PLACE_MS : REPORT_EVERY_MS
      if (Date.now() - this.#lastSentAt >= every) this.#report({ carryOn: true })
    }
    this.#showPosition()
  }

  /** Read where the player is, for a report that cannot wait for the next tick. */
  #sync(): void {
    const audio = this.#audio
    if (!audio || !this.current) return
    this.positionMs = audio.positionMs
    if (!audio.runsItself) this.#extend(this.positionMs)
  }

  /** The recording's length became known or changed. */
  #measured(): void {
    const ms = this.#audio?.durationMs ?? 0
    if (ms > 0) this.durationMs = ms
  }

  /** Sound is coming out, and a video's stops. */
  #started(): void {
    video.pause()
    this.playing = true
    this.buffering = false
    this.#wanted = true
    this.#lastSentAt = Date.now()
    // A skip's stream has begun: the next skip counts from where it plays.
    this.#skipFrom = null
    this.#tellReading(true)
  }

  #paused(): void {
    const audio = this.#audio
    this.playing = false
    this.#wanted = false
    this.#tellReading(true)
    // At the end `pause` comes first, and `ended` reports the whole of it.
    if (!audio || audio.ended || !this.current) return
    this.positionMs = audio.positionMs
    if (audio.runsItself) {
      this.#keep(this.current, this.positionMs, Date.now())
      return
    }
    this.#extend(this.positionMs)
    this.#report()
  }

  /** A jump the player made without being asked: the stretch ends where it was. */
  #seeking(): void {
    // The store's own place, which is no older than what the player last said.
    if (this.#heardFrom !== null) this.#report({ at: this.positionMs })
  }

  #seeked(): void {
    if (this.#audio) {
      this.positionMs = this.#audio.positionMs
      this.#second = Math.floor(this.positionMs / 1000)
    }
    this.#showPosition()
  }

  #showPosition(): void {
    this.#audio?.showPosition(this.positionMs, this.durationMs, this.speed)
  }

  async #ended(): Promise<void> {
    const current = this.current
    if (!current) return
    const token = this.#token
    const epoch = this.#pauseEpoch
    const snapshot = this.#queueSnapshot(current.what)
    this.playing = false
    this.#wanted = false
    const end = this.durationMs > 0 ? this.durationMs : this.positionMs
    this.positionMs = end
    // The sleep timer was waiting for this one to end: it stays where it
    // finished, and nothing after it starts.
    const asleep = sleep.takeEnd()
    const autoplay = upnext.settings?.autoplay ?? true
    // A player that runs itself has said so already: only waited for.
    if (this.#audio?.runsItself) {
      writeKept(null)
      await this.#audio.flush()
    } else {
      await this.#reportFinished(current, end)
    }
    // Something else was started while the report was on its way.
    if (this.current !== current || this.#token !== token || this.#pauseEpoch !== epoch) return
    if (asleep || !autoplay) {
      if (current.fromQueue && !asleep) this.stop()
      return
    }
    // Reloaded after the report: a finish may have removed the entry and
    // topped Up Next up from Recommended, and the next choice must see that.
    await upnext.load()
    if (this.current !== current || this.#token !== token || this.#pauseEpoch !== epoch) return
    const next = this.#nextQueueItem(snapshot)
    if (next) {
      await this.playItem(next)
      return
    }
    const fallback = await this.#fallback(current, current.what, token)
    if (this.current !== current || this.#token !== token || this.#pauseEpoch !== epoch) return
    if (fallback) {
      await this.#start(fallback)
      return
    }
    if (current.fromQueue) this.stop()
  }

  /** Up Next as it stands before a finish: what follows `what`, and what was already there. */
  #queueSnapshot(what: ContentRef): QueueSnapshot {
    const refs = new Set(upnext.items.map((i) => refKey(i.entry.what)))
    const at = upnext.items.findIndex((i) => refKey(i.entry.what) === refKey(what))
    const after = at >= 0 ? upnext.items[at + 1] : undefined
    return {
      inQueue: at >= 0,
      successor: after ? refKey(after.entry.what) : null,
      refs,
    }
  }

  /** What follows the snapshot in the reloaded Up Next, past episodes still downloading. */
  #nextQueueItem(snapshot: QueueSnapshot): QueueItem | null {
    if (snapshot.inQueue) {
      if (snapshot.successor) {
        const at = upnext.items.findIndex((i) => refKey(i.entry.what) === snapshot.successor)
        if (at >= 0) {
          const found = this.#playableAt(at)
          if (found) return found
        }
      }
      // The finish may have queued something new -- Recommended, by autofill.
      for (let at = 0; at < upnext.items.length; at++) {
        if (snapshot.refs.has(refKey(upnext.items[at]!.entry.what))) continue
        const found = this.#playableAt(at)
        if (found) return found
      }
      return null
    }
    return this.#playableAt(0)
  }

  /** The first entry at or after `start` that can be played now. */
  #playableAt(start: number): QueueItem | null {
    for (let at = start; at < upnext.items.length; at++) {
      const item = upnext.items[at]!
      if (item.play || !item.story?.media) return item
    }
    return null
  }

  /** Start something the fallback tree chose: a file in the player or an article read aloud. */
  async #start(target: NextPlay): Promise<void> {
    if (target.kind === 'listen') {
      const what = target.item.entry.what
      await this.#listen(target.item, upnext.isQueued(what))
      return
    }
    await this.play({ ...target.request, fromQueue: upnext.isQueued(target.request.what) })
  }

  /** Whether a lookup that began for `current` may still start what it found. */
  #still(current: PlayRequest | null, token: number): boolean {
    return this.#token === token && (current === null || this.current === current)
  }

  /**
   * What to play when Up Next has nothing next, in order: the best of
   * Recommended, then the next episode of the same show or the latest thing
   * in the Feed that can be played.
   */
  async #fallback(
    current: PlayRequest | null,
    what: ContentRef,
    token: number,
  ): Promise<NextPlay | null> {
    const recommended = await this.#recommendedTarget(current, what, token)
    if (recommended) return recommended
    if (!this.#still(current, token)) return null
    return await this.#feedTarget(current, what, token)
  }

  /** The first item in Recommended (best first) that can be played now. */
  async #recommendedTarget(
    current: PlayRequest | null,
    what: ContentRef,
    token: number,
  ): Promise<NextPlay | null> {
    const picked = await this.#pickRecommended(current, what, token)
    if (picked) return picked
    if (!this.#still(current, token)) return null
    await upnext.loadRecommended()
    if (!this.#still(current, token)) return null
    return await this.#pickRecommended(current, what, token)
  }

  async #pickRecommended(
    current: PlayRequest | null,
    what: ContentRef,
    token: number,
  ): Promise<NextPlay | null> {
    const currentId = what.type === 'story' ? what.id : null
    for (const rec of upnext.recommended) {
      const story = rec.story
      const ref: ContentRef = { type: 'story', id: story.id }
      if (
        rec.queued ||
        upnext.isQueued(ref) ||
        story.id === currentId ||
        story.read ||
        story.expired ||
        upnext.progressOf(ref)?.finished
      ) {
        continue
      }
      const target = await this.#storyTarget(story, rec.sourceTitle, current, token)
      if (!this.#still(current, token)) return null
      if (target) return target
    }
    return null
  }

  /** The next episode of the show, else the latest playable podcast or Feed story. */
  async #feedTarget(
    current: PlayRequest | null,
    what: ContentRef,
    token: number,
  ): Promise<NextPlay | null> {
    const story = await this.#storyFor(what, current, token)
    if (!this.#still(current, token)) return null
    if (story?.media) {
      const [page, show] = await Promise.all([
        api.stories({ sources: [story.sourceId], limit: 500 }).catch(() => null),
        this.#sourceQuietly(story),
      ])
      if (!this.#still(current, token)) return null
      const next = page ? nextEpisode(page.stories, story) : null
      if (next) {
        const target = await this.#storyTarget(
          next,
          show ? sourceLabel(show) : '',
          current,
          token,
          show,
        )
        if (!this.#still(current, token)) return null
        if (target) return target
      }
    }
    let page
    try {
      page = await api.stories({ unreadOnly: true, limit: 500 })
    } catch {
      return null
    }
    if (!this.#still(current, token)) return null
    const currentId = what.type === 'story' ? what.id : null
    const when = (s: Story) => {
      const at = Date.parse(s.publishedAt)
      return Number.isFinite(at) ? at : 0
    }
    const stories = page.stories
      .filter((s) => s.id !== currentId && !s.read && !s.expired)
      .sort((a, b) => when(b) - when(a) || b.id.localeCompare(a.id))
    // A podcast episode that is already downloaded comes before an article.
    for (const s of stories) {
      if (!s.media || !s.files?.media) continue
      const show = await this.#sourceQuietly(s)
      if (!this.#still(current, token)) return null
      const target = await this.#storyTarget(s, show ? sourceLabel(show) : '', current, token, show)
      if (!this.#still(current, token)) return null
      if (target) return target
    }
    for (const s of stories) {
      if (s.media) continue
      const show = await this.#sourceQuietly(s)
      if (!this.#still(current, token)) return null
      const target = await this.#storyTarget(s, show ? sourceLabel(show) : '', current, token, show)
      if (!this.#still(current, token)) return null
      if (target) return target
    }
    return null
  }

  /** What `what` is, from the Feed, Up Next, Recommended or the service. */
  async #storyFor(
    what: ContentRef,
    current: PlayRequest | null,
    token: number,
  ): Promise<Story | null> {
    if (what.type !== 'story') return null
    const known =
      feed.stories.find((s) => s.id === what.id) ??
      upnext.itemFor(what)?.story ??
      upnext.recommended.find((r) => r.story.id === what.id)?.story
    if (known) return known
    try {
      const story = await api.story(what.id)
      if (!this.#still(current, token)) return null
      return story
    } catch {
      return null
    }
  }

  /**
   * How to play `story`: its downloaded recording, or its article read aloud.
   * `null` when it is an episode with no file to play yet, or its file is
   * known to be gone.
   */
  async #storyTarget(
    story: Story,
    sourceTitle: string,
    current: PlayRequest | null,
    token: number,
    show?: NewsSource | null,
  ): Promise<NextPlay | null> {
    if (story.media && !story.files?.media) return null
    const file = story.media ? story.files?.media : story.files?.audio
    if (!file) {
      return { kind: 'listen', item: storyItem(story, sourceTitle) }
    }
    await upnext.checkLinks([file])
    if (!this.#still(current, token)) return null
    if (upnext.linkedFile(file) === null) return null
    const source = show === undefined ? await this.#sourceQuietly(story) : show
    if (!this.#still(current, token)) return null
    const ref: ContentRef = { type: 'story', id: story.id }
    const progress = upnext.progressOf(ref)
    const started = !!progress && !progress.finished && (progress.positionMs ?? 0) > 0
    const request = playRequestForEpisode(
      story,
      sourceTitle || (source ? sourceLabel(source) : ''),
      isPodcastSource(source) ? source?.podcast : null,
      source?.icon ? mediaUrl(source.icon) : null,
      started,
    )
    return request ? { kind: 'play', request } : null
  }

  /** The sleep timer's fade: the player at `level` of the chosen volume. */
  #fade(level: number): void {
    const audio = this.#audio
    if (!audio || audio.runsItself) return
    audio.setVolume(Math.min(1, Math.max(0, this.volume * level)))
  }

  #failed(failure: AudioFailure): void {
    const audio = this.#audio
    const current = this.current
    if (!audio || !current) return
    // The system would not start it: nothing is wrong with the file.
    if (failure.reason === 'refused') {
      this.playing = false
      this.buffering = false
      this.error = failure.message
      return
    }
    // Not a kind of file the phone's player can play: the page's can, from the
    // same place.
    if (failure.reason === 'unsupported' && audio.runsItself && this.#players) {
      this.#players.cannot(current.fileId)
      void this.#play({ ...current, startMs: this.positionMs }, this.#wanted)
      return
    }
    // Brought back after a reload, and its file will not load: let go of
    // without a word, as if it had not come back.
    if (this.#restored) {
      this.#token += 1
      writeKept(null)
      this.#unload()
      return
    }
    this.playing = false
    this.buffering = false
    this.error = failure.message
    // A reading: the server says why it could not go on, if it could not --
    // no voice, nothing to read -- and otherwise the connection went, which
    // play picks up from the sentence it was at (`resume`).
    const reading = current.reading
    if (reading) {
      this.error = 'Reading stopped. Press play to continue.'
      void fetchTimeline(reading.stream).then((line) => {
        if (this.current === current && line?.error) this.error = line.error
      })
      return
    }
    // An episode whose file cannot be found -- trashed or deleted in Files --
    // is fetched again rather than left saying it cannot be read.
    const what = current.what
    if (what.type === 'story' && failure.reason === 'read') {
      void api
        .story(what.id)
        .then((story) => {
          if (this.current !== current || !story.media) return
          this.error = 'This download is missing, so Jatayu is getting it again.'
          void upnext.download(what.id)
        })
        .catch(() => {})
    }
  }

  #rated(): void {
    const audio = this.#audio
    if (audio && this.current && Math.abs(audio.speed - this.speed) > 0.001) {
      this.speed = audio.speed
    }
  }

  // ── progress ─────────────────────────────────────────────────────────

  #resetStretch(): void {
    this.#heardFrom = null
    this.#heardTo = 0
  }

  /** Carry the open stretch forward to `ms`, when it is where playing has got to. */
  #extend(ms: number): void {
    if (this.#heardFrom !== null && ms >= this.#heardTo && ms - this.#heardTo <= GAP_MS) {
      this.#heardTo = ms
    }
  }

  /** End the stretch at `ms` and answer it, when it was long enough to count. */
  #takeStretch(ms: number): Span | null {
    this.#extend(ms)
    const from = this.#heardFrom
    this.#heardFrom = null
    return from !== null && this.#heardTo - from >= MIN_HEARD_MS
      ? { startMs: from, endMs: this.#heardTo }
      : null
  }

  /**
   * Report where it is and what was played since the last report, when
   * anything has been played or moved. `at` is where the stretch ends when
   * that is not where the position says -- before an announced jump the
   * element has already moved on. `carryOn` starts the next stretch here, for
   * a report in the middle of playing; every other report ends it, and the
   * next tick begins one. Nothing for a player that runs itself.
   */
  #report(options: { at?: number; carryOn?: boolean } = {}): void {
    const current = this.current
    if (!current || !this.#unsent) return
    if (this.#audio?.runsItself) {
      this.#unsent = false
      return
    }
    // A reading's place is a sentence, not a time in one stream of it.
    if (current.reading) {
      this.#unsent = false
      this.#reportReading(current)
      return
    }
    const position = options.at ?? this.positionMs
    const heard = this.#takeStretch(position)
    if (options.carryOn && this.playing) {
      this.#heardFrom = this.positionMs
      this.#heardTo = this.positionMs
    }
    this.#unsent = false
    void this.#queue(current, position, heard, false)
  }

  /** The end, said so: from the end of the recording, or a button. */
  #reportFinished(current: PlayRequest, position: number): Promise<unknown> {
    if (current.reading) {
      this.#unsent = false
      // An article heard to the end, as Listen on the desktop reports it --
      // after any word on where it was, so the end is the last thing said.
      if (current.reading.source.type !== 'story') return Promise.resolve()
      return this.#send({ what: current.what, mode: 'listen', finished: true })
    }
    const heard = this.#takeStretch(position)
    this.#unsent = false
    return this.#queue(current, position, heard, true)
  }

  /** Send a report after the one before it, so the service sees them in order. */
  #queue(
    current: PlayRequest,
    position: number,
    heard: Span | null,
    finished: boolean,
  ): Promise<unknown> {
    const duration = this.durationMs > 0 ? this.durationMs : (current.durationMs ?? null)
    const progress: ProgressReport = {
      what: current.what,
      mode: current.kind === 'video' ? 'watch' : 'listen',
      positionMs: position,
      durationMs: duration,
      heard,
      ...(finished ? { finished: true } : {}),
    }
    // Kept on this device as it is told, so a page that goes before the
    // report arrives still comes back here. Finished, there is nothing to
    // come back to: what plays next is kept as it loads.
    if (finished) writeKept(null)
    else this.#keep(current, position, Date.now())
    return this.#send(progress)
  }

  /** One report, after every one before it. */
  #send(progress: ProgressReport): Promise<unknown> {
    this.#lastSentAt = Date.now()
    this.#sending = this.#sending.then(() => upnext.report(progress)).catch(() => {})
    return this.#sending
  }

  /** Write down what is loaded, at `position` as of `at`, for `restore`. Never a reading. */
  #keep(current: PlayRequest, position: number, at: number): void {
    if (current.reading) return
    this.#keptMs = position
    writeKept({
      what: current.what,
      fileId: current.fileId,
      kind: current.kind,
      fromQueue: !!current.fromQueue,
      positionMs: Math.max(0, Math.round(position)),
      at,
    })
  }

  /**
   * Write down the sentence a reading of an article is at (web access), so
   * the next Listen picks it up there: the one the stream's timeline says is
   * playing. A mail thread's briefing and a brief keep no place.
   */
  #reportReading(current: PlayRequest): void {
    const reading = current.reading
    if (!reading || reading.source.type !== 'story') return
    const what = current.what
    const ms = this.#audio?.positionMs ?? 0
    const kept = this.#timeline?.stream === reading.stream ? this.#timeline.line : null
    if (kept || Date.now() - this.#timelineAskedAt < READING_PLACE_MS) {
      void this.#send({
        what,
        mode: 'listen',
        sentence: kept ? sentenceAt(kept, ms) : reading.from,
      })
      return
    }
    // No word from the server yet on this stream: asked once, and not again
    // for a while -- the sentence it began at will do until then.
    this.#timelineAskedAt = Date.now()
    this.#lastSentAt = Date.now()
    this.#sending = this.#sending
      .then(async () => {
        const line = await fetchTimeline(reading.stream)
        const sentence = line ? sentenceAt(line, ms) : reading.from
        await upnext.report({ what, mode: 'listen', sentence })
      })
      .catch(() => {})
  }

  /**
   * Where to start `request`: where it was left, unless it was finished or
   * nearly; else past the show's intro, when it has one to skip.
   */
  async #resumeAt(request: PlayRequest): Promise<number> {
    const intro = request.introMs && request.introMs > 0 ? request.introMs : 0
    const stored = await upnext.lookup(request.what)
    if (!stored || stored.finished) return intro
    const at = stored.positionMs ?? 0
    if (at <= 0) return intro
    const length = request.durationMs ?? stored.durationMs ?? 0
    return length > 0 && at >= length - NEAR_END_MS ? intro : at
  }

  // ── what comes next ──────────────────────────────────────────────────

  /**
   * The next thing the queue can play after `what`: past an episode still
   * being downloaded, which cannot be played yet and is not worth stopping
   * for.
   */
  #nextOf(what: ContentRef | null): QueueItem | null {
    let next = upnext.after(what)
    // Bounded by the queue's length: a ring cannot be walked forever.
    for (let i = 0; next && i < upnext.items.length; i++) {
      if (next.play || !next.story?.media) return next
      next = upnext.after(next.entry.what)
    }
    return null
  }

  /** The show an episode belongs to: its own speed, and its picture. */
  async #showOf(item: QueueItem): Promise<{ speed: number | null; artwork: string | null }> {
    const story = item.story
    return showLook(story ? await this.#sourceOf(story) : null)
  }

  /** Where a story is from. The Feed may not have been opened yet, and a show's speed is in its sources. */
  async #sourceOf(story: Story): Promise<NewsSource | null> {
    if (feed.sources.length === 0) await feed.refreshSources()
    return feed.sourceOf(story)?.source ?? null
  }

  /**
   * `#sourceOf`, for what nobody pressed anything for (`restore`): read
   * without the Feed's store, which says so when it cannot, and so without a
   * word -- the show's speed and picture are then left out.
   */
  async #sourceQuietly(story: Story): Promise<NewsSource | null> {
    const known = feed.sourceOf(story)?.source
    if (known) return known
    try {
      const sources = await api.newsSources()
      return sources.find((s) => s.source.id === story.sourceId)?.source ?? null
    } catch {
      return null
    }
  }

  // ── told ahead ───────────────────────────────────────────────────────

  /**
   * Tell a player that runs itself what plays after this: the page may be
   * asleep when it is due. Only looked up; nothing is started or written. A
   * newer call retires an older one. Called as things change; nothing for the
   * page's own player.
   */
  async replan(): Promise<void> {
    const run = ++this.#planRun
    const audio = this.#audio
    const current = this.current
    const token = this.#token
    if (!audio?.runsItself || !current) return
    const stale = () =>
      run !== this.#planRun ||
      token !== this.#token ||
      this.current !== current ||
      this.#audio !== audio
    let next: AudioTrack[]
    try {
      next = await this.#upcoming(current, token, stale)
    } catch {
      return
    }
    if (!stale()) audio.plan({ next })
  }

  /**
   * What would play after `current`, as far as it is files with sound: Up
   * Next's order, stopping at the first article or film, else what the
   * fallback tree finds.
   */
  async #upcoming(
    current: PlayRequest,
    token: number,
    stale: () => boolean,
  ): Promise<AudioTrack[]> {
    if (!(upnext.settings?.autoplay ?? true)) return []
    let item = this.#nextOf(current.what)
    if (!item) {
      const found = await this.#fallback(current, current.what, token)
      if (stale() || found?.kind !== 'play' || found.request.kind !== 'audio') return []
      const fromQueue = upnext.isQueued(found.request.what)
      return [await this.#planned({ ...found.request, fromQueue })]
    }
    const tracks: AudioTrack[] = []
    const seen = new Set([refKey(current.what)])
    while (tracks.length < PLAN_MOST && item?.play?.kind === 'audio') {
      const key = refKey(item.entry.what)
      if (seen.has(key)) break
      seen.add(key)
      const show = item.story ? await this.#sourceQuietly(item.story) : null
      if (stale()) return []
      tracks.push(await this.#planned(itemRequest(item, item.play, showLook(show))))
      item = this.#nextOf(item.entry.what)
    }
    return tracks
  }

  /** `request` as a track to be started later, from where `play` would start it. */
  async #planned(request: PlayRequest): Promise<AudioTrack> {
    const start = request.startMs ?? (await this.#resumeAt(request))
    const track = this.#trackOf(request, start, request.speed ?? this.#deviceSpeed)
    return { ...track, skips: await this.#adsOf(request.what) }
  }

  /** The ads of `what` to be stepped over by themselves: none when the setting is off. */
  async #adsOf(what: ContentRef): Promise<Span[]> {
    const settings = upnext.settings
    if (what.type !== 'story' || !settings?.skipAds || settings.topics === false) return []
    const story = await api.story(what.id).catch(() => null)
    return (story?.topics?.ads ?? []).map(({ startMs, endMs }) => ({ startMs, endMs }))
  }

  // ── an article, heard ────────────────────────────────────────────────

  async #listen(item: QueueItem, fromQueue = true): Promise<void> {
    const what = item.entry.what
    if (what.type !== 'story') return
    if (!listening.available) {
      // Nowhere to say it aloud: it can still be read.
      if (handedOver('feed', `story:${what.id}`)) return
      if (await app.goTo('feed')) await feed.open(what.id)
      return
    }
    // In a browser this player reads it, from where it was left, and Up
    // Next goes on after it.
    if (listening.streamed) {
      await this.playListen(
        { type: 'story', storyId: what.id },
        item.entry.title,
        undefined,
        fromQueue,
      )
      return
    }
    // What was playing is put down first; Listen's own start would pause it,
    // but the report should be sent and the file let go of.
    this.stop()
    this.#listened = what
    await listening.start({ type: 'story', storyId: what.id }, item.entry.title)
  }

  /** Listen is starting: the media pauses, and a session not the queue's ends the queue's claim. */
  #listenStarting(source: ListenSource): void {
    this.#pauseEpoch += 1
    if (this.playing) this.pause()
    const mine = this.#listened
    if (mine && !(source.type === 'story' && mine.type === 'story' && source.storyId === mine.id)) {
      this.#listened = null
    }
  }

  /**
   * Listen read to the end: the article is heard -- however it was started,
   * so the next Listen of it begins at the top again rather than at the last
   * place written down -- and, when it was Up Next's, the queue goes on.
   */
  async #listenEnded(source: ListenSource): Promise<void> {
    // Whether or not it was Up Next's, a reading heard to its end is the end
    // a sleep timer set to "when this one ends" waits for.
    const asleep = sleep.takeEnd()
    const queued = this.#listened
    this.#listened = null
    if (source.type !== 'story') return
    const what: ContentRef = { type: 'story', id: source.storyId }
    const mine = queued?.type === 'story' && queued.id === source.storyId
    const token = this.#token
    const epoch = this.#pauseEpoch
    const snapshot = this.#queueSnapshot(what)
    const autoplay = upnext.settings?.autoplay ?? true
    await upnext.report({ what, mode: 'listen', finished: true })
    // Something was started while the report was on its way.
    if (
      !mine ||
      this.current ||
      listening.active ||
      this.#token !== token ||
      this.#pauseEpoch !== epoch
    ) {
      return
    }
    if (asleep || !autoplay) return
    await upnext.load()
    if (this.current || listening.active || this.#token !== token || this.#pauseEpoch !== epoch) {
      return
    }
    const next = this.#nextQueueItem(snapshot)
    if (next) {
      await this.playItem(next)
      return
    }
    const fallback = await this.#fallback(null, what, token)
    if (this.current || listening.active || this.#token !== token || this.#pauseEpoch !== epoch) {
      return
    }
    if (fallback) await this.#start(fallback)
  }

  // ── a conversation ───────────────────────────────────────────────────

  /**
   * What is being heard or watched, for the screen the assistant is told
   * about: the media's thing with where it has got to and whether it is
   * paused, or -- when Listen is reading a story aloud and nothing is
   * playing -- the story and whether it is paused, with no position. `null`
   * when there is nothing, and for what Listen reads that is not content: a
   * mail thread, a brief.
   *
   * Asks the player for the position rather than `positionMs`, which
   * moves four times a second and would have every screen redrawn with it;
   * `#second` is what asks to be asked again.
   */
  playingAt(): PlayingAt | null {
    void this.#second
    const current = this.current
    // A reading in this player (web access): an article, with no position
    // in it to give; an email's briefing or a brief is not anything the
    // assistant could look up by what it is.
    if (current?.reading) {
      if (current.reading.source.type !== 'story') return null
      return { what: current.what, paused: !this.playing }
    }
    const source = listening.active ? listening.source : null
    const story = source?.type === 'story' ? source : null
    // Whatever is making a sound is what is playing: each starting pauses the
    // other, so only a story Listen has paused or been paused can be beside
    // media that is loaded.
    if (current && (this.playing || !story)) {
      const audio = this.#audio
      const duration = this.durationMs > 0 ? this.durationMs : (current.durationMs ?? null)
      return {
        what: current.what,
        positionMs: audio ? audio.positionMs : this.positionMs,
        durationMs: duration,
        // `pause()` is answered at once by the player and a moment later by
        // what clears `playing`.
        paused: !this.playing || !!audio?.paused,
      }
    }
    if (story) {
      // Paused for a conversation: the shell is told, and says so a moment later.
      const held = this.#held?.listen
      const paused = listening.state === 'paused' || (!!held && listening.isReading(held))
      return { what: { type: 'story', id: story.storyId }, paused }
    }
    return null
  }

  /**
   * A voice session is starting: whatever is playing -- the media, a story
   * Listen reads aloud -- is paused, and remembered so that it can be picked
   * up. Asked before the screen is described to the session, so it says
   * paused.
   */
  pauseForVoice(): void {
    // A video too, in help or wherever one is linked to. It is not picked up
    // again: whoever was watching it is still in front of its Play button.
    video.pause()
    this.#pauseEpoch += 1
    const media = this.playing && this.current ? this.current.what : null
    const reading = listening.active && listening.state !== 'paused' ? listening.source : null
    if (media) this.pause()
    if (reading) listening.pause()
    // Nothing playing leaves what is held already: a conversation that was cut
    // off and carried on gives back what the first one paused.
    if (media || reading) this.#held = { media, listen: reading }
  }

  /** What is held was paused for dictation, not for a conversation. */
  #heldForDictation = false

  /** Dictation has begun, or is over: as for a conversation. */
  #dictating(on: boolean): void {
    if (on) {
      this.#pauseEpoch += 1
      if (this.#held) return
      this.pauseForVoice()
      // In the app dictating ends a reading (`dictation_start` stops it: the
      // two cannot share a phone's audio), so only one streamed through this
      // page's own player is still there to pick up afterwards.
      const held = this.#held as { media: ContentRef | null; listen: ListenSource | null } | null
      if (held && held.listen && !listening.streamed) {
        this.#held = held.media ? { media: held.media, listen: null } : null
      }
      this.#heldForDictation = this.#held !== null
    } else if (this.#heldForDictation) {
      this.#heldForDictation = false
      this.resumeAfterVoice()
    }
  }

  /**
   * The voice session is over: pick up what it paused, if Settings → Feed
   * says to and nothing else has taken its place -- not what was stopped
   * meanwhile, nor what somebody started or restarted by hand. `pickUp` is
   * false when there is to be nothing to carry on, as at a lock.
   */
  resumeAfterVoice(pickUp = true): void {
    const held = this.#held
    this.#held = null
    if (!held || !pickUp || !(upnext.settings?.resumeAfterVoice ?? true)) return
    if (held.media && this.current && this.isCurrent(held.media) && !this.playing) this.resume()
    const reading = held.listen
    if (reading && listening.isReading(reading) && listening.state === 'paused') listening.resume()
  }

  /**
   * A video is playing, in help or wherever one is linked to: nothing else is
   * heard over it, and what was put down for a conversation is not picked up
   * on top of it when that ends.
   */
  makeWayForVideo(): void {
    this.#held = null
    this.#heldForDictation = false
    if (this.playing) this.pause()
    if (listening.active) listening.stop()
  }

  // ── lifetime ─────────────────────────────────────────────────────────

  /** Write down where it is, and wait for every report on its way. */
  async #flush(): Promise<void> {
    this.#sync()
    this.#report()
    await Promise.all([this.#sending, this.#audio?.flush()])
  }

  /**
   * The vault locked: nothing can be written, and nothing is held. What was
   * loaded stays written down on this device (`restore`) -- ids and a place,
   * nothing the lock exists to put away -- so the unlock brings it back.
   */
  #lock(): void {
    this.#token += 1
    this.#unsent = false
    this.#listened = null
    this.#held = null
    this.#heldForDictation = false
    this.#unload()
    this.#sending = Promise.resolve()
  }

  /** Let go of the file and put everything back to nothing. */
  #unload(): void {
    this.#skipFrom = null
    this.#skipBy = 0
    this.#restored = false
    this.#timeline = null
    this.#audio?.unload()
    this.#resetStretch()
    this.#unsent = false
    this.#wanted = false
    this.#keptMs = null
    this.current = null
    this.playing = false
    this.buffering = false
    this.positionMs = 0
    this.durationMs = 0
    this.expanded = false
    this.error = null
    this.speed = this.#deviceSpeed
  }
}

export const player = new Player()

/** Whether two readings are of the same thing. */
function sameSource(a: ListenSource, b: ListenSource): boolean {
  if (a.type === 'story') return b.type === 'story' && a.storyId === b.storyId
  if (a.type === 'mailThread') return b.type === 'mailThread' && a.threadId === b.threadId
  if (a.type === 'mailMessage') return b.type === 'mailMessage' && a.messageId === b.messageId
  return b.type === 'brief' && a.runId === b.runId
}

/**
 * What a reading is, as the player's other things are: an article is its
 * story, so Up Next and "is this playing" find it. An email's briefing or a
 * brief has no place there; it is a story nobody has, which matches nothing.
 */
function readingRef(source: ListenSource): ContentRef {
  if (source.type === 'story') return { type: 'story', id: source.storyId }
  const id =
    source.type === 'mailThread'
      ? source.threadId
      : source.type === 'mailMessage'
        ? source.messageId
        : source.runId
  return { type: 'story', id: `reading-${id}` }
}

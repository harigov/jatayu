// State for sessions done step by step: what is under way, what can be
// started, the saved one that is open, and what has been pressed and not sent.
// The page in Tasks, the screens of one session, the pill in the top bar and
// the strip on a phone are written against the public names here. Which page
// to go to is `go.ts`'s: nothing here knows of Tasks.
//
// Rules that shape it:
//
//   1. A press shows at once. It is applied here by the rules in `sitting.ts`
//      and sent when it can be: the answer replaces the copy held here, with
//      whatever is still unsent applied on top.
//   2. What waits is kept across a reload, as ids, times and numbers only. A
//      press that carries words is sent or refused at once, and never kept:
//      but for Finish, which waits in memory with what was written, on the
//      screen it was pressed on, until the vault has it.
//   3. The clock runs only while something is under way and can be seen.
//   4. What the vault holds goes at the lock.
//   5. A saved session is kept as it is changed (`change`): there is no Save.
//      What is typed here is what is shown; the vault's copy is taken only
//      while nothing here is still to be kept, and only when it was changed
//      somewhere else.

import { untrack } from 'svelte'
import { api, mobileShell } from '../api'
import { health } from '../health/health.svelte'
import { phone } from '../phone/phone.svelte'
import { holdScreen } from '../phone/screen-awake'
import { app, handle, isLocked, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { Writes } from '../store/writes'
import { currentDay } from '../today.svelte'
import { notify } from '../ui/notify.svelte'
import { audioContextClass } from '../voice/web-voice'
import {
  VaultError,
  type Act,
  type BlockSubject,
  type Did,
  type SavedSession,
  type SavedSessionId,
  type SavedStep,
  type SessionsOverview,
  type Sitting,
  type SittingFrom,
  type SittingId,
  type StampedAct,
  type SuggestedChange,
  type TaskId,
  type TodayChange,
} from '../types'
import { howto } from './howto.svelte'
import type { ChangeKind } from '../types/changes'
import {
  amountWords,
  sameFrom,
  stepPlace,
  todayExercises,
  workingAhead,
  type Intent,
  type TodayDraft,
} from './sessions'
import { act, isOpen, isWorkingSet, MAX_WARMUP_SETS, same, settle } from './sitting'

const UNSENT = 'jatayu.sessions.unsent'
const SOUND = 'jatayu.sessions.sound'
/** How long after one that failed presses are sent again, the first times and
 *  from then on. */
const RETRY_MS = [2000, 5000, 15_000]
const SOON_MS = 800
/** How long after the last change a saved session is kept. */
const KEEP_MS = 600

/** What today's sessions are made from, besides the sessions themselves. */
const MADE_FROM: ReadonlySet<ChangeKind> = new Set<ChangeKind>(['task', 'block', 'goal'])

/** A copy to change, of something that may be reactive. */
function plain<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

/** Whether a press may wait, and be written down here: one with words in it,
 *  or an answer to a tracker, may not. */
function keepable(pressed: Act): boolean {
  if (pressed.type === 'change') return false
  if (pressed.type === 'finish') return !pressed.felt
  const did = pressed.type === 'done' || pressed.type === 'fix' ? pressed.did : undefined
  return !did?.text && did?.value === undefined
}

/** Finish, with a word on how it went. */
function wordy(pressed: Act): boolean {
  return pressed.type === 'finish' && !keepable(pressed)
}

/** Which vault is open, as far as telling it from another after a lock goes.
 *  Nothing where it can't be told: in a browser, on a computer that holds
 *  several people's. */
function vaultId(): string {
  if (app.remote) return app.remote.id
  return app.onSharedServer ? '' : (app.status?.path ?? '')
}

/** Whether nothing was reached, so that what was sent can be sent again. A
 *  computer that is asleep answers with a wait that ran out, which is
 *  `network` and not `unreachable`. */
function unreached(e: unknown): boolean {
  return !(e instanceof VaultError) || e.code === 'unreachable' || e.code === 'network'
}

/** A list written for once, as far as telling it from another goes. */
function listKey(from: SittingFrom): string {
  if (from.type !== 'steps') return ''
  return JSON.stringify([from.name, from.rounds ?? 1, ...from.steps.map((s) => s.what)])
}

function unsent(): StampedAct[] {
  try {
    const held: unknown = JSON.parse(localStorage.getItem(UNSENT) ?? '[]')
    return Array.isArray(held) ? (held as StampedAct[]) : []
  } catch {
    return []
  }
}

/** Its own among every device's, so that a press sent twice counts once. */
function newOp(): string {
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`
}

/** What its steps say, to tell whether any of them is new. */
function stepWords(sitting: Sitting | undefined): string {
  return JSON.stringify([
    sitting?.exercises?.map((e) => e.name) ?? [],
    sitting?.steps.map((s) => s.what) ?? [],
  ])
}

function hidden(): boolean {
  return globalThis.document?.visibilityState === 'hidden'
}

/** What of `saved` can be kept: a name, and at least one step that says
 *  something. A step still blank stays on the screen and not in the vault. */
function toKeep(saved: SavedSession): SavedSession | null {
  const steps = saved.steps.filter((s) => s.rest || s.what.trim())
  if (!saved.name.trim() || !steps.some((s) => !s.rest)) return null
  return {
    ...plain(saved),
    name: saved.name.trim(),
    steps: plain(steps),
    rounds: saved.rounds || 1,
  }
}

/** One of them without when it was written, to tell two copies apart. */
function alike({ name, look, rounds, steps }: SavedSession): Partial<SavedSession> {
  return { name, look, rounds: rounds || 1, steps: plain(steps) }
}

/** How many of `steps` read as `step` does, once the vault has trimmed them. */
function countLike(steps: SavedStep[], step: SavedStep): number {
  const read = (s: SavedStep) =>
    JSON.stringify([s.what.trim(), s.how?.trim() ?? '', s.seconds ?? 0, !!s.rest])
  const wanted = read(step)
  return steps.filter((s) => read(s) === wanted).length
}

class SessionsState {
  /** One session is on screen: in the column on the right in Tasks
   *  (`docked`), in the pane over the right edge in any other app, and as a
   *  page of its own on a phone. */
  expanded = $state(false)
  /** Which screen of it: under way, looked at before Start, being changed for
   *  today only, or the saved one itself. `list` is all of them, in the pane,
   *  where Tasks can't show its page of them. */
  place = $state<'list' | 'now' | 'ready' | 'today' | 'saved'>('now')
  /** Under way, with everything pressed here already applied. */
  open = $state.raw<Sitting[]>([])
  /** The same without what may yet be refused: a press that cannot wait. */
  #sure = $state.raw<Sitting[]>([])
  nowMs = $state(Date.now())
  overview = $state.raw<SessionsOverview | null>(null)
  loading = $state(false)
  /** One looked at before Start. */
  ready = $state.raw<{ from: SittingFrom; sitting: Sitting } | null>(null)
  /** The saved one that is open. Changed only through `change`. */
  editing = $state<SavedSession | null>(null)
  /** It has been kept, so there is something to start and to delete. */
  stored = $state(false)
  /** Presses not sent yet. */
  waiting = $state(0)
  /** Finished, with words that the vault does not have yet. They stay on
   *  screen, and are sent again until it has them. */
  #closing = $state.raw<SittingId[]>([])
  /** The vault was not reached the last time something was sent. */
  away = $state(false)
  // These three are here, and not in the screens that draw them, so that they
  // are still there when the pane turns into the column in Tasks.
  /** "Change today" asked for on this one under way, not on one looked at. */
  changing = $state.raw<{ intent: Intent; id: SittingId } | null>(null)
  /** What is on the change screen and not used yet. */
  draft = $state<TodayDraft | null>(null)
  /** The one being finished early. */
  finishing = $state<SittingId | null>(null)

  #chosen = $state<SittingId | null>(null)
  /** What was typed or stepped to before Done, with the step it is for, so
   *  that the next one starts from what it asks for. */
  #entered = $state.raw<{ sitting: SittingId; step: number; did: Did; answer: string } | null>(null)
  /** How it went, said at the end and not taken by the vault yet. */
  #ending = $state.raw<{ sitting: SittingId; effort: number | null; felt: string } | null>(null)
  /** The lists saved from here already: again would save a second one. */
  #kept = $state.raw<string[]>([])
  #soundOn = $state(globalThis.localStorage?.getItem(SOUND) !== 'off')
  /** What the vault last answered with, ended ones too until the next list. */
  #answered = new Map<SittingId, Sitting>()
  #held: StampedAct[] | null = null
  /** A Finish with words that was still waiting when the vault locked, and
   *  which vault it is for: its screen said it would be saved. */
  #owed: { to: string; acts: StampedAct[] } | null = null
  #sending = new Map<SittingId, Promise<void>>()
  #writes = new Writes()
  #loads = latest()
  #looks = latest()
  /** Moved on by the lock, so that no answer lands after it. */
  #era = 0
  #ticking: ReturnType<typeof setInterval> | null = null
  #alarm: ReturnType<typeof setTimeout> | null = null
  #retry: ReturnType<typeof setTimeout> | null = null
  /** How many times in a row nothing was reached. */
  #missed = 0
  #soon: ReturnType<typeof setTimeout> | null = null
  /** What was changed in the saved one and not kept yet. */
  #unkept = false
  #keeping: ReturnType<typeof setTimeout> | null = null
  /** The open one as the vault was last seen to have it. */
  #seen: SavedSession | null = null
  /** The saves of saved sessions, sent one after another. */
  #saves: Promise<unknown> = Promise.resolve()
  #saving = 0
  #audio: AudioContext | null = null

  constructor() {
    app.onLock(() => this.#reset())
    app.onFlush(() => this.#flush())
    app.keepAwakeWhile(() => this.expanded && !!this.front?.clock && !this.front.pausedAt)
    globalThis.window?.addEventListener?.('online', () => void this.#sendAll())
    globalThis.document?.addEventListener?.('visibilitychange', () => {
      this.#recompute()
      if (hidden()) return
      void this.#sendAll()
      // A phone comes back to what was pressed on its lock screen meanwhile.
      if (this.open.length > 0) void this.refresh()
    })
    // What is under way belongs in the bar as soon as the vault is open, and
    // after midnight it is another day's sessions.
    $effect.root(() => {
      // A phone's browser keeps the screen on while a clock runs: nothing
      // rings there once it locks. The app rings, and needs no help.
      const lit = $derived(!mobileShell && phone.on && !!this.front?.clock && !this.front.pausedAt)
      $effect(() => {
        if (lit) return holdScreen()
      })
      $effect(() => {
        currentDay()
        if (app.screen === 'main') untrack(() => void this.refresh())
      })
    })
  }

  /** The one in the bar, the pane and on the lock screen. */
  get front(): Sitting | null {
    return this.open.find((s) => s.id === this.#chosen) ?? this.open[0] ?? null
  }

  /** The one in front as a lock screen is to show it. Whatever is pressed there
   *  goes by what it says, so it says nothing that may be taken back. */
  get standing(): Sitting | null {
    return this.#sure.find((s) => s.id === this.front?.id) ?? this.#sure[0] ?? null
  }

  /** A soft sound when a rest or a timed step ends. This browser's own. */
  get soundOn(): boolean {
    return this.#soundOn
  }
  set soundOn(on: boolean) {
    this.#soundOn = on
    localStorage.setItem(SOUND, on ? 'on' : 'off')
  }

  // ── the pane ─────────────────────────────────────────────────────────

  /** Tasks has a column on the right for what is opened, and a session is one
   *  of those there. */
  get docked(): boolean {
    return !phone.on && app.section === 'todo'
  }

  /** Bring up the one under way. With none there is nothing to show: see
   *  `openSessions` in `go.ts`. */
  async show(): Promise<void> {
    const up = this.front?.id
    if (up) this.bring(up)
    await this.refresh()
    // One that was up already and shut while that was read stays shut.
    if (!up && this.front && !this.expanded) this.bring(this.front.id)
  }

  close(): void {
    this.#looks.next()
    this.expanded = false
    this.ready = null
    this.finishing = null
    this.#putAway()
  }

  /** All of them, in the pane: see `openSessionsPage` in `go.ts`. */
  async showList(): Promise<void> {
    this.#looks.next()
    this.ready = null
    this.finishing = null
    this.#putAway()
    this.place = 'list'
    this.expanded = true
    await this.refresh()
  }

  bring(id: SittingId): void {
    if (this.finishing !== id) this.finishing = null
    this.#chosen = id
    this.ready = null
    this.#putAway()
    this.place = 'now'
    this.expanded = true
  }

  /** Look at one before it is started: a saved one on its own page, where it
   *  is changed too, and anything else as it would go. */
  async look(from: SittingFrom): Promise<void> {
    const going = this.open.find((s) => sameFrom(s.from, from))
    if (going) return this.bring(going.id)
    if (from.type === 'saved') return this.openSaved(from.id)
    if (await this.#preview(from)) {
      this.finishing = null
      this.#putAway()
      this.place = 'ready'
      this.expanded = true
    }
  }

  /** Change for today only the one that is open, before it is started. */
  async adjust(): Promise<void> {
    if (this.editing) {
      if (!(await this.#keepNow())) return
      const id = this.editing?.id
      if (!id || !(await this.#preview({ type: 'saved', id }))) return
    }
    if (this.ready) this.place = 'today'
  }

  /** Change for today what is left of the one in front. */
  changeToday(intent: Intent): void {
    const front = this.front
    if (!front) return
    this.#leaveToday()
    this.changing = { intent, id: front.id }
    this.place = 'today'
  }

  /** Back from there to the page it was asked for on. */
  backFromToday(): void {
    const underWay = this.changing !== null
    this.#leaveToday()
    if (underWay) {
      this.place = 'now'
      return
    }
    if (this.editing) this.ready = null
    this.place = this.editing ? 'saved' : this.ready ? 'ready' : 'now'
  }

  #leaveToday(): void {
    this.changing = null
    this.draft = null
  }

  async #preview(from: SittingFrom): Promise<boolean> {
    const token = this.#looks.next()
    try {
      const sitting = await api.previewSitting(plain(from))
      if (!this.#looks.isCurrent(token)) return false
      this.ready = { from, sitting }
      return true
    } catch (e) {
      if (this.#looks.isCurrent(token)) await handle(e)
      return false
    }
  }

  async start(from: SittingFrom, change?: TodayChange): Promise<Sitting | null> {
    // A browser lets a sound start only from a press.
    this.#wake()
    const era = this.#era
    // With what was changed in it a moment ago.
    const own = from.type === 'saved' && from.id === this.editing?.id
    if (own && !(await this.#keepNow())) return null
    try {
      const sitting = await this.#writes.track(
        api.startSitting(plain(from), change ? plain(change) : null),
      )
      if (era !== this.#era) return null
      this.#looks.next()
      howto.stale()
      this.#take(sitting)
      this.bring(sitting.id)
      this.#recompute()
      // Retires a list still on its way, which would not have this one.
      void this.refresh()
      return sitting
    } catch (e) {
      if (era === this.#era) await handle(e)
      return null
    }
  }

  // ── what is pressed ──────────────────────────────────────────────────

  press(pressed: Act, on: SittingId | undefined = this.front?.id): void {
    const sitting = this.open.find((s) => s.id === on)
    if (sitting) void this.#press(sitting, pressed)
  }

  /** What is entered for the current step, and not yet part of it. */
  get entered(): { did: Did; answer: string } {
    const front = this.front
    const held = this.#entered
    return held && held.sitting === front?.id && held.step === front.current
      ? held
      : { did: {}, answer: '' }
  }

  enter(more: { did?: Did; answer?: string }): void {
    const front = this.front
    if (front?.current === undefined) return
    const { did, answer } = this.entered
    this.#entered = {
      sitting: front.id,
      step: front.current,
      did: { ...did, ...more.did },
      answer: more.answer ?? answer,
    }
  }

  /** Whether the current step asks for an answer and has none yet. */
  get unanswered(): boolean {
    const front = this.front
    const step = front?.steps.find((s) => s.id === front.current)
    return step?.kind === 'ask' && !this.entered.answer.trim()
  }

  /** Done with the current step, with whatever was entered for it. */
  done(): void {
    const front = this.front
    const step = front?.steps.find((s) => s.id === front.current)
    if (!step) return
    let { did } = this.entered
    const text = this.entered.answer.trim()
    if (step.kind === 'ask' && text) {
      // The keypad of many countries has a comma and no point.
      const value = Number(text.replace(',', '.'))
      if (step.ask?.to !== 'tracker') did = { text }
      else if (Number.isFinite(value)) did = { value }
      else return void notify.warn('That isn’t a number', { body: 'Type a number, or skip this.' })
    }
    this.press({ type: 'done', step: step.id, ...(Object.keys(did).length > 0 ? { did } : {}) })
  }

  skip(): void {
    const step = this.front?.current
    if (step !== undefined) this.press({ type: 'skip', step })
  }

  undo(): void {
    this.press({ type: 'undo' })
  }

  more(seconds: number): void {
    const step = this.front?.current
    if (step !== undefined) this.press({ type: 'more', seconds, step })
  }

  togglePause(): void {
    this.press({ type: this.front?.pausedAt ? 'resume' : 'pause' })
  }

  // ── warming up ───────────────────────────────────────────────────────

  /** Straight to the first set that counts. */
  skipWarmUp(): void {
    const ahead = this.front && workingAhead(this.front)
    if (ahead) this.press({ type: 'jump', step: ahead.id })
  }

  /** The exercise in front, while another warm-up set still fits before its
   *  first that counts, and how many it has. */
  get #warm(): { id: number; sets: number } | null {
    const front = this.front
    const id = front?.steps.find((s) => s.id === front.current)?.exercise
    if (!front?.exercises?.find((e) => e.id === id)?.ramp) return null
    const mine = front.steps.filter((s) => s.exercise === id && s.kind === 'set')
    const sets = mine.filter((s) => s.warmup).length
    const begun = mine.some((s) => isWorkingSet(s) && s.state !== 'waiting')
    return begun || sets >= MAX_WARMUP_SETS ? null : { id: id!, sets }
  }

  get canAddWarmUp(): boolean {
    return this.#warm !== null
  }

  addWarmUp(): void {
    const warm = this.#warm
    if (!warm) return
    const exercises = todayExercises(this.front!).map((e) =>
      e.id === warm.id ? { ...e, warmupSets: warm.sets + 1 } : e,
    )
    this.press({ type: 'change', change: { exercises } })
  }

  /** The plates at hand are now in pounds, or not: warm-up sets still to come
   *  are rounded to them. */
  platesChanged(pounds: boolean): void {
    for (const s of this.open) {
      const toCome = s.exercises?.some(
        (e) =>
          e.ramp &&
          s.steps.some((x) => x.exercise === e.id && x.kind === 'set' && x.state === 'waiting'),
      )
      if (!toCome) continue
      this.press({ type: 'change', change: { exercises: todayExercises(s), pounds } }, s.id)
      // A change goes on from a pause, and switching the unit is not to.
      if (s.pausedAt) this.press({ type: 'pause' }, s.id)
    }
  }

  /** How it went, as far as it has been said. Held here and not by the screen
   *  that asks, which is gone while a Finish is on its way and back if it was
   *  refused. */
  get ending(): { effort: number | null; felt: string } {
    const held = this.#ending
    return held && held.sitting === this.front?.id ? held : { effort: null, felt: '' }
  }

  say(more: { effort?: number; felt?: string }): void {
    const front = this.front
    if (front) this.#ending = { ...this.ending, ...more, sitting: front.id }
  }

  /** The one in front was finished, and is not saved yet. */
  get closing(): boolean {
    return !!this.front && this.#closing.includes(this.front.id)
  }

  async finish(): Promise<void> {
    if (this.closing) return
    const { effort, felt } = this.ending
    const words = felt.trim()
    await this.#end(this.front, {
      type: 'finish',
      ...(effort === null ? {} : { effort }),
      ...(words ? { felt: words } : {}),
    })
  }

  async drop(): Promise<void> {
    await this.#end(this.front, { type: 'drop' })
  }

  /** Finish the clock that is running. */
  async stopClock(): Promise<void> {
    const front = this.front
    const clock = front?.look === 'clock' ? front : this.open.find((s) => s.look === 'clock')
    await this.#end(clock ?? null, { type: 'finish' })
  }

  // ── asking, and keeping ──────────────────────────────────────────────

  async walkMeThrough(text: string): Promise<boolean> {
    const token = this.#looks.next()
    try {
      const { name, look, rounds, steps } = await api.draftSession(text)
      if (!this.#looks.isCurrent(token)) return false
      await this.look({ type: 'steps', name, look, rounds, steps })
      return this.place === 'ready'
    } catch (e) {
      if (this.#looks.isCurrent(token)) await handle(e)
      return false
    }
  }

  /** What some words about today come to, for this one under way, or for the
   *  one looked at. */
  async suggest(text: string, on: SittingId): Promise<SuggestedChange | null> {
    const id = this.open.some((s) => s.id === on) ? on : null
    const from = !id && this.ready ? plain(this.ready.from) : null
    if (!from && !id) return null
    const era = this.#era
    try {
      const suggested = await api.suggestToday(text, from, id)
      return era === this.#era ? suggested : null
    } catch (e) {
      if (era === this.#era) await handle(e)
      return null
    }
  }

  // ── a saved one ──────────────────────────────────────────────────────

  /** Open a saved session: its page, to read, change and start. */
  async openSaved(id: SavedSessionId): Promise<void> {
    if (this.editing?.id === id && this.place === 'saved') return
    const token = this.#looks.next()
    try {
      // A change to it may still be on its way.
      await this.#saves
      const saved = (await api.savedSessions()).find((s) => s.id === id)
      if (!this.#looks.isCurrent(token)) return
      if (!saved) return void notify.warn('This session was deleted.', { key: 'session-gone' })
      this.#edit(saved, true)
    } catch (e) {
      if (this.#looks.isCurrent(token)) await handle(e)
    }
  }

  /** The page of a new one. It is kept once it has a name and a step. */
  async startNew(): Promise<void> {
    const token = this.#looks.next()
    try {
      const saved = await api.newSavedSession('', 'other')
      if (!this.#looks.isCurrent(token)) return
      if (saved.steps.length === 0) saved.steps.push({ what: '' })
      this.#edit(saved, false)
    } catch (e) {
      if (this.#looks.isCurrent(token)) await handle(e)
    }
  }

  #edit(saved: SavedSession, stored: boolean): void {
    this.finishing = null
    this.#putAway()
    this.#seen = stored ? plain(saved) : null
    this.editing = plain(saved)
    this.stored = stored
    this.ready = null
    this.place = 'saved'
    this.expanded = true
  }

  /** Whether the one that is open has what it needs to be kept and started. */
  get startable(): boolean {
    return !!this.editing && toKeep(this.editing) !== null
  }

  /** Change the one that is open. Kept a moment after the last change. */
  change(how: (saved: SavedSession) => void): void {
    if (!this.editing) return
    how(this.editing)
    this.#unkept = true
    if (this.#keeping) clearTimeout(this.#keeping)
    this.#keeping = setTimeout(() => void this.#keepNow(), KEEP_MS)
  }

  /** Take a step out, with the way back. */
  removeStep(at: number): void {
    const { editing } = this
    const step = editing?.steps[at]
    if (!editing || !step) return
    const { id } = editing
    const gone = plain(step)
    const had = countLike(editing.steps, gone)
    this.change((s) => void s.steps.splice(at, 1))
    if (!gone.what.trim()) return
    notify.info(`Removed “${gone.what.trim()}”.`, {
      key: 'session-step-gone',
      timeout: 10_000,
      action: {
        label: 'Undo',
        run: () => void this.#putBack(id, at, gone, had),
      },
    })
  }

  /** Put a step taken out back where it was, or at the end of a list that is
   *  shorter now, whether or not its session is still open. `had` is how many
   *  read as it did: with as many again, nothing is missing. */
  async #putBack(id: SavedSessionId, at: number, step: SavedStep, had: number): Promise<void> {
    const missing = (s: SavedSession) => countLike(s.steps, step) < had
    const insert = (s: SavedSession) => void s.steps.splice(at, 0, plain(step))
    const onScreen = () => {
      if (this.editing && missing(this.editing)) this.change(insert)
    }
    if (this.editing?.id === id) return onScreen()
    const done = await this.#write(async () => {
      // The removal may still be on its way.
      await this.#saves
      const saved = (await api.savedSessions()).find((s) => s.id === id)
      if (this.editing?.id === id) return onScreen()
      if (!saved) return void notify.warn('This session was deleted.', { key: 'session-gone' })
      // A removal that could not be kept left it where it was.
      if (!missing(saved)) return
      insert(saved)
      await this.#save(saved)
    })
    if (done) await this.refresh()
  }

  /** Delete one, with the way back. One under way goes on. */
  async remove(id: SavedSessionId): Promise<void> {
    const open = this.editing?.id === id
    if (open && this.#unkept) await this.#keepNow()
    let gone: SavedSession | undefined
    const done = await this.#write(async () => {
      // So that Undo brings back the last of what was typed.
      await this.#saves
      gone = (await api.savedSessions()).find((s) => s.id === id)
      await api.deleteSavedSession(id)
    })
    if (!done) return
    if (this.editing?.id === id) {
      this.#forget()
      this.close()
    }
    this.#kept = []
    if (gone) {
      const back = gone
      notify.info(`Deleted “${back.name}”.`, {
        key: 'session-gone',
        timeout: 10_000,
        action: {
          label: 'Undo',
          run: () =>
            void this.#write(() => api.saveSavedSession(plain(back))).then(() => this.refresh()),
        },
      })
    }
    await this.refresh()
  }

  /** Keep what was changed, now. True with nothing left to keep; false when
   *  it can't be kept as it stands, or was refused. */
  async #keepNow(): Promise<boolean> {
    if (this.#keeping) clearTimeout(this.#keeping)
    this.#keeping = null
    const { editing } = this
    if (!editing || !this.#unkept) return true
    const saved = toKeep(editing)
    if (!saved) return false
    this.#unkept = false
    const kept = await this.#write(async () => {
      const answer = await this.#save(saved)
      // As the vault has it, trimmed: what a later reading is held against.
      if (this.editing?.id === saved.id) this.#seen = answer
    })
    if (this.editing?.id === saved.id) {
      if (kept) this.stored = true
      else this.#unkept = true
    }
    if (kept) await this.refresh()
    return kept
  }

  /** One at a time, so that an older copy never lands on a newer one. */
  #save(saved: SavedSession): Promise<SavedSession> {
    this.#saving++
    const going = this.#saves.then(() => api.saveSavedSession(saved))
    this.#saves = going.catch(() => {}).finally(() => this.#saving--)
    return going
  }

  /** Put away the change screen and the saved one, keeping what was changed in
   *  that one. */
  #putAway(): void {
    if (this.editing && this.#unkept) void this.#keepNow()
    this.#forget()
    this.#leaveToday()
  }

  #forget(): void {
    if (this.#keeping) clearTimeout(this.#keeping)
    this.#keeping = null
    this.#unkept = false
    this.#seen = null
    this.editing = null
    this.stored = false
  }

  /** The one that is open may have been changed or deleted on another device.
   *  The vault trims what it keeps, so its copy is held against the one last
   *  seen there, not against the screen: our own save is no change. What is
   *  still to be kept here wins. */
  async #reread(): Promise<void> {
    const { editing } = this
    const seen = this.#seen
    if (!editing || !seen || this.#saving > 0) return
    const now = (await api.savedSessions()).find((s) => s.id === editing.id)
    // Another is open, or this one was saved while it was being read.
    if (this.editing?.id !== editing.id || this.#seen !== seen || this.#saving > 0) return
    // When it was last done is the vault's to say: a save must not undo it.
    if (now) this.editing.lastDone = now.lastDone
    if (this.#unkept) return
    if (!now) {
      this.#forget()
      this.close()
      notify.info(`“${editing.name}” was deleted on another device.`, { key: 'session-gone' })
      return
    }
    if (same(alike(now), alike(seen))) return
    this.#seen = now
    this.editing = plain(now)
  }

  /** Whether this is a list written for once, and not saved yet. */
  canKeep(from: SittingFrom): boolean {
    return from.type === 'steps' && !this.#kept.includes(listKey(from))
  }

  /** Save a list written for once, to do again. */
  async keep(sitting: Sitting): Promise<void> {
    const from = sitting.from
    if (from.type !== 'steps' || !this.canKeep(from)) return
    const key = listKey(from)
    this.#kept = [...this.#kept, key]
    const kept = await this.#write(async () => {
      const saved = await api.newSavedSession(sitting.name, sitting.look)
      await api.saveSavedSession({ ...saved, rounds: from.rounds ?? 1, steps: plain(from.steps) })
    })
    if (kept) await this.refresh()
    else this.#kept = this.#kept.filter((k) => k !== key)
  }

  async clockOn(subject: BlockSubject, title?: string, seconds?: number): Promise<void> {
    await this.start({
      type: 'clock',
      subject,
      ...(title ? { title } : {}),
      ...(seconds ? { seconds } : {}),
    })
  }

  /** The one under way on this task, project or nothing in particular. */
  running(subject: BlockSubject): Sitting | null {
    return (
      this.open.find(
        (s) =>
          (s.from.type === 'clock' && same(s.from.subject, subject)) ||
          (subject.type === 'task' && s.taskId === subject.id),
      ) ?? null
    )
  }

  /** The one under way that does this task; or, with none, a clock on it. */
  forTask(id: TaskId): Sitting | null {
    const mine = this.open.filter((s) => s.taskId === id)
    return mine.find((s) => s.look !== 'clock') ?? mine[0] ?? null
  }

  // ── loading ──────────────────────────────────────────────────────────

  async refresh(): Promise<void> {
    if (app.screen !== 'main') return
    this.#takeUp()
    const token = this.#loads.next()
    this.loading = true
    try {
      // The units weights are read in, when Health has not been opened.
      if (!health.settings && app.supportsHealth) {
        const settings = await api.healthSettings()
        if (!this.#loads.isCurrent(token)) return
        health.settings ??= settings
      }
      const overview = await api.sessionsOverview()
      if (!this.#loads.isCurrent(token)) return
      this.overview = overview
      await this.#reread()
      // One may have been started, or the vault locked, while that was read.
      if (!this.#loads.isCurrent(token)) return
      const open = new Set(overview.open.map((s) => s.id))
      for (const id of this.#answered.keys()) {
        if (!open.has(id)) this.#answered.delete(id)
      }
      // The vault looks up the steps of one started or changed elsewhere, by
      // the assistant as well.
      if (overview.open.some((s) => stepWords(s) !== stepWords(this.#answered.get(s.id)))) {
        howto.stale()
      }
      for (const sitting of overview.open) this.#take(sitting)
      this.#recompute()
    } catch (e) {
      if (!this.#loads.isCurrent(token)) return
      if (isLocked(e)) await handle(e)
      else await quietly(e)
    } finally {
      if (this.#loads.isCurrent(token)) this.loading = false
    }
    void this.#sendAll()
  }

  /** Go on with what a lock came between. */
  #takeUp(): void {
    const owed = this.#owed
    if (!owed) return
    this.#owed = null
    if (owed.to !== vaultId()) return
    this.#queue = [...this.#queue, ...owed.acts]
    for (const { sitting, act } of owed.acts) {
      if (act.type !== 'finish' || !sitting) continue
      this.#ending = { sitting, effort: act.effort ?? null, felt: act.felt ?? '' }
    }
  }

  /** A task ticked, moved or planned is another list for today. Read again
   *  once a run of them is over. */
  noteChange(kind: ChangeKind): void {
    if (!MADE_FROM.has(kind) || !this.overview) return
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = setTimeout(() => {
      this.#soon = null
      void this.refresh()
    }, SOON_MS)
  }

  // ── sending ──────────────────────────────────────────────────────────

  get #queue(): StampedAct[] {
    return (this.#held ??= unsent())
  }

  set #queue(queue: StampedAct[]) {
    this.#held = queue
    const kept = queue.filter((q) => keepable(q.act))
    if (kept.length > 0) localStorage.setItem(UNSENT, JSON.stringify(kept))
    else localStorage.removeItem(UNSENT)
  }

  async #press(sitting: Sitting, pressed: Act): Promise<void> {
    this.#wake()
    const stamped = {
      op: newOp(),
      at: new Date().toISOString(),
      sitting: sitting.id,
      act: plain(pressed),
    }
    // One that would change nothing on what is shown is not sent.
    if (!act(plain(sitting), stamped)) return
    this.#queue = [...this.#queue, stamped]
    this.#recompute()
    await this.#send(sitting.id)
  }

  async #end(sitting: Sitting | null, pressed: Act): Promise<void> {
    if (!sitting) return
    await this.#press(sitting, pressed)
    this.#over(sitting.id)
  }

  /** Put away what showed this one, once it has ended. */
  #over(id: SittingId): void {
    if (!this.open.some((s) => s.id === id)) {
      if (this.#ending?.sitting === id) this.#ending = null
      // Stopped from the bar or the calendar, the pane may be on something
      // else: a session half written is not to be closed under somebody.
      if (this.place === 'now' && !this.front) this.expanded = false
    }
    void this.refresh()
  }

  /** A sitting as the phone's shell has just heard it from the vault. */
  heard(sitting: Sitting): void {
    this.#take(sitting)
    this.#recompute()
  }

  /** What was pressed on the phone's lock screen and has not reached the
   *  vault. It is done here at once. Both the shell and this send it, and
   *  sent twice it counts once. */
  pressedOutside(presses: StampedAct[]): void {
    const have = new Set(this.#queue.map((q) => q.op))
    const fresh = presses.filter((q) => q.sitting && keepable(q.act) && !have.has(q.op))
    if (fresh.length === 0) return
    const when = (q: StampedAct) => Date.parse(q.at)
    this.#queue = [...this.#queue, ...fresh].sort((a, b) => when(a) - when(b))
    this.#recompute()
    void this.#sendAll()
  }

  /** One call at a time for each sitting, with everything waiting for it. */
  #send(id: SittingId): Promise<void> {
    let going = this.#sending.get(id)
    if (!going) {
      going = this.#writes.track(this.#drain(id).finally(() => this.#sending.delete(id)))
      this.#sending.set(id, going)
    }
    return going
  }

  async #drain(id: SittingId): Promise<void> {
    const era = this.#era
    for (;;) {
      const batch = this.#queue.filter((q) => q.sitting === id)
      if (batch.length === 0 || app.screen !== 'main') return
      const sent = new Set(batch.map((q) => q.op))
      try {
        const answer = await api.actOnSitting(id, batch)
        if (era !== this.#era) return
        this.#queue = this.#queue.filter((q) => !sent.has(q.op))
        this.#missed = 0
        // Steps were put in, or what was read while it was away was not.
        if (this.away || batch.some((q) => q.act.type === 'change')) howto.stale()
        this.away = false
        this.#take(answer)
        this.#recompute()
        // A Finish that had to wait has nobody waiting for it.
        if (batch.some((q) => wordy(q.act))) this.#over(id)
      } catch (e) {
        if (era !== this.#era) return
        if (isLocked(e)) return handle(e)
        if (unreached(e)) {
          // What has words in it cannot wait: it is refused, and said so.
          // Finish can, as its screen stays up with the words on it.
          const words = (q: StampedAct) => !keepable(q.act) && !wordy(q.act)
          const refused = new Set(
            this.#queue.filter((q) => q.sitting === id && words(q)).map((q) => q.op),
          )
          this.away = true
          this.#queue = this.#queue.filter((q) => !refused.has(q.op))
          this.#recompute()
          this.#retryLater()
          if (refused.size > 0) await handle(e)
          return
        }
        const gone = e instanceof VaultError && e.code === 'not_found'
        if (gone) this.#answered.delete(id)
        this.#queue = this.#queue.filter((q) => (gone ? q.sitting !== id : !sent.has(q.op)))
        this.#recompute()
        if (!gone) await handle(e)
      }
    }
  }

  async #sendAll(): Promise<void> {
    const ids = new Set(this.#queue.flatMap((q) => (q.sitting ? [q.sitting] : [])))
    await Promise.all([...ids].map((id) => this.#send(id)))
  }

  #retryLater(): void {
    this.#retry ??= setTimeout(
      () => {
        this.#retry = null
        void this.#sendAll()
      },
      RETRY_MS[Math.min(this.#missed++, RETRY_MS.length - 1)],
    )
  }

  async #flush(): Promise<void> {
    await this.#keepNow()
    await this.#sendAll()
    await this.#writes.flush()
  }

  async #write(run: () => Promise<unknown>): Promise<boolean> {
    const era = this.#era
    try {
      await this.#writes.track(run())
      return era === this.#era
    } catch (e) {
      if (era === this.#era) await handle(e)
      return false
    }
  }

  /** The higher of two copies is the newer. */
  #take(sitting: Sitting): void {
    const held = this.#answered.get(sitting.id)
    if (!held || held.rev <= sitting.rev) this.#answered.set(sitting.id, sitting)
  }

  /** What is under way: the vault's copies, with what waits applied on top. */
  #recompute(): void {
    this.nowMs = Date.now()
    const open: Sitting[] = []
    const sure: Sitting[] = []
    const played = (answered: Sitting, presses: StampedAct[]) => {
      const sitting = plain(answered)
      for (const q of presses) act(sitting, q)
      settle(sitting, this.nowMs)
      return sitting
    }
    for (const answered of this.#answered.values()) {
      // One finished with words stays up until the vault has them.
      const presses = this.#queue.filter((q) => q.sitting === answered.id && !wordy(q.act))
      const kept = presses.filter((q) => keepable(q.act))
      const sitting = played(answered, presses)
      const without = kept.length === presses.length ? sitting : played(answered, kept)
      if (isOpen(sitting)) open.push(sitting)
      if (isOpen(without)) sure.push(without)
    }
    const newest = (a: Sitting, b: Sitting) => Date.parse(b.startedAt) - Date.parse(a.startedAt)
    this.open = open.sort(newest)
    this.#sure = sure.sort(newest)
    this.waiting = this.#queue.length
    this.#closing = this.#queue.flatMap((q) => (q.sitting && wordy(q.act) ? [q.sitting] : []))
    this.#tick()
    this.#arm()
  }

  #reset(): void {
    this.#era++
    this.#loads.next()
    this.#looks.next()
    this.#answered.clear()
    const owed = this.#queue.filter((q) => wordy(q.act))
    const to = vaultId()
    if (owed.length > 0) this.#owed = to ? { to, acts: owed } : null
    // Read again from what was written down, which has no words in it.
    this.#held = null
    this.#sending.clear()
    this.#chosen = null
    this.#entered = null
    this.#ending = null
    this.#kept = []
    this.open = []
    this.#sure = []
    this.overview = null
    this.ready = null
    this.finishing = null
    this.#forget()
    this.#leaveToday()
    this.expanded = false
    this.place = 'now'
    this.loading = false
    this.waiting = 0
    this.#closing = []
    this.away = false
    this.#missed = 0
    if (this.#retry) clearTimeout(this.#retry)
    this.#retry = null
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = null
    this.#tick()
    this.#arm()
  }

  // ── the clock ────────────────────────────────────────────────────────

  #tick(): void {
    const wanted = this.open.length > 0 && !hidden()
    if (wanted && !this.#ticking) {
      this.#ticking = setInterval(() => (this.nowMs = Date.now()), 1000)
    } else if (!wanted && this.#ticking) {
      clearInterval(this.#ticking)
      this.#ticking = null
    }
  }

  /** Wake when the next clock runs out, seen or not. */
  #arm(): void {
    if (this.#alarm) clearTimeout(this.#alarm)
    this.#alarm = null
    let next: { id: SittingId; ends: number } | null = null
    for (const s of this.open) {
      if (!s.clock || s.pausedAt) continue
      const ends = Date.parse(s.clock.endsAt)
      if (ends > this.nowMs && (!next || ends < next.ends)) next = { id: s.id, ends }
    }
    if (!next) return
    const { id, ends } = next
    this.#alarm = setTimeout(() => this.#ranOut(id, ends), ends - Date.now())
  }

  #ranOut(id: SittingId, ends: number): void {
    // A timer can be a little early.
    if (Date.now() < ends) {
      this.nowMs = Date.now()
      return this.#arm()
    }
    const before = this.open.find((s) => s.id === id)
    const rest = before?.steps.find((step) => step.id === before.current)?.kind === 'rest'
    this.#recompute()
    this.#chime()
    navigator.vibrate?.(200)
    if (rest) this.#tell(id)
  }

  /** Say a rest is over to somebody whose window is away. A phone has its own
   *  alarm for this. */
  #tell(id: SittingId): void {
    const sitting = this.open.find((s) => s.id === id)
    if (mobileShell || !hidden() || !sitting) return
    const step = sitting.steps.find((s) => s.id === sitting.current)
    const unit = health.liftingUnit
    const next = step && [
      step.what,
      stepPlace(sitting, step).toLowerCase(),
      step.amount ? amountWords(step.amount, unit) : '',
    ]
    notify.post({
      title: 'Rest is over',
      body: next?.filter(Boolean).join(', '),
      reach: 'user',
      key: `sitting-${id}`,
    })
  }

  #wake(): void {
    const Context = audioContextClass()
    if (!Context || !this.soundOn) return
    this.#audio ??= new Context()
    void this.#audio.resume().catch(() => {})
  }

  /** Two short quiet notes. */
  #chime(): void {
    this.#wake()
    const audio = this.#audio
    if (!audio || !this.soundOn) return
    for (const [at, pitch] of [
      [0, 660],
      [0.18, 880],
    ] as const) {
      const note = audio.createOscillator()
      const level = audio.createGain()
      const start = audio.currentTime + at
      note.frequency.value = pitch
      level.gain.setValueAtTime(0.001, start)
      level.gain.exponentialRampToValueAtTime(0.08, start + 0.02)
      level.gain.exponentialRampToValueAtTime(0.001, start + 0.16)
      note.connect(level).connect(audio.destination)
      note.start(start)
      note.stop(start + 0.17)
    }
  }
}

export const sessions = new SessionsState()

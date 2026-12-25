// State for sessions done step by step: what is under way, what can be
// started, and what has been pressed and not sent. The pane, the pill in the
// top bar and the strip on a phone are written against the public names here.
//
// Rules that shape it:
//
//   1. A press shows at once. It is applied here by the rules in `sitting.ts`
//      and sent when it can be: the answer replaces the copy held here, with
//      whatever is still unsent applied on top.
//   2. What waits is kept across a reload, as ids, times and numbers only. A
//      press that carries words is sent or refused at once, and never kept.
//   3. The clock runs only while something is under way and can be seen.
//   4. What the vault holds goes at the lock.

import { untrack } from 'svelte'
import { api, mobileShell } from '../api'
import { health } from '../health/health.svelte'
import { app, handle, isLocked, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { Writes } from '../store/writes'
import { notify } from '../ui/notify.svelte'
import { audioContextClass } from '../voice/web-voice'
import {
  VaultError,
  type Act,
  type BlockSubject,
  type Did,
  type SavedSession,
  type SessionsOverview,
  type Sitting,
  type SittingFrom,
  type SittingId,
  type StampedAct,
  type SuggestedChange,
  type TaskId,
  type TodayChange,
} from '../types'
import { amountWords, sameFrom, stepPlace } from './sessions'
import { act, isOpen, same, settle } from './sitting'

const UNSENT = 'jatayu.sessions.unsent'
const SOUND = 'jatayu.sessions.sound'
const RETRY_MS = 15_000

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

function hidden(): boolean {
  return globalThis.document?.visibilityState === 'hidden'
}

class SessionsState {
  expanded = $state(false)
  /** What the pane shows. */
  place = $state<'list' | 'now' | 'ready' | 'today' | 'edit'>('list')
  /** Under way, with everything pressed here already applied. */
  open = $state.raw<Sitting[]>([])
  nowMs = $state(Date.now())
  overview = $state.raw<SessionsOverview | null>(null)
  loading = $state(false)
  /** One looked at before Start. */
  ready = $state.raw<{ from: SittingFrom; sitting: Sitting } | null>(null)
  editing = $state<SavedSession | null>(null)
  /** Presses not sent yet. */
  waiting = $state(0)

  #chosen = $state<SittingId | null>(null)
  /** What was typed or stepped to before Done, with the step it is for, so
   *  that the next one starts from what it asks for. */
  #entered = $state.raw<{ sitting: SittingId; step: number; did: Did; answer: string } | null>(null)
  #soundOn = $state(globalThis.localStorage?.getItem(SOUND) !== 'off')
  /** What the vault last answered with, ended ones too until the next list. */
  #answered = new Map<SittingId, Sitting>()
  #held: StampedAct[] | null = null
  #sending = new Map<SittingId, Promise<void>>()
  #writes = new Writes()
  #loads = latest()
  #looks = latest()
  /** Moved on by the lock, so that no answer lands after it. */
  #era = 0
  #ticking: ReturnType<typeof setInterval> | null = null
  #alarm: ReturnType<typeof setTimeout> | null = null
  #retry: ReturnType<typeof setTimeout> | null = null
  #audio: AudioContext | null = null

  constructor() {
    app.onLock(() => this.#reset())
    app.onFlush(() => this.#flush())
    app.keepAwakeWhile(() => this.expanded && !!this.front?.clock && !this.front.pausedAt)
    globalThis.window?.addEventListener?.('online', () => void this.#sendAll())
    globalThis.document?.addEventListener?.('visibilitychange', () => {
      this.#recompute()
      if (!hidden()) void this.#sendAll()
    })
    // What is under way belongs in the bar as soon as the vault is open.
    $effect.root(() => {
      $effect(() => {
        if (app.screen === 'main') untrack(() => void this.refresh())
      })
    })
  }

  /** The one in the bar, the pane and on the lock screen. */
  get front(): Sitting | null {
    return this.open.find((s) => s.id === this.#chosen) ?? this.open[0] ?? null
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

  async show(): Promise<void> {
    this.expanded = true
    this.ready = null
    this.editing = null
    this.place = this.front ? 'now' : 'list'
    await this.refresh()
    if (this.place === 'list' && this.front) this.place = 'now'
  }

  async showList(): Promise<void> {
    this.expanded = true
    this.ready = null
    this.editing = null
    this.place = 'list'
    await this.refresh()
  }

  close(): void {
    this.#looks.next()
    this.expanded = false
    this.ready = null
    this.editing = null
  }

  bring(id: SittingId): void {
    this.#chosen = id
    this.ready = null
    this.place = 'now'
  }

  /** Look at one before it is started. */
  async look(from: SittingFrom): Promise<void> {
    const going = this.open.find((s) => sameFrom(s.from, from))
    if (going) {
      this.expanded = true
      this.bring(going.id)
      return
    }
    const token = this.#looks.next()
    try {
      const sitting = await api.previewSitting(plain(from))
      if (!this.#looks.isCurrent(token)) return
      this.ready = { from, sitting }
      this.place = 'ready'
      this.expanded = true
    } catch (e) {
      if (this.#looks.isCurrent(token)) await handle(e)
    }
  }

  async start(from: SittingFrom, change?: TodayChange): Promise<Sitting | null> {
    // A browser lets a sound start only from a press.
    this.#warm()
    const era = this.#era
    try {
      const sitting = await this.#writes.track(
        api.startSitting(plain(from), change ? plain(change) : null),
      )
      if (era !== this.#era) return null
      this.#looks.next()
      this.#take(sitting)
      this.expanded = true
      this.editing = null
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

  press(pressed: Act): void {
    const front = this.front
    if (front) void this.#press(front, pressed)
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

  async finish(effort?: number, felt?: string): Promise<void> {
    const words = felt?.trim()
    await this.#end(this.front, {
      type: 'finish',
      ...(effort === undefined ? {} : { effort }),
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

  /** What some words about today come to, for the one under way or the one
   *  looked at. */
  async suggest(text: string): Promise<SuggestedChange | null> {
    const from = this.ready ? plain(this.ready.from) : null
    const id = this.ready ? null : (this.front?.id ?? null)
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

  /** Change a saved session, or with `null` write a new one. */
  async edit(saved: SavedSession | null): Promise<void> {
    const era = this.#era
    try {
      const editing = saved ? plain(saved) : await api.newSavedSession('', 'other')
      if (era !== this.#era) return
      this.editing = editing
      this.ready = null
      this.place = 'edit'
      this.expanded = true
    } catch (e) {
      if (era === this.#era) await handle(e)
    }
  }

  async save(saved: SavedSession): Promise<boolean> {
    if (!(await this.#write(() => api.saveSavedSession(plain(saved))))) return false
    this.editing = null
    this.place = 'list'
    await this.refresh()
    return true
  }

  async remove(saved: SavedSession): Promise<void> {
    if (!(await this.#write(() => api.deleteSavedSession(saved.id)))) return
    this.editing = null
    this.place = 'list'
    await this.refresh()
  }

  /** Save a list written for once, to do again. */
  async keep(sitting: Sitting): Promise<void> {
    const from = sitting.from
    if (from.type !== 'steps') return
    const kept = await this.#write(async () => {
      const saved = await api.newSavedSession(sitting.name, sitting.look)
      await api.saveSavedSession({ ...saved, rounds: from.rounds ?? 1, steps: plain(from.steps) })
    })
    if (kept) await this.refresh()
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
      const open = new Set(overview.open.map((s) => s.id))
      for (const id of this.#answered.keys()) {
        if (!open.has(id)) this.#answered.delete(id)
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
    this.#warm()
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
    this.ready = null
    this.place = this.front ? 'now' : 'list'
    void this.refresh()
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
        this.#take(answer)
        this.#recompute()
      } catch (e) {
        if (era !== this.#era) return
        if (isLocked(e)) return handle(e)
        if (!(e instanceof VaultError) || e.code === 'unreachable') {
          // What has words in it cannot wait: it is refused, and said so.
          const refused = new Set(
            this.#queue.filter((q) => q.sitting === id && !keepable(q.act)).map((q) => q.op),
          )
          this.#queue = this.#queue.filter((q) => !refused.has(q.op))
          this.#recompute()
          this.#retryLater()
          if (refused.size > 0) await handle(e)
          return
        }
        const gone = e.code === 'not_found'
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
    this.#retry ??= setTimeout(() => {
      this.#retry = null
      void this.#sendAll()
    }, RETRY_MS)
  }

  async #flush(): Promise<void> {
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
    for (const answered of this.#answered.values()) {
      const sitting = plain(answered)
      for (const q of this.#queue) if (q.sitting === sitting.id) act(sitting, q)
      settle(sitting, this.nowMs)
      if (isOpen(sitting)) open.push(sitting)
    }
    this.open = open.sort((a, b) => Date.parse(b.startedAt) - Date.parse(a.startedAt))
    this.waiting = this.#queue.length
    this.#tick()
    this.#arm()
  }

  #reset(): void {
    this.#era++
    this.#loads.next()
    this.#looks.next()
    this.#answered.clear()
    // Read again from what was written down, which has no words in it.
    this.#held = null
    this.#sending.clear()
    this.#chosen = null
    this.#entered = null
    this.open = []
    this.overview = null
    this.ready = null
    this.editing = null
    this.expanded = false
    this.place = 'list'
    this.loading = false
    this.waiting = 0
    if (this.#retry) clearTimeout(this.#retry)
    this.#retry = null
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
    const unit = health.displayUnit('weight') || 'kg'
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

  #warm(): void {
    const Context = audioContextClass()
    if (!Context || !this.soundOn) return
    this.#audio ??= new Context()
    void this.#audio.resume().catch(() => {})
  }

  /** Two short quiet notes. */
  #chime(): void {
    this.#warm()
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

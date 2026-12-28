// What each press does to a sitting. A copy, rule for rule, of
// `jatayu_core::sitting` (`act.rs`, `change.rs` and the parts of `mod.rs` and
// `build.rs` they use), so that a press shows at once and with no signal.
// `tests/fixtures/sittings.json` holds the two to the same answers
// (`scripts/sittings.test.mjs`): a rule changed there is changed here.
//
// Everything changes the sitting it is given, which has to be a plain copy,
// and leaves out what Rust leaves out of its JSON.

import type {
  Act,
  Amount,
  Did,
  Exercise,
  Ramp,
  Sitting,
  StampedAct,
  Step,
  StepState,
  TodayChange,
  TodayExercise,
  TodayStep,
} from '../types'

const MAX_STEPS = 200
const MAX_SETS = 20
const MAX_OPS = 400
const MAX_STEP_SECONDS = 8 * 3600
const MAX_WHAT_CHARS = 120
const MAX_HOW_CHARS = 400
const MAX_TEXT_CHARS = 2000
const MAX_KG = 2000
const MAX_METRES = 1_000_000
const IDLE_HOURS = 4
/** How long there is to get into a stretch before its clock counts. */
export const STRETCH_LEAD_SECONDS = 5
/** The most warm-up sets of one exercise. */
export const MAX_WARMUP_SETS = 6
/** The longest rest after one: a light set takes little out of anybody. */
const WARMUP_REST_SECONDS = 60
const POUND = 0.453_592_37
const KG_BAR = 20
/** Two weights closer than this are the same one. */
const SAME_KG = 0.3

/** An instant as the vault writes it: no fraction that says nothing. */
export function stamp(ms: number): string {
  return new Date(ms).toISOString().replace(/\.?0+Z$/, 'Z')
}

/** Whole seconds since 1970, as Rust's `as_second` counts them. */
export function second(at: string | number): number {
  return Math.floor((typeof at === 'string' ? Date.parse(at) : at) / 1000)
}

function plus(at: string, seconds: number): string {
  return stamp(Date.parse(at) + seconds * 1000)
}

export function cut(text: string, max: number): string {
  return Array.from(text.trim()).slice(0, max).join('').trimEnd()
}

/** Whether two plain values say the same, a missing field and an undefined
 *  one being alike. */
export function same(a: unknown, b: unknown): boolean {
  if (a === b) return true
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false
  const left = a as Record<string, unknown>
  const right = b as Record<string, unknown>
  return [...new Set([...Object.keys(left), ...Object.keys(right)])].every((key) =>
    same(left[key], right[key]),
  )
}

/** An object without the keys that have nothing in them. */
function given<T extends object>(value: T): T {
  return Object.fromEntries(Object.entries(value).filter(([, v]) => v !== undefined)) as T
}

function put<T, K extends keyof T>(into: T, key: K, value: T[K] | undefined) {
  if (value === undefined || value === '' || value === false) delete into[key]
  else into[key] = value
}

export function isOpen(sitting: Sitting): boolean {
  return sitting.outcome === undefined
}

function stepOf(sitting: Sitting, id: number | undefined): Step | undefined {
  return sitting.steps.find((s) => s.id === id)
}

const isRest = (step: Step | undefined) => step?.kind === 'rest'
const waiting = (step: Step | undefined) => step?.state === 'waiting'

/** A set that counts: not one to warm up with. */
export function isWorkingSet(step: Step): boolean {
  return step.kind === 'set' && !step.warmup
}

/** Whether `step` is a hold, which has a moment to get into place before its
 *  clock counts: a stretch out of the library, or a step with a time in a list
 *  of stretches somebody wrote. */
export function isStretch(sitting: Sitting, step: Step): boolean {
  if (step.seconds === undefined) return false
  if (step.kind === 'do') return sitting.look === 'stretch'
  if (step.kind !== 'set') return false
  return !!sitting.exercises?.find((e) => e.id === step.exercise)?.stretch
}

// ── What is pressed ─────────────────────────────────────────────────────

/** Do what was pressed. Whether anything changed. One pressed with no signal
 *  can arrive after the session was ended for being left alone, which it was
 *  not: that takes it up again. */
export function act(sitting: Sitting, stamped: StampedAct): boolean {
  if (sitting.ops?.includes(stamped.op)) return false
  const at = stamp(Math.max(Date.parse(stamped.at), Date.parse(sitting.lastAt)))
  if (!isOpen(sitting)) {
    const quiet = second(at) - second(sitting.lastAt)
    if (sitting.outcome !== 'closed' || quiet >= IDLE_HOURS * 3600 || stamped.act.type === 'drop') {
      return false
    }
    const ended = JSON.parse(JSON.stringify(sitting)) as Sitting
    delete sitting.outcome
    delete sitting.endedAt
    pickUp(sitting, sitting.lastAt)
    if (act(sitting, stamped)) return true
    for (const key of Object.keys(sitting)) delete sitting[key as keyof Sitting]
    Object.assign(sitting, ended)
    return false
  }
  settle(sitting, Date.parse(at))
  const changed = apply(sitting, stamped, at)
  sitting.ops = [...(sitting.ops ?? []), stamped.op].slice(-MAX_OPS)
  if (changed) {
    sitting.lastAt = at
    sitting.updatedAt = at
    sitting.rev += 1
  }
  return changed
}

/** Move on past a rest whose time is up. Whether anything changed. */
export function settle(sitting: Sitting, nowMs: number): boolean {
  let changed = false
  for (;;) {
    const { clock, current } = sitting
    if (!isOpen(sitting) || sitting.pausedAt !== undefined || !clock) break
    if (Date.parse(clock.endsAt) > nowMs || current === undefined) break
    if (!isRest(stepOf(sitting, current))) break
    endStep(sitting, current, 'done', clock.endsAt)
    advance(sitting, current, clock.endsAt)
    changed = true
  }
  return changed
}

function apply(sitting: Sitting, stamped: StampedAct, at: string): boolean {
  const { pausedAt, pausedSeconds } = sitting
  if (pausedAt === undefined || ['pause', 'resume', 'drop'].includes(stamped.act.type)) {
    return press(sitting, stamped.act, at)
  }
  // Pressing something goes on from a pause, unless it did nothing.
  const clock = sitting.clock && { ...sitting.clock }
  resume(sitting, at)
  const changed = press(sitting, stamped.act, at)
  if (!changed) {
    sitting.pausedAt = pausedAt
    sitting.pausedSeconds = pausedSeconds
    put(sitting, 'clock', clock)
  }
  return changed
}

function press(sitting: Sitting, pressed: Act, at: string): boolean {
  switch (pressed.type) {
    case 'done': {
      const done = doDone(sitting, pressed.step, pressed.did, at)
      // A clock is one step, and to be done with it is to stop it.
      if (done && sitting.look === 'clock' && sitting.current === undefined) {
        end(sitting, 'finished', at)
      }
      return done
    }
    case 'skip':
      return doSkip(sitting, pressed.step, at)
    case 'undo':
      return doUndo(sitting, at)
    case 'fix':
      return doFix(sitting, pressed.step, pressed.did)
    case 'clock':
      return doClock(sitting, pressed.step, at)
    case 'jump':
      return doJump(sitting, pressed.step, at)
    case 'more':
      return doMore(sitting, pressed.seconds, pressed.step, at)
    case 'pause':
      // With nothing left to do there is nothing to stop for.
      if (sitting.pausedAt !== undefined || sitting.current === undefined) return false
      sitting.pausedAt = at
      return true
    case 'resume':
      return resume(sitting, at)
    case 'change':
      return change(sitting, pressed.change, at)
    case 'finish':
      put(
        sitting,
        'effort',
        pressed.effort === undefined || pressed.effort === null
          ? undefined
          : Math.min(10, Math.max(1, pressed.effort)),
      )
      put(sitting, 'felt', cut(pressed.felt ?? '', MAX_TEXT_CHARS))
      end(sitting, 'finished', at)
      return true
    case 'drop':
      end(sitting, 'dropped', at)
      return true
  }
}

/** When it was over, as far as can be said at `at`: with nothing left to do,
 *  when the last of it was done, however long after that Finish was pressed. */
export function overAt(sitting: Sitting, at: number): number {
  const work = sitting.steps.filter((s) => !isRest(s))
  if (sitting.look === 'clock' || work.some(waiting)) return at
  const last = Math.max(...work.map((s) => (s.at ? Date.parse(s.at) : -Infinity)))
  return Number.isFinite(last) ? Math.min(last, at) : at
}

function end(sitting: Sitting, outcome: 'finished' | 'dropped', at: string) {
  resume(sitting, at)
  const over = overAt(sitting, Date.parse(at))
  delete sitting.clock
  delete sitting.current
  sitting.outcome = outcome
  sitting.endedAt = stamp(Math.max(over, Date.parse(sitting.startedAt)))
  sitting.updatedAt = at
}

function resume(sitting: Sitting, at: string): boolean {
  const paused = sitting.pausedAt
  if (paused === undefined) return false
  delete sitting.pausedAt
  const away = Math.max(0, second(at) - second(paused))
  sitting.pausedSeconds += away
  if (sitting.clock) {
    sitting.clock.startedAt = plus(sitting.clock.startedAt, away)
    sitting.clock.endsAt = plus(sitting.clock.endsAt, away)
  }
  return true
}

function doDone(sitting: Sitting, id: number, did: Did | undefined, at: string): boolean {
  const found = stepOf(sitting, id)
  if (!found || found.state === 'done') return false
  if (isRest(found)) {
    if (sitting.current !== id) return false
    endStep(sitting, id, 'done', at)
    advance(sitting, id, at)
    return true
  }
  const step = { ...found }
  const done = clean(did ?? {})
  if (step.kind === 'set') {
    const asked = step.amount ?? {}
    // Let go of early, a hold is as long as it was held. Done before a
    // stretch's clock counts, it is as good as done without one.
    const { clock } = sitting
    const held =
      clock && sitting.current === id && Date.parse(clock.startedAt) < Date.parse(at)
        ? Math.min(Math.max(0, second(at) - second(clock.startedAt)), clock.seconds)
        : undefined
    put(done, 'reps', done.reps ?? asked.reps)
    put(done, 'weightKg', done.weightKg ?? asked.weightKg)
    put(done, 'seconds', done.seconds ?? held ?? asked.seconds)
    put(done, 'metres', done.metres ?? asked.metres)
  }
  const weight = done.weightKg
  // Done from somewhere else while the rest before it still ran.
  const now = sitting.current
  const next = now === undefined ? undefined : after(sitting, now)
  const resting =
    next !== undefined && isRest(stepOf(sitting, now)) && sitting.steps[next]!.id === id
  if (resting) endStep(sitting, now!, 'done', at)
  // Not where the session is: one ticked off out of turn, or a press that
  // arrived late. It is done, and the session stays where it is.
  const here = resting || now === undefined || now === id
  const kept = step.kind !== 'do' && Object.keys(done).length > 0
  endStep(sitting, id, 'done', at, kept ? done : undefined)
  sitting.order = [...(sitting.order ?? []), id]
  // Past the warm-up, whatever of it was left out: these sets are under way, or
  // the last of them was ticked off from the warm-up.
  const warming = warmingUp(sitting, step.exercise)
  const over =
    warming &&
    isWorkingSet(step) &&
    !sitting.steps.some((s) => s.exercise === step.exercise && isWorkingSet(s) && waiting(s))
  if (isWorkingSet(step) && (!warming || over)) skipWarmUps(sitting, step.exercise, at)
  // The bar has another weight on it now, so the sets to come do too. On the
  // way up it says nothing about them.
  if (here && isWorkingSet(step) && weight !== undefined && step.amount?.weightKg !== weight) {
    for (const set of setsToCome(sitting, step.exercise)) set.weightKg = weight
  }
  noteEased(sitting, step.exercise)
  if (here || over) advance(sitting, id, at)
  return true
}

function doSkip(sitting: Sitting, id: number, at: string): boolean {
  const step = stepOf(sitting, id)
  if (!step || !waiting(step)) return false
  if (isRest(step)) return sitting.current === id && doDone(sitting, id, undefined, at)
  endStep(sitting, id, 'skipped', at)
  sitting.order = [...(sitting.order ?? []), id]
  // Nothing was done to rest from.
  const next = after(sitting, id)
  if (next !== undefined) {
    const rest = sitting.steps[next]!
    if (isRest(rest) && waiting(rest)) endStep(sitting, rest.id, 'skipped', at)
  }
  if (sitting.current === id || sitting.current === undefined) advance(sitting, id, at)
  return true
}

function doUndo(sitting: Sitting, at: string): boolean {
  let id: number | undefined
  for (;;) {
    id = sitting.order?.pop()
    if (sitting.order?.length === 0) delete sitting.order
    if (id === undefined) return false
    const step = stepOf(sitting, id)
    if (step && !waiting(step)) break
  }
  const place = sitting.steps.findIndex((s) => s.id === id)
  if (place < 0) return false
  const lifted = sitting.steps[place]!.did?.weightKg
  // The breaks after it, up to the next step, are to come again.
  for (let i = place; i < sitting.steps.length; i++) {
    const step = sitting.steps[i]!
    if (i > place && !isRest(step)) break
    step.state = 'waiting'
    delete step.at
    delete step.did
  }
  const step = sitting.steps[place]!
  if (step.warmup) bringBackWarmUps(sitting, place)
  if (isWorkingSet(step)) {
    // The sets that took their weight from this one have their own again. One
    // changed for today since keeps what it was changed to, and this one is
    // to come like the rest, so it is changed too.
    const asked = step.amount?.weightKg
    if (lifted !== asked) {
      for (const set of setsToCome(sitting, step.exercise)) {
        if (set.weightKg === lifted) put(set, 'weightKg', asked)
      }
    }
    const next = sitting.steps
      .slice(place + 1)
      .find((s) => s.exercise === step.exercise && isWorkingSet(s) && waiting(s))
    if (next?.amount) {
      step.amount = { ...next.amount }
      put(step, 'seconds', next.amount.seconds)
    }
  }
  noteEased(sitting, step.exercise)
  enter(sitting, id, at)
  return true
}

function doFix(sitting: Sitting, id: number, did: Did): boolean {
  const fixed = clean(did)
  const step = stepOf(sitting, id)
  if (!step || step.state !== 'done' || isRest(step)) return false
  const now: Did = { ...step.did }
  put(now, 'reps', fixed.reps ?? now.reps)
  put(now, 'weightKg', fixed.weightKg ?? now.weightKg)
  put(now, 'seconds', fixed.seconds ?? now.seconds)
  put(now, 'metres', fixed.metres ?? now.metres)
  put(now, 'value', fixed.value ?? now.value)
  if (fixed.text) now.text = fixed.text
  if (step.did && same(step.did, now)) return false
  step.did = now
  noteEased(sitting, step.exercise)
  return true
}

function doClock(sitting: Sitting, id: number, at: string): boolean {
  if (sitting.current !== id) return false
  const seconds = stepOf(sitting, id)?.seconds
  if (seconds === undefined) return false
  startClock(sitting, seconds, at)
  return true
}

function doJump(sitting: Sitting, id: number, at: string): boolean {
  if (sitting.current === id) return false
  const step = stepOf(sitting, id)
  if (!step || isRest(step) || step.state === 'done') return false
  const now = sitting.current
  if (now !== undefined && isRest(stepOf(sitting, now))) endStep(sitting, now, 'skipped', at)
  step.state = 'waiting'
  delete step.at
  // Undo comes back to the warm-up this leaves out.
  const leftOut = isWorkingSet(step)
    ? sitting.steps.find(
        (s) => s.warmup && !isRest(s) && waiting(s) && s.exercise === step.exercise,
      )
    : undefined
  if (leftOut) sitting.order = [...(sitting.order ?? []), leftOut.id]
  enter(sitting, id, at)
  return true
}

function doMore(sitting: Sitting, seconds: number, step: number | undefined, at: string): boolean {
  if (step !== undefined && step !== sitting.current) return false
  const { clock } = sitting
  if (!clock) return false
  const now = Date.parse(at)
  const ended = Date.parse(clock.endsAt)
  const from = seconds > 0 ? Math.max(ended, now) : ended
  const longest = Date.parse(clock.startedAt) + MAX_STEP_SECONDS * 1000
  const ends = Math.max(Math.min(from + seconds * 1000, longest), now)
  const whole = Math.max(1, second(ends) - second(clock.startedAt))
  clock.endsAt = stamp(ends)
  clock.seconds = Math.min(whole, MAX_STEP_SECONDS)
  // Less of a rest than is left of it is the end of it.
  settle(sitting, now)
  return true
}

// ── Moving along ────────────────────────────────────────────────────────

function endStep(sitting: Sitting, id: number, state: StepState, at: string, did?: Did) {
  const step = stepOf(sitting, id)
  if (!step) return
  step.state = state
  step.at = at
  put(step, 'did', did)
}

/** The place after `id`, when there is one. */
function after(sitting: Sitting, id: number): number | undefined {
  const place = sitting.steps.findIndex((s) => s.id === id)
  return place >= 0 && place + 1 < sitting.steps.length ? place + 1 : undefined
}

/** Go on from `id`: to what is next after it, then to whatever was left
 *  behind, then to nothing. */
function advance(sitting: Sitting, id: number, at: string) {
  const { steps } = sitting
  const start = after(sitting, id) ?? steps.length
  for (let i = start; i < steps.length; i++) {
    const step = steps[i]!
    if (!waiting(step)) continue
    if (!isRest(step)) return enter(sitting, step.id, at)
    // A rest is for what comes straight after it. With that already done
    // there is nothing to rest for.
    if (i === start && waiting(steps[i + 1])) return enter(sitting, step.id, at)
    endStep(sitting, step.id, 'skipped', at)
  }
  pickUp(sitting, at)
}

/** Be on the first step still waiting. The breaks before it are over. */
export function pickUp(sitting: Sitting, at: string) {
  const place = sitting.steps.findIndex((s) => waiting(s) && !isRest(s))
  const over = place < 0 ? sitting.steps : sitting.steps.slice(0, place)
  for (const step of over.filter(waiting)) {
    step.state = 'skipped'
    step.at = at
  }
  if (place < 0) {
    delete sitting.current
    delete sitting.clock
  } else {
    enter(sitting, sitting.steps[place]!.id, at)
  }
}

/** Be on `id`. A rest's clock starts, and so does that of a step with a
 *  time; a set held for a time waits to be told, and a stretch gives that
 *  moment itself. To be on a set that counts is to be done warming up for it. */
function enter(sitting: Sitting, id: number, at: string) {
  sitting.current = id
  delete sitting.clock
  const step = stepOf(sitting, id)
  if (!step) return
  if (isWorkingSet(step)) skipWarmUps(sitting, step.exercise, at)
  if (step.seconds === undefined) return
  if (isStretch(sitting, step)) {
    startClock(sitting, step.seconds, plus(at, STRETCH_LEAD_SECONDS))
  } else if (step.kind !== 'set') {
    startClock(sitting, step.seconds, at)
  }
}

function startClock(sitting: Sitting, seconds: number, at: string) {
  sitting.clock = { startedAt: at, endsAt: plus(at, seconds), seconds }
}

// ── Exercises ───────────────────────────────────────────────────────────

/** Whether the session is at a warm-up set of `exercise`, or the rest after
 *  one. */
function warmingUp(sitting: Sitting, exercise: number | undefined): boolean {
  const step = stepOf(sitting, sitting.current)
  return !!step?.warmup && step.exercise === exercise
}

/** Leave out what is still to come of an exercise's warm-up. */
function skipWarmUps(sitting: Sitting, exercise: number | undefined, at: string) {
  for (const step of sitting.steps) {
    if (step.warmup && waiting(step) && step.exercise === exercise) {
      step.state = 'skipped'
      step.at = at
    }
  }
}

/** The warm-up sets after the one at `place` that were left out with it are to
 *  come again. One skipped by itself has an Undo of its own. */
function bringBackWarmUps(sitting: Sitting, place: number) {
  const { exercise } = sitting.steps[place]!
  let back = false
  for (const step of sitting.steps.slice(place + 1)) {
    if (!step.warmup || step.exercise !== exercise) continue
    if (!isRest(step)) back = step.state === 'skipped' && !sitting.order?.includes(step.id)
    if (back) {
      step.state = 'waiting'
      delete step.at
    }
  }
}

/** What the sets of an exercise still to come ask for, its warm-up left out. */
function setsToCome(sitting: Sitting, exercise: number | undefined): Amount[] {
  if (exercise === undefined) return []
  return sitting.steps
    .filter((s) => s.exercise === exercise && !s.warmup && waiting(s))
    .flatMap((s) => (s.amount ? [s.amount] : []))
}

/** Whether the exercise is lighter, shorter or fewer than planned because
 *  somebody chose so. */
function noteEased(sitting: Sitting, id: number | undefined) {
  if (id === undefined) return
  const sets = sitting.steps.filter((s) => s.exercise === id && isWorkingSet(s))
  const exercise = sitting.exercises?.find((e) => e.id === id)
  if (!exercise) return
  const planned = exercise.planned
  const less = (now: number | undefined, then: number | undefined) =>
    now !== undefined && then !== undefined && now < then - 0.01
  const eased =
    sets.length < planned.sets ||
    sets.some((s) => {
      const asked = s.amount ?? {}
      return (
        less(s.did?.weightKg ?? asked.weightKg, planned.weightKg) ||
        less(asked.reps, planned.reps) ||
        less(asked.seconds, planned.seconds) ||
        less(asked.metres, planned.metres)
      )
    })
  put(exercise, 'eased', eased)
}

/** A weight in kilograms or a distance in metres, when it is one that could be. */
function couldBe(n: number | undefined, max: number): number | undefined {
  return n !== undefined && n !== null && Number.isFinite(n) && n >= 0 && n <= max ? n : undefined
}

/** What was said was done, held to numbers that could be. */
function clean(did: Did): Did {
  const least = (n: number | undefined, max: number) =>
    n === undefined || n === null ? undefined : Math.min(n, max)
  return given<Did>({
    reps: least(did.reps, 1000),
    weightKg: couldBe(did.weightKg, MAX_KG),
    seconds: least(did.seconds, MAX_STEP_SECONDS),
    metres: couldBe(did.metres, MAX_METRES),
    text: cut(did.text ?? '', MAX_TEXT_CHARS) || undefined,
    value: Number.isFinite(did.value) ? did.value : undefined,
  })
}

// ── Warming up (`warmup.rs`) ────────────────────────────────────────────

/** How many sets it takes to get to `weight`, when nobody said. */
function warmUpCount(ramp: Ramp, weight: number): number {
  if (!ramp.bar) return 0
  // The same bar whichever plates are at hand, so that switching them only
  // rounds what there is.
  const bars = weight / KG_BAR
  const sets = bars <= 1.15 ? 0 : bars < 1.5 ? 1 : bars < 2.5 ? 2 : bars < 4 ? 3 : 4
  return ramp.floor ? Math.max(0, sets - 1) : sets
}

/** The warm-up sets before sets of `working`, lightest first. */
export function warmUps(ramp: Ramp, working: Amount): Amount[] {
  const set = (reps: number, weightKg: number | undefined) => given<Amount>({ reps, weightKg })
  const asked =
    ramp.sets === undefined || ramp.sets === null ? undefined : Math.min(ramp.sets, MAX_WARMUP_SETS)
  const weight = working.weightKg
  if (weight === undefined || weight === null || !(weight > 0)) {
    // Nothing to work up to, so it is only an easy set.
    return Array.from({ length: asked ?? 0 }, () => set(5, weight ?? undefined))
  }
  const barKg = ramp.pounds ? 45 * POUND : KG_BAR
  /** The nearest weight that can be put together. */
  const rounded = (kg: number) => {
    const step = ramp.pounds ? 5 * POUND : 2.5
    return Math.round(kg / step) * step
  }
  const sets = asked ?? warmUpCount(ramp, weight)
  if (sets === 0) return []
  const low = !ramp.bar ? weight * 0.5 : ramp.floor ? Math.max(weight * 0.5, barKg * 1.5) : barKg
  const top = Math.max(weight * 0.8, low)
  const weights: number[] = []
  for (let i = 0; i < sets; i++) {
    const kg = rounded(
      sets === 1 ? Math.max(weight * 0.6, low) : low + ((top - low) * i) / (sets - 1),
    )
    const last = weights.at(-1)
    const heavier = last === undefined || kg > last + SAME_KG
    if (kg > 0 && heavier && kg < weight - SAME_KG) weights.push(kg)
  }
  // Asked for by number, the ones there is no weight between for are more of
  // the lightest.
  if (asked !== undefined) {
    const nearest = rounded(low)
    const lightest = weights[0] ?? (nearest > 0 ? Math.min(nearest, weight) : weight)
    while (weights.length < sets) weights.unshift(lightest)
  }
  return weights.map((kg) => {
    const part = kg / weight
    return set(kg <= weights[0]! || part <= 0.51 ? 5 : part <= 0.71 ? 3 : 2, kg)
  })
}

// ── Changing what is left, for this once ────────────────────────────────

/** Change what is left. Whether anything changed: a list that would leave
 *  nothing at all is not a change but a mistake. */
export function change(sitting: Sitting, wanted: TodayChange, at: string): boolean {
  const before = JSON.stringify([sitting.steps, sitting.exercises ?? []])
  const [steps, exercises] = JSON.parse(before) as [Step[], Exercise[]]
  const restore = () => {
    sitting.steps = steps
    if (exercises.length > 0) sitting.exercises = exercises
    else delete sitting.exercises
  }
  if (exercises.length === 0) changeSteps(sitting, wanted.steps ?? [])
  else changeExercises(sitting, wanted.exercises ?? [], wanted.pounds)
  // Nothing may be all that was left.
  const unchanged = same([sitting.steps, sitting.exercises ?? []], [steps, exercises])
  if (sitting.steps.length === 0 || sitting.steps.length > MAX_STEPS || unchanged) {
    restore()
    return false
  }
  for (const exercise of sitting.exercises ?? []) noteEased(sitting, exercise.id)
  // Still on the same step, with the same clock, when there is one.
  const here = sitting.steps.findIndex((s) => s.id === sitting.current)
  const step = sitting.steps[here]
  const stays = waiting(step) && (!isRest(step) || waiting(sitting.steps[here + 1]))
  // A warm-up asked for on the way to the first set comes before it.
  const first =
    step && isWorkingSet(step)
      ? sitting.steps.find((s) => s.warmup && waiting(s) && s.exercise === step.exercise)
      : undefined
  if (!stays) {
    pickUp(sitting, at)
  } else if (first) {
    enter(sitting, first.id, at)
  } else if (step && step.seconds !== steps.find((s) => s.id === step.id)?.seconds) {
    // The minutes added to a clock are the clock's, and stay on it.
    retime(sitting, step, at)
  }
  return true
}

/** The current step made shorter or longer, given a time or relieved of it. */
function retime(sitting: Sitting, step: Step, at: string) {
  if (step.seconds === undefined) delete sitting.clock
  else if (sitting.clock) startClock(sitting, step.seconds, sitting.clock.startedAt)
  // A set held for a time waits to be told.
  else if (step.kind !== 'set') startClock(sitting, step.seconds, at)
}

const nextId = (items: { id: number }[]) => Math.max(0, ...items.map((i) => i.id)) + 1

const clockSeconds = (seconds: number | undefined) =>
  seconds !== undefined && seconds > 0 ? Math.min(seconds, MAX_STEP_SECONDS) : undefined

function changeSteps(sitting: Sitting, wanted: TodayStep[]) {
  let next = nextId(sitting.steps)
  const left = sitting.steps.filter(waiting)
  const steps = sitting.steps.filter((s) => !waiting(s))
  for (const want of wanted) {
    const what = cut(want.what, MAX_WHAT_CHARS)
    if (!what) continue
    const seconds = clockSeconds(want.seconds)
    const held = left.findIndex((s) => s.id === want.id)
    const how = cut(want.how ?? '', MAX_HOW_CHARS)
    if (held >= 0) {
      const step = left.splice(held, 1)[0]!
      step.what = what
      put(step, 'how', how)
      // A rest without a time would never end.
      put(step, 'seconds', isRest(step) ? (seconds ?? step.seconds) : seconds)
      steps.push(step)
    } else if (want.id === undefined || want.id === null) {
      // One with an id of its own was done, or taken away, since.
      steps.push(
        given<Step>({
          id: next++,
          kind: want.rest && seconds !== undefined ? 'rest' : want.ask ? 'ask' : 'do',
          what,
          how: how || undefined,
          n: 1,
          of: 1,
          seconds,
          ask: want.rest ? undefined : (want.ask ?? undefined),
          state: 'waiting',
        }),
      )
    }
  }
  sitting.steps = steps
}

/** The numbers of an exercise in a change, held to what could be. */
function amountOf(want: TodayExercise): Amount {
  const within = (n: number | undefined, max: number) =>
    n === undefined || n === null ? undefined : Math.min(max, Math.max(1, n))
  return given<Amount>({
    reps: within(want.reps, 1000),
    weightKg: couldBe(want.weightKg, MAX_KG),
    seconds: within(want.seconds, MAX_STEP_SECONDS),
    metres: couldBe(want.metres, MAX_METRES),
  })
}

function changeExercises(sitting: Sitting, wanted: TodayExercise[], plates?: boolean) {
  const ids = { step: nextId(sitting.steps) }
  const old = [...(sitting.exercises ?? [])]
  let nextExercise = nextId(old)
  if (plates !== undefined && plates !== null) {
    for (const { ramp } of old) if (ramp) put(ramp, 'pounds', plates)
  }
  // One added today is warmed up for on the same plates as the rest.
  const pounds = plates ?? !!old.find((e) => e.ramp)?.ramp?.pounds
  const oldSteps = sitting.steps
  const stepsOf = (id: number) => oldSteps.filter((s) => s.exercise === id)

  const listed = wanted.map((w) => w.id)
  // What is not in the list keeps the sets it has done, ahead of the rest.
  const exercises: Exercise[] = []
  const steps: Step[] = []
  for (const exercise of old.filter((e) => !listed.includes(e.id))) {
    const kept = stepsOf(exercise.id).filter((s) => !waiting(s))
    if (kept.length > 0) {
      exercises.push(exercise)
      steps.push(...kept)
    }
  }

  for (const want of wanted) {
    const amount = amountOf(want)
    const sets = Math.min(want.sets, MAX_SETS)
    let exercise: Exercise
    let have: Step[] = []
    if (want.id !== undefined && want.id !== null) {
      const place = old.findIndex((e) => e.id === want.id)
      if (place < 0) continue
      exercise = old.splice(place, 1)[0]!
      have = stepsOf(want.id)
      const count = want.warmupSets
      if (count !== undefined && count !== null && exercise.ramp) {
        exercise.ramp.sets = Math.min(count, MAX_WARMUP_SETS)
      }
    } else {
      const name = cut(want.name, MAX_WHAT_CHARS)
      if (!name || sets === 0) continue
      // As the lift before it is rested from. Nobody rests from a stretch.
      const lift = exercises.filter((e) => !e.stretch).at(-1) ?? old.find((e) => !e.stretch)
      const rest = want.stretch ? 0 : (lift?.restSeconds ?? 90)
      exercise = given<Exercise>({
        id: nextExercise++,
        name,
        exercise: want.exercise || undefined,
        measure: want.measure,
        planned: { sets, ...amount },
        restSeconds: rest,
        ramp:
          want.measure === 'weightReps'
            ? given<Ramp>({
                sets: Math.min(want.warmupSets ?? 0, MAX_WARMUP_SETS),
                pounds: pounds || undefined,
              })
            : undefined,
        stretch: want.stretch || undefined,
        sides: want.sides || undefined,
      })
    }
    const resized = resize(exercise, have, sets, amount, ids)
    if (resized.length === 0) continue
    exercises.push(exercise)
    steps.push(...resized)
  }
  if (exercises.length > 0) sitting.exercises = exercises
  else delete sitting.exercises
  sitting.steps = withTheRest(oldSteps, steps)
}

/** An exercise's steps, and those of `old` that are no exercise's: ten minutes
 *  on the bike, a foam roll. Each stays after the exercise it came after, or
 *  after the nearest one before that when it is gone. */
function withTheRest(old: Step[], steps: Step[]): Step[] {
  const there = new Set(steps.map((s) => s.exercise))
  const out = [...steps]
  let follows: number | undefined
  const others: [number | undefined, Step][] = []
  for (const step of old) {
    if (step.exercise === undefined) others.push([follows, step])
    else if (there.has(step.exercise)) follows = step.exercise
  }
  // The last first, so that two in one place keep their order.
  for (const [exercise, step] of others.reverse()) {
    const last =
      exercise === undefined ? undefined : out.filter((s) => s.exercise === exercise).at(-1)
    out.splice(last ? out.indexOf(last) + 1 : 0, 0, step)
  }
  return out
}

/** An exercise's sets and rests, made `sets` long and asking `amount` of
 *  every set still to come, with the warm-up that asks for before them. A set
 *  keeps its number. */
export function resize(
  exercise: Exercise,
  all: Step[],
  sets: number,
  amount: Amount,
  ids: { step: number },
): Step[] {
  const warm = all.filter((s) => s.warmup)
  const have = all.filter((s) => !s.warmup)
  const finished = have.filter((s) => s.kind === 'set' && !waiting(s)).length
  const of = Math.max(sets, finished)
  // With a set done there is nothing left to warm up for, nor with none to do.
  const ramp = finished === 0 && of > 0 ? exercise.ramp : undefined
  const wanted = ramp ? warmUps(ramp, amount) : []
  // Gone through already: a heavier bar brings none back by itself.
  const through = warm.filter((s) => !isRest(s)).length
  if (
    through > 0 &&
    ramp &&
    (ramp.sets === undefined || ramp.sets === null) &&
    !warm.some((s) => waiting(s) && !isRest(s))
  ) {
    wanted.splice(through)
  }
  const warmed = resizeWarmUp(exercise, warm, wanted, ids)
  const out: Step[] = []
  let rests: Step[] = []
  let count = 0
  const fresh = (kind: 'set' | 'rest', what: string): Step => ({
    id: ids.step++,
    kind,
    what,
    exercise: exercise.id,
    n: 1,
    of: 1,
    state: 'waiting',
  })
  // How many of the sets still to come are kept; every one done is.
  let toCome = of - finished
  for (const step of have) {
    if (isRest(step)) {
      rests.push(step)
      continue
    }
    if (waiting(step)) {
      if (toCome === 0) {
        rests = []
        continue
      }
      toCome -= 1
    }
    // The rest goes with the set it is before.
    out.push(...rests, step)
    rests = []
    count += 1
  }
  while (count < of) {
    if (count > 0 && exercise.restSeconds > 0) {
      out.push({ ...fresh('rest', 'Rest'), seconds: exercise.restSeconds })
    }
    out.push(fresh('set', exercise.name))
    count += 1
  }
  let n = 0
  for (const step of out.filter((s) => s.kind === 'set')) {
    n += 1
    step.n = n
    step.of = of
    put(step, 'how', exercise.sides && of > 1 ? (n % 2 ? 'Left side' : 'Right side') : undefined)
    if (waiting(step)) {
      step.amount = { ...amount }
      put(step, 'seconds', amount.seconds)
    }
  }
  return [...warmed, ...out]
}

/** An exercise's warm-up sets made into `wanted`, each with the rest after it.
 *  What is done or skipped stays. */
function resizeWarmUp(
  exercise: Exercise,
  have: Step[],
  wanted: Amount[],
  ids: { step: number },
): Step[] {
  const out: Step[] = []
  let count = 0
  let kept = false
  for (const step of have) {
    // The rest goes with the set it is after.
    if (!isRest(step)) {
      kept = !waiting(step) || count < wanted.length
      if (kept) count += 1
    }
    if (kept) out.push(step)
  }
  const fresh = (kind: 'set' | 'rest', what: string): Step => ({
    id: ids.step++,
    kind,
    what,
    exercise: exercise.id,
    warmup: true,
    n: 1,
    of: 1,
    state: 'waiting',
  })
  const rest = Math.min(exercise.restSeconds, WARMUP_REST_SECONDS)
  while (count < wanted.length) {
    out.push(fresh('set', exercise.name))
    if (rest > 0) out.push({ ...fresh('rest', 'Rest'), seconds: rest })
    count += 1
  }
  out
    .filter((s) => s.kind === 'set')
    .forEach((step, i) => {
      step.n = i + 1
      step.of = count
      if (waiting(step)) put(step, 'amount', wanted[i] && { ...wanted[i] })
    })
  return out
}

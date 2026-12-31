// Workouts written to Apple Health by this iPhone: what its shell is
// recording (`jatayu-app/src/phone/workout.rs`), for the line beside a session
// and the switch in Health's sources. Nothing anywhere else.

import { api, mobileShell } from '../api'
import { onPhoneWorkout } from '../api/transport'
import { quietly } from '../state.svelte'
import type { LoggedWorkout, PhoneRecording, Sitting, Workout } from '../types'
import { phoneSync } from './phonesync.svelte'

class WorkoutHealth {
  /** What the shell said last; null before it was asked. */
  status = $state<PhoneRecording | null>(null)
  /** Events heard, so that a slower answer to a read does not undo one. */
  private heard = 0

  /** Whether this is the phone app on an iPhone. */
  get here(): boolean {
    return mobileShell && phoneSync.status?.platform === 'ios'
  }

  /** Called once, from the root component's script. */
  watch(): void {
    if (!mobileShell) return
    onPhoneWorkout((status) => this.take(status))
    // Which phone this is comes with the first word from its shell.
    const here = $derived(this.here)
    $effect(() => {
      if (here) void this.load()
    })
  }

  async load(): Promise<void> {
    if (!this.here) return
    const before = this.heard
    try {
      const status = await api.phoneWorkoutStatus()
      if (before === this.heard) this.status = status
    } catch (e) {
      void quietly(e)
    }
  }

  /** Whether Apple Health is getting this session. */
  recording(sitting: Sitting): boolean {
    const s = this.status
    return s?.key === `sitting:${sitting.id}` && (s.state === 'live' || s.state === 'later')
  }

  /** Turning it on asks the person, where the iPhone has not. */
  async setOn(on: boolean): Promise<void> {
    this.take(await api.setPhoneWorkouts(on))
  }

  private take(status: PhoneRecording): void {
    this.heard++
    this.status = status
  }
}

export const workoutHealth = new WorkoutHealth()

/** Whether a set of it was done, which is when it starts. */
function begun(workout: Workout): boolean {
  return (workout.exercises ?? []).some((log) => (log.sets ?? []).some((set) => !!set.doneAt))
}

/**
 * What to tell the shell of the workout in Health's logger, when that is not
 * what it was told last. One with no set done is not told yet: it starts with
 * its first set, and what Apple Health records cannot be given another start.
 * `summary` is the workout just finished: a logger closed without one says
 * nothing. Saving may move the open workout onto another (a watch's, over the
 * same time), so the id told can change on the way, and finishing is not
 * matched against the one told before.
 */
export function toTell(
  told: LoggedWorkout | null,
  open: Workout | null,
  summary: Workout | null,
): LoggedWorkout | null {
  const workout = open ?? (told && !told.done ? summary : null)
  if (!workout || (open && !begun(open))) return null
  const next: LoggedWorkout = {
    id: workout.id,
    activity: workout.activity,
    name: workout.name,
    start: workout.start,
    end: workout.end,
    done: !open,
    imported: !!workout.sourceId,
  }
  return JSON.stringify(next) === JSON.stringify(told) ? null : next
}

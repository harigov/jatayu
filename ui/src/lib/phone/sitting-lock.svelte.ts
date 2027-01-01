// The session under way, on the phone's lock screen. The shell makes the cards
// and takes what is pressed there (`jatayu-app/src/phone/sitting.rs`); the page
// hands it the one in front when that changes, and reads again after a press.
// Opened before a press has reached the vault, it asks for what was pressed, so
// that a step done on the lock screen is done here too.
// On an iPhone it also tells the shell of the workout open in Health's logger,
// for Apple Health (`jatayu-app/src/phone/workout.rs`).

import { api, mobileShell } from '../api'
import { onPhoneSitting } from '../api/transport'
import { health } from '../health/health.svelte'
import { sessions } from '../sessions/sessions.svelte'
import { quietly } from '../state.svelte'
import type { LoggedWorkout } from '../types'
import { toTell, workoutHealth } from './workout-health.svelte'

/** Called once, from the root component's script. */
export function watchLockScreen(): void {
  if (!mobileShell) return
  onPhoneSitting((sitting) => {
    sessions.heard(sitting)
    void sessions.refresh()
  })
  const ask = () => void api.phoneSittingPresses().then((p) => sessions.pressedOutside(p), quietly)
  ask()
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') ask()
  })
  $effect(() => {
    const front = $state.snapshot(sessions.standing)
    // Before the first read, and after a lock, no session in front is not
    // news: saying so would take down a lock screen that is still right.
    if (!front && !sessions.overview) return
    const pounds = health.liftingUnit === 'lb'
    // Its alerts there are silent while the sound here is off.
    void api.phoneShowSitting(front, pounds, sessions.soundOn).catch(quietly)
  })
  workoutHealth.watch()
  let told: LoggedWorkout | null = null
  $effect(() => {
    if (!workoutHealth.here) return
    const next = toTell(told, health.logger, health.sessionSummary)
    if (!next) return
    told = next
    void api.phoneFollowWorkout(next).catch(quietly)
  })
}

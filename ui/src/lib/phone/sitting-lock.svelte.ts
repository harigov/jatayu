// The session under way, on the phone's lock screen. The shell makes the cards
// and takes what is pressed there (`jatayu-app/src/phone/sitting.rs`); the page
// hands it the one in front when that changes, and reads again after a press.

import { api, mobileShell } from '../api'
import { onPhoneSitting } from '../api/transport'
import { health } from '../health/health.svelte'
import { sessions } from '../sessions/sessions.svelte'
import { quietly } from '../state.svelte'

/** Called once, from the root component's script. */
export function watchLockScreen(): void {
  if (!mobileShell) return
  onPhoneSitting(() => void sessions.refresh())
  $effect(() => {
    const front = $state.snapshot(sessions.standing)
    // Before the first read, and after a lock, no session in front is not
    // news: saying so would take down a lock screen that is still right.
    if (!front && !sessions.overview) return
    const pounds = health.displayUnit('weight') === 'lb'
    // Its alerts there are silent while the sound here is off.
    void api.phoneShowSitting(front, pounds, sessions.soundOn).catch(quietly)
  })
}

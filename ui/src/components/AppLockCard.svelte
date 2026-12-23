<script lang="ts">
  import { appLock, methodName } from '../lib/applock.svelte'
  import ChoiceRow from './settings/ChoiceRow.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'

  // Settings → Security, on a phone: ask for Face ID, a fingerprint or the
  // passcode before the app shows anything. The shell asks the person as it is
  // turned on or off, so what the switch shows is always what the shell last
  // said, never what was just pressed.

  const AFTER = [
    { label: 'Every time', value: 0 },
    { label: '1 min', value: 60 },
    { label: '5 min', value: 300 },
    { label: '15 min', value: 900 },
  ]

  const view = $derived(appLock.view)
  const on = $derived(view?.on ?? false)
  const after = $derived(view?.afterSeconds ?? 60)
  /** The phone has nothing to ask with, and it is off: there is no turning it
   *  on, and the phone's own sentence says what to do about it. */
  const cannot = $derived(!!view && view.method === null && !on)
</script>

<SettingsSection title="App lock">
  <!-- Answers nothing, so the switch goes straight back to what the view says
       rather than waiting on the person. -->
  <SwitchRow
    label="Ask for {methodName(view?.method)} to open Jatayu"
    hint="Covers Jatayu until it knows it is you. Your vault password is unchanged."
    info="Once you leave Jatayu, the app switcher has no picture of it. Your vault's password is not used for this."
    checked={on}
    disabled={!view || appLock.busy || cannot}
    onchange={() => void appLock.set(!on, after)}
  />
  {#if cannot && view?.reason}<p class="set-pad">{view.reason}</p>{/if}
  {#if on}
    <ChoiceRow
      child
      label="Ask again"
      hint="How long you can be in another app before it asks again."
      value={after}
      options={AFTER}
      disabled={appLock.busy}
      onchange={(seconds: number) => void appLock.set(true, seconds)}
    />
  {/if}
  {#if appLock.error && !appLock.covered}
    <p class="set-pad set-problem" role="alert">{appLock.error}</p>
  {/if}
  <p class="set-pad">
    Notifications still show on the phone's lock screen. Change that in the phone's settings.
  </p>
</SettingsSection>

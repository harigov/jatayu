<script lang="ts">
  // Who this is: a name to be called by, and a town for the weather and for
  // how long it takes to get somewhere. The town is guessed from the time zone
  // and shown to be put right.
  import { api } from '../../lib/api'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { errorMessage } from '../../lib/errors'
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import { aboutWith, townOf } from '../../lib/onboarding/first-run'
  import { focusOnMount } from '../../lib/ui/focus'
  import Stage from './Stage.svelte'

  let { done, skip, onback, at, of }: StepProps = $props()

  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const before = onboarding.answers
  let name = $state(before.callMe)
  const guessed = before.city ? '' : townOf(zone)
  let town = $state(before.city || guessed)
  let busy = $state(false)
  let error = $state<string | null>(null)

  // Somebody setting up again finds what Settings knows, not an empty field.
  void api
    .profile()
    .then((p) => {
      name ||= p.firstName
      if (!before.city && p.location) town = p.location
    })
    .catch(() => {})

  async function next() {
    busy = true
    error = null
    try {
      const now = { ...before, callMe: name.trim(), city: town.trim() }
      const profile = await api.profile()
      await api.saveProfile({
        ...profile,
        firstName: now.callMe || profile.firstName,
        location: now.city || profile.location,
        about: aboutWith(profile.about, before, now),
      })
      if (agent.supported) {
        const settings = await api.agentSettings()
        if (!settings.timezone && zone) await agent.saveSettings({ ...settings, timezone: zone })
      }
      await onboarding.saveAnswers(now)
      await done()
    } catch (e) {
      error = errorMessage(e)
    } finally {
      busy = false
    }
  }
</script>

<Stage
  mark="wing"
  title="What should Jatayu call you?"
  {onback}
  {at}
  {of}
  {error}
  next={{ label: 'Continue', run: next, busy }}
  later={{ label: 'Not now', run: skip }}
>
  <label class="field-label" for="fr-name">First name</label>
  <input
    id="fr-name"
    class="field"
    data-first
    autocomplete="given-name"
    maxlength="200"
    bind:value={name}
    use:focusOnMount
  />
  <label class="field-label second" for="fr-town">Town or city</label>
  <input
    id="fr-town"
    class="field"
    autocomplete="address-level2"
    maxlength="200"
    bind:value={town}
  />
  <p class="hint">
    For the weather and travel times.
    {#if guessed && town === guessed}
      This is a guess from your time zone, so change it if you live somewhere else.
    {/if}
  </p>
</Stage>

<style>
  .second {
    margin-top: var(--sp-4);
  }
  .hint {
    margin: var(--sp-2) 0 0;
  }
</style>

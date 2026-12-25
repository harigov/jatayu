<script lang="ts">
  // Who this is: a name to be called by, and a town for the weather and for
  // how long it takes to get somewhere. The name starts from the computer's
  // account and the town from the time zone, both shown to be put right. The
  // town and the zone are kept even when the screen is passed over, since
  // without them Weather has no place to look at.
  import { api } from '../../lib/api'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { errorMessage } from '../../lib/errors'
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import { aboutWith, splitName, townOf } from '../../lib/onboarding/first-run'
  import { app } from '../../lib/state.svelte'
  import { focusOnMount } from '../../lib/ui/focus'
  import Stage from './Stage.svelte'

  let { done, skip, onback, at, of }: StepProps = $props()

  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const before = onboarding.answers
  const system = splitName(app.boot?.personName)
  let name = $state(before.callMe)
  const guessed = before.city ? '' : townOf(zone)
  const first = before.city || guessed
  let town = $state(first)
  let busy = $state(false)
  let error = $state<string | null>(null)

  // Somebody setting up again finds what Settings knows, not an empty field.
  // The account's name waits for it, so as never to stand in for a saved one.
  void api
    .profile()
    .then((p) => {
      name ||= p.firstName || system.first
      if (p.location && town === first) town = p.location
    })
    .catch(() => {
      name ||= system.first
    })

  /** The device's zone, unless one was chosen already. */
  async function keepZone() {
    if (!agent.supported || !zone) return
    const settings = await api.agentSettings()
    if (!settings.timezone) await agent.saveSettings({ ...settings, timezone: zone })
  }

  async function next() {
    busy = true
    error = null
    try {
      const now = { ...before, callMe: name.trim(), city: town.trim() }
      const profile = await api.profile()
      // A guess nobody touched never takes the place of what is saved.
      const location =
        guessed && town === guessed ? profile.location || now.city : now.city || profile.location
      await api.saveProfile({
        ...profile,
        firstName: now.callMe || profile.firstName,
        // The account's last name goes only with its own first name: somebody
        // who typed another may not be the person the computer is named for.
        lastName: profile.lastName || (now.callMe === system.first ? system.last : ''),
        location,
        about: aboutWith(profile.about, before, now),
      })
      await keepZone()
      await onboarding.saveAnswers(now)
      await done()
    } catch (e) {
      error = errorMessage(e)
    } finally {
      busy = false
    }
  }

  /** "Not now": keep the town shown and the zone where there is none yet. */
  async function pass() {
    if (busy) return
    busy = true
    try {
      const profile = await api.profile()
      if (!profile.location && town.trim())
        await api.saveProfile({ ...profile, location: town.trim() })
      await keepZone()
    } catch {
      // Passing over a screen is never held up by what it saves on the way.
    } finally {
      busy = false
    }
    await skip()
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
  later={{ label: 'Not now', run: pass }}
>
  <label class="field-label" for="fr-name">First name</label>
  <input
    id="fr-name"
    class="field"
    data-first
    autocomplete="given-name"
    autocapitalize="words"
    enterkeyhint="next"
    maxlength="200"
    bind:value={name}
    use:focusOnMount
  />
  <label class="field-label second" for="fr-town">Town or city</label>
  <input
    id="fr-town"
    class="field"
    autocomplete="address-level2"
    autocapitalize="words"
    enterkeyhint="go"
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

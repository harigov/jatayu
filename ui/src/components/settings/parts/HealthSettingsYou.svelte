<script lang="ts">
  // Settings → Health → You: what the app is told about the person, and
  // nothing it guesses. Sex and birth date pick the reference values for
  // daily nutrient figures and heart-rate zones; height, skin tone and the
  // body's look shape the body drawn on the dashboard. Each section's one
  // line says what they are for, so the fields do not each repeat it.
  //
  // Every control saves as it is changed. A number is read when the field is
  // left, kept inside what makes sense, and shown back as understood. A height
  // in feet and inches is two boxes read together, so it saves when focus
  // leaves the pair: saving after the first would fill the second with a 0
  // while somebody is about to type in it.

  import DateField from '../../ui/DateField.svelte'
  import { health } from '../../../lib/health/health.svelte'
  import Loading from '../../ui/Loading.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import NumberRow from '../NumberRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import {
    clampTo,
    cmFromFeet,
    DEFAULT_UNITS,
    feetAndInches,
    showHeight,
    SKIN_TONES,
  } from '../../../lib/health/health'
  import { todayIso } from '../../../lib/time'
  import type { BodyLook, HealthProfile, Sex } from '../../../lib/types'

  const settings = $derived(health.settings)
  const profile = $derived(settings?.profile)

  function saveProfile(patch: Partial<HealthProfile>) {
    const current = health.settings
    if (!current) return
    health.patchSettings({ profile: { ...current.profile, ...patch } })
  }

  function saveLook(patch: Partial<BodyLook>) {
    const current = health.settings
    if (!current) return
    health.patchSettings({
      profile: { ...current.profile, look: { ...current.profile.look, ...patch } },
    })
  }

  /** The latest height reading, in metres, for the "From your readings" line. */
  let heightReading = $state<number | null>(null)
  $effect(() => {
    if (!health.loaded) return
    let gone = false
    void health.latestHeight().then((value) => {
      if (!gone) heightReading = value
    })
    return () => {
      gone = true
    }
  })

  const units = $derived(settings?.units ?? DEFAULT_UNITS)
  const imperial = $derived(units.length === 'in')
  const own = $derived(profile?.heightCm != null ? feetAndInches(profile.heightCm) : null)
  const read = $derived(heightReading !== null ? feetAndInches(heightReading * 100) : null)
  const heightHint = $derived(
    heightReading !== null
      ? `Leave empty to use your latest reading: ${showHeight(heightReading * 100, units)}.`
      : 'Leave empty to use your latest height reading.',
  )

  let feetBox = $state<HTMLInputElement>()
  let inchBox = $state<HTMLInputElement>()
  /** Whether either box was typed in, so that passing through them does not
   *  rewrite a stored height as the nearest whole inch. */
  let typed = false

  function saveFeet() {
    if (!typed || !feetBox || !inchBox) return
    const ft = feetBox.valueAsNumber
    const inches = inchBox.valueAsNumber
    if (Number.isFinite(ft) || Number.isFinite(inches)) {
      saveHeight(clampTo(cmFromFeet(ft || 0, inches || 0), 50, 260))
    } else if (!feetBox.validity.badInput && !inchBox.validity.badInput) saveHeight(null)
    typed = false
    // Shown back as understood: 70 inches comes back as 5 ft 10 in.
    const kept = health.settings?.profile.heightCm
    const shown = kept != null ? feetAndInches(kept) : null
    feetBox.value = shown ? String(shown.ft) : ''
    inchBox.value = shown ? String(shown.inches) : ''
  }

  function leftHeight(e: FocusEvent & { currentTarget: HTMLElement }) {
    if (!e.currentTarget.contains(e.relatedTarget as Node | null)) saveFeet()
  }

  function saveHeight(value: number | null) {
    if (value === null) {
      if (profile?.heightCm != null) saveProfile({ heightCm: null })
      return
    }
    const next = Math.round(value * 10) / 10
    if (next !== profile?.heightCm) saveProfile({ heightCm: next })
  }

  /** What a body looks like before a build is chosen: sex's own, or the
   *  middle when sex is not set, as the core's `BodyLook` reads it. */
  function defaultBuild(sex: Sex | null | undefined): number {
    if (sex === 'female') return 0
    if (sex === 'male') return 1
    return 0.5
  }
</script>

<!-- Its controls save over the loaded settings; drawn before those arrive,
     a change would be dropped and then overwritten. -->
{#if !settings}
  <Loading />
{:else}
  <SettingsSection
    title="You"
    note="Used for daily nutrient amounts, healthy ranges, heart-rate zones and the 3D figure."
  >
    <ChoiceRow
      label="Sex used for calculations"
      value={profile?.sex ?? ''}
      options={[
        { value: '', label: 'Not set' },
        { value: 'female', label: 'Female' },
        { value: 'male', label: 'Male' },
      ]}
      onchange={(sex: string) => saveProfile({ sex: (sex || null) as Sex | null })}
    />
    <SettingRow label="Birth date" for="hs-birth">
      <DateField
        id="hs-birth"
        max={todayIso()}
        value={profile?.birthDate ?? ''}
        onchange={(birthDate: string) => saveProfile({ birthDate: birthDate || null })}
      />
    </SettingRow>
    {#if imperial}
      <SettingRow label="Height" hint={heightHint} for="hs-feet">
        <div class="height" onfocusout={leftHeight}>
          <input
            id="hs-feet"
            bind:this={feetBox}
            class="field set-number"
            type="number"
            inputmode="numeric"
            aria-label="Height, feet"
            min="1"
            max="8"
            value={own?.ft ?? ''}
            placeholder={read ? String(read.ft) : ''}
            oninput={() => (typed = true)}
            onkeydown={(e) => e.key === 'Enter' && saveFeet()}
          />
          <span class="set-unit">ft</span>
          <input
            bind:this={inchBox}
            class="field set-number"
            type="number"
            inputmode="numeric"
            aria-label="Height, inches"
            min="0"
            max="11"
            value={own?.inches ?? ''}
            placeholder={read ? String(read.inches) : ''}
            oninput={() => (typed = true)}
            onkeydown={(e) => e.key === 'Enter' && saveFeet()}
          />
          <span class="set-unit">in</span>
        </div>
      </SettingRow>
    {:else}
      <NumberRow
        label="Height"
        hint={heightHint}
        value={profile?.heightCm ?? null}
        min={50}
        max={260}
        step="any"
        clearable
        placeholder={heightReading !== null ? String(Math.round(heightReading * 100)) : 'Not set'}
        unit="cm"
        onchange={saveHeight}
      />
    {/if}
  </SettingsSection>

  <SettingsSection title="3D figure">
    <SettingRow label="Skin tone" hint="Only changes how the figure looks." stack>
      <div class="skin-tones" role="group" aria-label="Skin tone">
        {#each SKIN_TONES as tone (tone.tone)}
          <button
            type="button"
            class="tone"
            class:on={profile?.skinTone === tone.tone}
            aria-pressed={profile?.skinTone === tone.tone}
            aria-label="Skin tone {tone.label}"
            onclick={() =>
              saveProfile({ skinTone: profile?.skinTone === tone.tone ? null : tone.tone })}
          >
            <span class="swatch" style="background: {tone.color}"></span>
            <span>{tone.label}</span>
          </button>
        {/each}
      </div>
    </SettingRow>
    <SettingRow
      label="Figure shape"
      hint={profile?.look.build == null ? 'Matches your sex setting' : 'Set by you'}
      stack
    >
      <div class="slider-row">
        <span>Wider hips</span>
        <input
          type="range"
          min="0"
          max="1"
          step="0.01"
          aria-label="Figure shape, from wider hips to broader shoulders"
          value={profile?.look.build ?? defaultBuild(profile?.sex)}
          onchange={(e) => saveLook({ build: e.currentTarget.valueAsNumber })}
        />
        <span>Broader shoulders</span>
        <button
          type="button"
          class="btn btn-sm"
          disabled={profile?.look.build == null}
          onclick={() => saveLook({ build: null })}
        >
          Use default
        </button>
      </div>
    </SettingRow>
    <SwitchRow
      label="Match the figure to my weight"
      hint="Uses your latest weight and body fat."
      checked={profile?.look.shapeFromWeight ?? false}
      onchange={(shapeFromWeight: boolean) => saveLook({ shapeFromWeight })}
    />
  </SettingsSection>
{/if}

<style>
  .height {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .skin-tones {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .tone {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    min-width: 36px;
    padding: var(--sp-1);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  .tone:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .tone.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
    color: var(--fg);
  }
  .swatch {
    display: block;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 1px solid var(--border);
  }
  .slider-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .slider-row input[type='range'] {
    flex: 1;
    min-width: 0;
    padding: 0;
    border: none;
    background: transparent;
    accent-color: var(--accent);
  }
  .slider-row input[type='range']:focus {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    box-shadow: none;
  }
</style>

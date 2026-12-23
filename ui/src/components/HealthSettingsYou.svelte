<script lang="ts">
  // Settings → Health → You: what the app is told about the person, and
  // nothing it guesses. Sex and birth date pick the reference values for
  // daily nutrient figures and heart-rate zones; height, skin tone and the
  // body's look shape the body drawn on the dashboard. Each section's one
  // line says what they are for, so the fields do not each repeat it.
  //
  // Every control saves as it is changed. A number is read when the field is
  // left, kept inside what makes sense, and shown back as understood.

  import { health } from '../lib/health.svelte'
  import Loading from './Loading.svelte'
  import ChoiceRow from './settings/ChoiceRow.svelte'
  import NumberRow from './settings/NumberRow.svelte'
  import SettingRow from './settings/SettingRow.svelte'
  import SettingsSection from './settings/SettingsSection.svelte'
  import SwitchRow from './settings/SwitchRow.svelte'
  import { SKIN_TONES } from '../lib/health'
  import { todayIso } from '../lib/time'
  import type { BodyLook, HealthProfile, Sex } from '../lib/types'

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
    note="Used for daily nutrient figures, heart-rate zones and the body on the dashboard."
    info="Nothing is guessed."
  >
    <ChoiceRow
      label="Sex for reference values"
      value={profile?.sex ?? ''}
      options={[
        { value: '', label: 'Not set' },
        { value: 'female', label: 'Female' },
        { value: 'male', label: 'Male' },
      ]}
      onchange={(sex: string) => saveProfile({ sex: (sex || null) as Sex | null })}
    />
    <SettingRow label="Birth date" for="hs-birth">
      <input
        id="hs-birth"
        class="field"
        type="date"
        max={todayIso()}
        value={profile?.birthDate ?? ''}
        onchange={(e) => saveProfile({ birthDate: e.currentTarget.value || null })}
      />
    </SettingRow>
    <NumberRow
      label="Height"
      hint={heightReading !== null
        ? `From your readings: ${Math.round(heightReading * 100)} cm. Leave empty to use it.`
        : 'Leave empty to use your latest height reading.'}
      value={profile?.heightCm ?? null}
      min={50}
      max={260}
      step="any"
      clearable
      placeholder={heightReading !== null ? String(Math.round(heightReading * 100)) : 'Not set'}
      unit="cm"
      onchange={saveHeight}
    />
  </SettingsSection>

  <SettingsSection title="Body look">
    <SettingRow label="Skin tone" hint="Fitzpatrick I–VI." stack>
      <div class="skin-tones" role="group" aria-label="Skin tone, Fitzpatrick scale">
        {#each SKIN_TONES as tone (tone.tone)}
          <button
            type="button"
            class="tone"
            class:on={profile?.skinTone === tone.tone}
            aria-pressed={profile?.skinTone === tone.tone}
            aria-label="Fitzpatrick type {tone.label}"
            title="Fitzpatrick type {tone.label}"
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
      label="Build"
      hint={profile?.look.build == null
        ? 'Following sex'
        : `${Math.round(profile.look.build * 100)}% masculine`}
      stack
    >
      <div class="slider-row">
        <span>Feminine</span>
        <input
          type="range"
          min="0"
          max="1"
          step="0.01"
          aria-label="Body build, from feminine to masculine"
          value={profile?.look.build ?? defaultBuild(profile?.sex)}
          onchange={(e) => saveLook({ build: e.currentTarget.valueAsNumber })}
        />
        <span>Masculine</span>
        <button
          type="button"
          class="btn btn-sm"
          disabled={profile?.look.build == null}
          onclick={() => saveLook({ build: null })}
        >
          Follow sex
        </button>
      </div>
    </SettingRow>
    <SwitchRow
      label="Shape the body from my weight"
      hint="Uses measured weight and body fat."
      checked={profile?.look.shapeFromWeight ?? false}
      onchange={(shapeFromWeight: boolean) => saveLook({ shapeFromWeight })}
    />
  </SettingsSection>
{/if}

<style>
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
    background: var(--bg);
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  .tone:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .tone.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px color-mix(in oklab, var(--accent) 20%, transparent);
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

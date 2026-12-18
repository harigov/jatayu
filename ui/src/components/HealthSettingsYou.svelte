<script lang="ts">
  // Settings → Health → You: what the app is told about the person, and
  // nothing it guesses. Sex and birth date pick the reference values for
  // daily nutrient figures and heart-rate zones; height, skin tone and the
  // body's look shape the body drawn on the dashboard. The section's one
  // hint says what they are for, so the fields do not each repeat it.
  //
  // Every control saves as it is changed. A number is read when the field is
  // left, kept inside what makes sense, and shown back as understood.

  import { health } from '../lib/health.svelte'
  import { SKIN_TONES } from '../lib/health'
  import { todayIso } from '../lib/time'
  import type { BodyLook, HealthProfile, HealthSettings, Sex } from '../lib/types'

  const settings = $derived(health.settings)
  const profile = $derived(settings?.profile)

  function save(patch: Partial<HealthSettings>) {
    const current = health.settings
    if (!current) return
    void health.saveSettings({ ...$state.snapshot(current), ...patch })
  }

  /** A typed number, or `null` for an empty or unreadable field. */
  function typed(raw: string): number | null {
    const s = raw.trim().replace(',', '.')
    if (s === '') return null
    const n = Number(s)
    return Number.isFinite(n) ? n : null
  }

  function clamp(n: number, min: number, max: number): number {
    return Math.min(max, Math.max(min, n))
  }

  function saveProfile(patch: Partial<HealthProfile>) {
    const current = health.settings
    if (!current) return
    save({ profile: { ...current.profile, ...patch } })
  }

  function saveLook(patch: Partial<BodyLook>) {
    const current = health.settings
    if (!current) return
    save({ profile: { ...current.profile, look: { ...current.profile.look, ...patch } } })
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

  function saveHeight(input: HTMLInputElement) {
    const value = typed(input.value)
    if (input.value.trim() === '') {
      input.value = ''
      if (profile?.heightCm != null) saveProfile({ heightCm: null })
      return
    }
    if (value === null) {
      input.value = profile?.heightCm != null ? String(profile.heightCm) : ''
      return
    }
    const next = Math.round(clamp(value, 50, 260) * 10) / 10
    input.value = String(next)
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

<div class="stack hs-tab">
  <section aria-labelledby="hs-you">
    <span class="eyebrow" id="hs-you">You</span>
    <p class="hint">
      Used for daily nutrient figures, heart-rate zones and the body drawn on the dashboard. Nothing
      is guessed.
    </p>
    <div class="you-grid">
      <label class="setting">
        <span>Sex for reference values</span>
        <select
          value={profile?.sex ?? ''}
          onchange={(e) => saveProfile({ sex: (e.currentTarget.value || null) as Sex | null })}
        >
          <option value="">Not set</option>
          <option value="female">Female</option>
          <option value="male">Male</option>
        </select>
      </label>

      <label class="setting">
        <span>Birth date</span>
        <input
          type="date"
          max={todayIso()}
          value={profile?.birthDate ?? ''}
          onchange={(e) => saveProfile({ birthDate: e.currentTarget.value || null })}
        />
      </label>

      <div class="setting">
        <label for="hs-height">Height</label>
        {#if heightReading !== null}
          <small>From your readings: {Math.round(heightReading * 100)} cm</small>
        {/if}
        <span class="with-unit cm">
          <input
            id="hs-height"
            type="number"
            min="50"
            max="260"
            step="any"
            placeholder={heightReading !== null
              ? String(Math.round(heightReading * 100))
              : 'Not set'}
            value={profile?.heightCm != null ? String(profile.heightCm) : ''}
            onchange={(e) => saveHeight(e.currentTarget)}
          />
          cm
        </span>
        <small>Leave empty to use your latest height reading.</small>
      </div>

      <div class="setting">
        <span>Skin tone</span>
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
        <small>Fitzpatrick I–VI.</small>
      </div>
    </div>
  </section>

  <section aria-labelledby="hs-look">
    <span class="eyebrow" id="hs-look">Body look</span>
    <div class="look">
      <div class="setting">
        <div class="build-head">
          <span>Build</span>
          <button
            type="button"
            class="link"
            disabled={profile?.look.build == null}
            onclick={() => saveLook({ build: null })}
          >
            Follow sex
          </button>
        </div>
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
        </div>
        <small>
          {profile?.look.build == null
            ? 'Following sex'
            : `${Math.round(profile.look.build * 100)}% masculine`}
        </small>
      </div>

      <label class="check-row">
        <input
          type="checkbox"
          checked={profile?.look.shapeFromWeight ?? false}
          onchange={(e) => saveLook({ shapeFromWeight: e.currentTarget.checked })}
        />
        <span>
          <b>Shape the body from my weight</b>
          <small>Uses measured weight and body fat.</small>
        </span>
      </label>
    </div>
  </section>
</div>

<style>
  .you-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
    gap: var(--sp-4) var(--sp-5);
    align-items: start;
    min-width: 0;
  }
  .setting .with-unit.cm {
    min-width: 0;
  }
  .setting .with-unit.cm input {
    flex: 1;
    width: auto;
    min-width: 0;
    text-align: left;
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
  .look {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .build-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-3);
    font-size: var(--text-sm);
    font-weight: 550;
    color: var(--fg-muted);
  }
  .build-head .link:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .build-head .link:disabled:hover {
    text-decoration: none;
  }
  .slider-row {
    display: flex;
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

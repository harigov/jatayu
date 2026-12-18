<script lang="ts">
  // Settings → Health → Notices: what the app tells the person, and when.
  // Dose reminders, how long a quiet source may be, and the glucose levels
  // after which a notice is raised. A glucose notice comes after the fact and
  // is not an alarm: a sensor's own alarms stay the safety alarm.
  //
  // Every control saves as it is changed. A number is read when the field is
  // left, kept inside what makes sense, and shown back as understood.

  import { health } from '../lib/health.svelte'
  import { clampTo, digitsFor, fromDisplay, toDisplay, typedNumber } from '../lib/health'
  import Loading from './Loading.svelte'

  const settings = $derived(health.settings)

  // ── glucose notices ───────────────────────────────────────────────────

  let glucoseProblem = $state<string | null>(null)

  /** A glucose threshold, shown in the chosen unit with the decimals it
   *  deserves: 3.9 mmol/L, 70 mg/dL. */
  function glucoseShown(value: number | null | undefined): string {
    if (value === null || value === undefined || !settings) return ''
    const digits = digitsFor('blood_glucose', settings.units)
    const v = toDisplay('blood_glucose', value, settings.units)
    return String(Number(v.toFixed(digits)))
  }

  function setGlucose(which: 'glucoseLow' | 'glucoseHigh', value: number | null) {
    health.patchSettings(which === 'glucoseLow' ? { glucoseLow: value } : { glucoseHigh: value })
  }

  function saveGlucose(which: 'glucoseLow' | 'glucoseHigh', input: HTMLInputElement) {
    const current = health.settings
    if (!current) return
    glucoseProblem = null
    const old = current[which] ?? null
    if (input.value.trim() === '') {
      input.value = ''
      if (old !== null) setGlucose(which, null)
      return
    }
    const n = typedNumber(input.value)
    if (n === null) {
      input.value = glucoseShown(old)
      return
    }
    const next = Math.round(clampTo(fromDisplay('blood_glucose', n, current.units), 40, 400))
    const other = which === 'glucoseLow' ? current.glucoseHigh : current.glucoseLow
    const lowest = which === 'glucoseLow' ? next : other
    const highest = which === 'glucoseLow' ? other : next
    if (lowest !== null && lowest !== undefined && highest !== null && highest !== undefined) {
      if (lowest >= highest) {
        glucoseProblem = 'The low threshold has to be below the high one.'
        input.value = glucoseShown(old)
        return
      }
    }
    input.value = glucoseShown(next)
    if (next !== old) setGlucose(which, next)
  }

  // ── reminders and quiet sources ───────────────────────────────────────

  function saveStale(input: HTMLInputElement) {
    const current = health.settings
    if (!current) return
    const n = typedNumber(input.value)
    const hours = n === null ? current.staleHours : Math.round(clampTo(n, 1, 720))
    input.value = String(hours)
    if (hours !== current.staleHours) health.patchSettings({ staleHours: hours })
  }
</script>

{#if !settings}
  <Loading />
{:else}
  <div class="stack hs-tab">
    <section aria-labelledby="hs-notices">
      <span class="eyebrow" id="hs-notices">Reminders</span>
      <label class="check-row">
        <input
          type="checkbox"
          checked={settings.doseReminders}
          onchange={(e) => health.patchSettings({ doseReminders: e.currentTarget.checked })}
        />
        <span>
          <b>Remind me when a dose is due</b>
          <small>
            A notice at the time you set for each medicine. It never says whether to take it or how
            much.
          </small>
        </span>
      </label>
      <label class="row-setting">
        <span>
          <b>Body check-in reminder</b>
          <small>
            After you have checked in, a nudge every few weeks to take a few fresh photos.
          </small>
        </span>
        <select
          class="reminder-select"
          value={settings.bodyCheckinWeeks}
          onchange={(e) =>
            health.patchSettings({ bodyCheckinWeeks: Number(e.currentTarget.value) })}
        >
          <option value={0}>Off</option>
          <option value={2}>Every 2 weeks</option>
          <option value={4}>Every 4 weeks</option>
          {#if ![0, 2, 4].includes(settings.bodyCheckinWeeks)}
            <option value={settings.bodyCheckinWeeks}>
              Every {settings.bodyCheckinWeeks} weeks
            </option>
          {/if}
        </select>
      </label>
      <label class="row-setting">
        <span>
          <b>Tell me when a source goes quiet</b>
          <small>
            If the phone, say, has not sent anything for this long, you get one notice a day until
            it does.
          </small>
        </span>
        <span class="with-unit">
          <input
            type="number"
            min="1"
            max="720"
            value={settings.staleHours}
            onchange={(e) => saveStale(e.currentTarget)}
          />
          hours
        </span>
      </label>
    </section>

    <section aria-labelledby="hs-glucose">
      <span class="eyebrow" id="hs-glucose">Glucose notices</span>
      <p class="hint">
        Jatayu can tell you afterwards that your glucose went below or above these. It is a notice
        in the app, never an alarm: your sensor’s own alarms stay your safety alarm, and nothing
        here is advice about what your range should be. Leave one empty for no notice.
      </p>
      <label class="row-setting">
        <span><b>Below</b></span>
        <span class="with-unit">
          <input
            type="number"
            step="any"
            placeholder="None"
            value={glucoseShown(settings.glucoseLow)}
            onchange={(e) => saveGlucose('glucoseLow', e.currentTarget)}
          />
          {settings.units.glucose}
        </span>
      </label>
      <label class="row-setting">
        <span><b>Above</b></span>
        <span class="with-unit">
          <input
            type="number"
            step="any"
            placeholder="None"
            value={glucoseShown(settings.glucoseHigh)}
            onchange={(e) => saveGlucose('glucoseHigh', e.currentTarget)}
          />
          {settings.units.glucose}
        </span>
      </label>
      {#if glucoseProblem}<p class="error" role="alert">{glucoseProblem}</p>{/if}
    </section>
  </div>
{/if}

<style>
  .reminder-select {
    flex: none;
    min-width: 9.5rem;
  }
</style>

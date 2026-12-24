<script lang="ts">
  // Settings → Health → Reminders: what the app tells the person, and when.
  // Dose reminders, how long a quiet source may be, and the glucose levels
  // after which a notice is raised. A glucose notice comes after the fact and
  // is not an alarm: a sensor's own alarms stay the safety alarm.
  //
  // Every control saves as it is changed. A number is read when the field is
  // left, kept inside what makes sense, and shown back as understood.

  import { health } from '../../../lib/health/health.svelte'
  import { clampTo, digitsFor, fromDisplay, toDisplay } from '../../../lib/health/health'
  import Loading from '../../ui/Loading.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import NumberRow from '../NumberRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  const settings = $derived(health.settings)

  // ── glucose notices ───────────────────────────────────────────────────

  let glucoseProblem = $state<string | null>(null)

  /** A glucose threshold, shown in the chosen unit with the decimals it
   *  deserves: 3.9 mmol/L, 70 mg/dL. */
  function glucoseShown(value: number | null | undefined): number | null {
    if (value === null || value === undefined || !settings) return null
    const digits = digitsFor('blood_glucose', settings.units)
    const v = toDisplay('blood_glucose', value, settings.units)
    return Number(v.toFixed(digits))
  }

  function setGlucose(which: 'glucoseLow' | 'glucoseHigh', value: number | null) {
    health.patchSettings(which === 'glucoseLow' ? { glucoseLow: value } : { glucoseHigh: value })
  }

  function saveGlucose(which: 'glucoseLow' | 'glucoseHigh', n: number | null) {
    const current = health.settings
    if (!current) return
    glucoseProblem = null
    const old = current[which] ?? null
    if (n === null) {
      if (old !== null) setGlucose(which, null)
      return
    }
    const next = Math.round(clampTo(fromDisplay('blood_glucose', n, current.units), 40, 400))
    const other = which === 'glucoseLow' ? current.glucoseHigh : current.glucoseLow
    const lowest = which === 'glucoseLow' ? next : other
    const highest = which === 'glucoseLow' ? other : next
    if (lowest !== null && lowest !== undefined && highest !== null && highest !== undefined) {
      if (lowest >= highest) {
        glucoseProblem = 'The low threshold has to be below the high one.'
        return
      }
    }
    if (next !== old) setGlucose(which, next)
  }

  // ── reminders and quiet sources ───────────────────────────────────────

  /** The body check-in's choices, the odd one stored elsewhere included. */
  function checkins(weeks: number): { value: number; label: string }[] {
    const all = [0, 2, 4].includes(weeks) ? [0, 2, 4] : [0, 2, 4, weeks]
    return all.map((w) => ({ value: w, label: w === 0 ? 'Off' : `Every ${w} weeks` }))
  }

  function saveStale(hours: number | null) {
    const current = health.settings
    if (!current || hours === null) return
    if (hours !== current.staleHours) health.patchSettings({ staleHours: hours })
  }
</script>

{#if !settings}
  <Loading />
{:else}
  <SettingsSection title="Reminders">
    <SwitchRow
      label="Remind me when a dose is due"
      hint="At the time you set for each medicine. It never says whether or how much to take."
      checked={settings.doseReminders}
      onchange={(doseReminders: boolean) => health.patchSettings({ doseReminders })}
    />
    <ChoiceRow
      label="Body check-in reminder"
      hint="After you have checked in, a nudge to take a few fresh photos."
      value={settings.bodyCheckinWeeks}
      options={checkins(settings.bodyCheckinWeeks)}
      onchange={(bodyCheckinWeeks: number) => health.patchSettings({ bodyCheckinWeeks })}
    />
    <NumberRow
      label="Tell me when a source goes quiet"
      hint="One notice a day until it sends something again."
      info="How long a source, your phone for one, may send nothing before you are told."
      value={settings.staleHours}
      min={1}
      max={720}
      unit="hours"
      onchange={saveStale}
    />
  </SettingsSection>

  <SettingsSection
    title="Glucose notices"
    note="Told afterwards, never an alarm: your sensor’s own alarms stay your safety alarm."
    info="A notice in the app that your glucose went below or above these. Nothing here is advice about what your range should be. Leave one empty for no notice."
  >
    <NumberRow
      label="Below"
      value={glucoseShown(settings.glucoseLow)}
      step="any"
      clearable
      placeholder="None"
      unit={settings.units.glucose}
      onchange={(n: number | null) => saveGlucose('glucoseLow', n)}
    />
    <NumberRow
      label="Above"
      value={glucoseShown(settings.glucoseHigh)}
      step="any"
      clearable
      placeholder="None"
      unit={settings.units.glucose}
      onchange={(n: number | null) => saveGlucose('glucoseHigh', n)}
    />
    {#if glucoseProblem}<p class="set-pad set-problem" role="alert">{glucoseProblem}</p>{/if}
  </SettingsSection>
{/if}

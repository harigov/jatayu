<script lang="ts">
  // The morning brief: on or off, and when. Quiet hours are asked with it,
  // since a brief at 7:30 and a notification at 3:00 are the same question,
  // and so is leave to notify at all.
  import { onMount } from 'svelte'
  import { api, mobileShell } from '../../lib/api'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { DEFAULT_HOUSE_RULES } from '../../lib/brief/brief'
  import { briefs } from '../../lib/brief/brief.svelte'
  import { timeOfDay } from '../../lib/format'
  import { errorMessage } from '../../lib/errors'
  import { addMinutes } from '../../lib/onboarding/interview'
  import { onboarding, type StepProps } from '../../lib/onboarding/onboarding.svelte'
  import { app } from '../../lib/state.svelte'
  import { mayNotify } from '../../lib/ui/notify.svelte'
  import type { HouseRules } from '../../lib/types'
  import HouseRulesRows from '../brief/HouseRulesRows.svelte'
  import Stage from './Stage.svelte'

  let { done, skip, onback, at, of }: StepProps = $props()

  /** The brief is there when somebody has been up half an hour. */
  const AFTER_WAKING = 30
  /** How late it is still written: `BriefKind::grace_minutes`. */
  const GRACE = 240
  const QUIET_FROM = '22:00'
  const QUIET_TO = '07:00'

  const before = onboarding.answers
  let time = $state((before.wake && addMinutes(before.wake, AFTER_WAKING)) || '07:30')
  let quiet = $state(true)
  /** The quiet hours they keep already, which are theirs. */
  let kept = $state.raw<{ start: string; end: string } | null>(null)
  const quietFrom = $derived(kept?.start ?? QUIET_FROM)
  /** Never past the brief itself, which would have to wait for it. */
  const quietTo = $derived(
    kept?.end ?? (time && time < QUIET_TO && time > '03:00' ? time : QUIET_TO),
  )
  /** The brief is written where the vault is kept. */
  const here = app.remote ? 'your computer' : mobileShell ? 'this phone' : 'this computer'
  /** "07:30" as this person reads a clock. */
  const clock = (at: string) => timeOfDay(new Date(`2000-01-01T${at || '07:30'}`))
  let rules = $state.raw<HouseRules>(DEFAULT_HOUSE_RULES)
  /** Changed here, or read from what is kept: the defaults alone are not
   *  written over rules that could not be read. */
  let touched = false
  let read = false
  function change(patch: Partial<HouseRules>) {
    touched = true
    rules = { ...rules, ...patch }
  }
  let busy = $state(false)
  let error = $state<string | null>(null)

  // Setup gone through again starts from what is set.
  onMount(async () => {
    await Promise.all([briefs.start(), agent.loadSettings()])
    const routine = briefs.routineOf('morning')
    const hours = agent.settings?.quietHours
    if (briefs.book) {
      read = true
      if (!touched) rules = $state.snapshot(briefs.book.rules)
    }
    if (routine?.trigger.type === 'schedule' && routine.trigger.at) time = routine.trigger.at
    if (hours?.enabled) kept = { start: hours.start, end: hours.end }
    else if (routine) quiet = false
  })

  async function next() {
    busy = true
    error = null
    try {
      const routine = await api.setBrief('morning', true)
      if (routine.trigger.type === 'schedule')
        await api.saveRoutine({ ...routine, trigger: { ...routine.trigger, at: time } })
      const settings = await api.agentSettings()
      await agent.saveSettings({
        ...settings,
        quietHours: { enabled: quiet, start: quietFrom, end: quietTo },
      })
      // Optional, so never in the way of going on.
      if (read || touched) await api.saveHouseRules(rules).catch(() => {})
      // Asked here, where the reason is on the screen. Without it the brief is
      // on Home all the same.
      void mayNotify()
      await done()
    } catch (e) {
      error = errorMessage(e)
    } finally {
      busy = false
    }
  }
</script>

<Stage
  mark={{ app: 'sun', tint: 'var(--app-calendar)' }}
  title="Start the day with a brief"
  line="One short page every morning: your day, what’s waiting on you, and what can wait."
  {onback}
  {at}
  {of}
  {error}
  next={{ label: 'Turn it on', run: next, busy, disabled: !time }}
  later={{ label: 'Not now', run: skip }}
>
  <div class="row">
    <label for="fr-time">Ready at</label>
    <input id="fr-time" class="field" type="time" bind:value={time} />
  </div>
  <label class="check-row">
    <input type="checkbox" bind:checked={quiet} />
    <span>
      <b>Keep quiet from {clock(quietFrom)} to {clock(quietTo)}</b>
      <small>Notifications wait until morning. Change this in Settings → Notifications.</small>
    </span>
  </label>
  <div class="set-card house">
    <HouseRulesRows {rules} onchange={change} nested show="daysOff" />
  </div>
  <details class="more">
    <summary>A few more</summary>
    <div class="set-card house">
      <HouseRulesRows {rules} onchange={change} nested show="more" />
    </div>
  </details>
  {#snippet under()}
    If {here} is asleep at {clock(time)}, the brief is written when it wakes. After {clock(
      addMinutes(time, GRACE),
    )}, it waits for the next morning.
  {/snippet}
</Stage>

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-4);
    min-height: 44px;
    margin-bottom: var(--sp-3);
  }
  .row .field {
    width: auto;
  }
  .house {
    margin-top: var(--sp-4);
    text-align: left;
  }
  .more summary {
    display: flex;
    align-items: center;
    min-height: 44px;
    margin-top: var(--sp-2);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
    cursor: pointer;
  }
  .more .house {
    margin-top: 0;
  }
</style>

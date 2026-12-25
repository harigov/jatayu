<script lang="ts">
  // What matters now, and the days the assistant leaves the person be: the two
  // things About you holds that the assistant's day reads.
  //
  // Both write as they are changed, each with its own control, and that is
  // deliberate: a sentence typed into a box that waits for a distant Save is a
  // sentence that does not get said. So this is not part of the profile's
  // draft, and About you gives it a tab with no Save.

  import DateField from '../../ui/DateField.svelte'
  import { assistantDay } from '../../../lib/assistant/assistant-day.svelte'
  import Loading from '../../ui/Loading.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import { friendlyDate, longDate } from '../../../lib/format'

  /** When a priority was said, as part of a sentence: "today", "on Monday", "on 3 November". */
  function saidWhen(iso: string): string {
    const when = friendlyDate(iso)
    if (when === 'Today' || when === 'Yesterday') return when.toLowerCase()
    return `on ${when}`
  }
  import type { Pause, PriorityHorizon } from '../../../lib/types'

  void assistantDay.load()

  const view = $derived(assistantDay.view)

  // ── What matters now ─────────────────────────────────────────────────

  const HORIZONS: { id: PriorityHorizon; label: string; placeholder: string }[] = [
    { id: 'month', label: 'This month', placeholder: 'Ship the beta; run three times a week' },
    { id: 'week', label: 'This week', placeholder: 'Finish the quarterly review; call Mom' },
    { id: 'day', label: 'Today', placeholder: 'The one thing that has to happen' },
  ]
  let said = $state<Record<PriorityHorizon, string>>({ month: '', week: '', day: '' })
  /** The box being typed in, which a re-read must not overwrite. */
  let typing = $state<PriorityHorizon | null>(null)
  let priorityError = $state<string | null>(null)

  $effect(() => {
    const p = view?.priorities
    if (!p) return
    for (const h of HORIZONS) {
      if (typing !== h.id) said[h.id] = p[h.id]?.text ?? ''
    }
  })

  async function commit(h: PriorityHorizon) {
    typing = null
    const was = view?.priorities[h]?.text ?? ''
    const now = said[h].trim()
    if (now === was) return
    priorityError = null
    try {
      await assistantDay.setPriority(h, now)
    } catch (e) {
      priorityError = e instanceof Error ? e.message : String(e)
    }
  }

  // ── Days it leaves you be ────────────────────────────────────────────

  let from = $state('')
  let to = $state('')
  let why = $state('')
  let pauseError = $state<string | null>(null)
  let pausing = $state(false)

  const addable = $derived(!!from && !!to && from <= to)

  async function writePauses(next: Pause[]) {
    pausing = true
    pauseError = null
    try {
      await assistantDay.savePauses(next)
      return true
    } catch (e) {
      pauseError = e instanceof Error ? e.message : String(e)
      return false
    } finally {
      pausing = false
    }
  }
  async function addPause() {
    if (!addable || pausing) return
    const entry: Pause = { from, to, ...(why.trim() ? { why: why.trim() } : {}) }
    const next = [...(view?.pauses ?? []), entry].sort((a, b) => a.from.localeCompare(b.from))
    if (await writePauses(next)) {
      from = ''
      to = ''
      why = ''
    }
  }
  async function removePause(at: number) {
    if (pausing || !view) return
    await writePauses(view.pauses.filter((_, i) => i !== at))
  }
  function span(p: Pause): string {
    return p.from === p.to ? longDate(p.from) : `${longDate(p.from)} to ${longDate(p.to)}`
  }
</script>

{#if !view}
  {#if assistantDay.error}
    <p class="error" role="alert">{assistantDay.error}</p>
  {:else}
    <Loading centred />
  {/if}
{:else}
  <SettingsSection
    title="What matters now"
    note="In your own words, and expected to change. Saved as you leave each box."
    info="Jatayu asks when these get old and notices when your days drift from them."
  >
    {#each HORIZONS as h (h.id)}
      {@const p = view.priorities[h.id]}
      <SettingRow
        label={h.label}
        for="priority-{h.id}"
        hint={p
          ? p.fresh
            ? `Said ${saidWhen(p.setOn)}.`
            : `Said ${saidWhen(p.setOn)}, still true?`
          : null}
        stack
      >
        <input
          id="priority-{h.id}"
          class="field"
          bind:value={said[h.id]}
          placeholder={h.placeholder}
          maxlength="300"
          onfocus={() => (typing = h.id)}
          onblur={() => void commit(h.id)}
          onkeydown={(e) => {
            if (e.key !== 'Enter' || e.isComposing) return
            e.preventDefault()
            e.currentTarget.blur()
          }}
        />
      </SettingRow>
    {/each}
    {#if priorityError}<p class="set-pad set-problem" role="alert">{priorityError}</p>{/if}
  </SettingsSection>

  <SettingsSection
    title="Days off"
    note="Vacation or sick days. Habits aren’t expected, and Jatayu leaves you be."
    info="Days off don’t break streaks. Saved as you add or remove them."
  >
    {#if view.pauses.length > 0}
      <ul class="set-list" aria-label="Days off">
        {#each view.pauses as p, i (p.from + p.to + (p.why ?? ''))}
          <li>
            <span class="set-item">
              {span(p)}
              {#if p.why}<small>{p.why}</small>{/if}
            </span>
            <button
              class="btn btn-sm btn-ghost-danger"
              aria-label="Remove days off {span(p)}"
              disabled={pausing}
              onclick={() => void removePause(i)}
            >
              Remove
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="set-pad set-empty">None.</p>
    {/if}

    <div class="set-pad add" role="group" aria-label="Add days off">
      <div class="day">
        <label for="off-from">From</label>
        <DateField id="off-from" bind:value={from} />
      </div>
      <div class="day">
        <label for="off-to">To (inclusive)</label>
        <DateField id="off-to" bind:value={to} min={from} />
      </div>
      <label class="why">
        Why
        <input
          class="field"
          bind:value={why}
          placeholder="Vacation"
          maxlength="100"
          onkeydown={(e) => {
            if (e.key !== 'Enter' || e.isComposing) return
            e.preventDefault()
            void addPause()
          }}
        />
      </label>
      <button
        class="btn btn-outline"
        disabled={!addable || pausing}
        onclick={() => void addPause()}
      >
        Add
      </button>
    </div>
    {#if pauseError}<p class="set-pad set-problem" role="alert">{pauseError}</p>{/if}
  </SettingsSection>
{/if}

<style>
  small {
    display: block;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
  .add {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-3);
  }
  .add label.why,
  .day {
    display: flex;
    flex: 1 1 9rem;
    flex-direction: column;
    gap: var(--sp-1);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .add .why {
    flex-basis: 12rem;
  }
</style>

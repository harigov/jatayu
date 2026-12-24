<script lang="ts">
  // The trackers nobody logs: each follows one measure of how you speak in
  // meetings, a point a meeting.
  //
  // They are apart from the trackers kept by hand because nothing about them
  // is typed in: no unit to pick, no usual amount, no chip on a journal. One
  // press makes one, and what is left to say is which meetings it follows.
  // Trackers whose source this version cannot read are listed here too, by
  // name, so that they do not look to have vanished.

  import {
    circumstanceWords,
    conditionsOf,
    isLoudness,
    isMeasured,
    isScore,
    isUnknownSource,
    LOUDNESS,
    microphonesOf,
    sameOnly,
    UNKNOWN_SOURCE_WORDS,
    UNTRUSTED_SCORE_WORDS,
  } from '../../lib/trackers/measures'
  import { measures } from '../../lib/trackers/measures.svelte'
  import { api } from '../../lib/api'
  import { notify } from '../../lib/ui/notify.svelte'
  import { quietly } from '../../lib/errors'
  import { addDays } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { fromMeasurePreset, offeredMeasurePresets } from '../../lib/trackers/tracker-presets'
  import type { MeasurePreset } from '../../lib/trackers/tracker-presets'
  import type { Only, Point, Tracker } from '../../lib/types'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import TrackerIcon from './TrackerIcon.svelte'

  /** How far back to look for what can be told apart. */
  const RECENT_DAYS = 90

  const followed = $derived(tracking.trackers.filter((t) => isMeasured(t) || isUnknownSource(t)))
  const offered = $derived(offeredMeasurePresets(measures.entries))

  /** The tracker whose meetings are being chosen. */
  let open = $state<string | null>(null)
  /** Recent points of the open tracker's measure, and its series' titles. */
  let points = $state.raw<Point[]>([])
  let names = $state.raw(new Map<string, string>())
  /** Microphones to choose from, while loudness is being added. */
  let mics = $state<string[] | null>(null)
  let pendingDelete = $state<Tracker | null>(null)

  $effect(() => {
    void measures.refresh()
  })

  async function recent(measure: string): Promise<Point[]> {
    const to = currentDay()
    try {
      return await api.measurePoints({
        from: addDays(to, 1 - RECENT_DAYS),
        to,
        measures: [{ measure }],
      })
    } catch (e) {
      await quietly(e)
      return []
    }
  }

  const onlyOf = (t: Tracker): Only[] => (t.source?.type === 'measure' ? (t.source.only ?? []) : [])

  /** Is there one already that a second press would only repeat? */
  function already(preset: MeasurePreset): boolean {
    // Loudness is one tracker a microphone, so another is always possible.
    if (preset.measure === LOUDNESS) return false
    return tracking.trackers.some(
      (t) =>
        !t.archived &&
        t.source?.type === 'measure' &&
        t.source.measure === preset.measure &&
        onlyOf(t).length === 0,
    )
  }

  async function make(preset: MeasurePreset, mic: string | null = null) {
    mics = null
    const made = await tracking.addTracker(preset.name, 'amount')
    if (!made) return
    await tracking.saveTracker(
      fromMeasurePreset($state.snapshot(made), preset, $state.snapshot(measures.entries), mic),
    )
  }

  async function press(preset: MeasurePreset) {
    if (preset.measure !== LOUDNESS) {
      await make(preset)
      return
    }
    const followedMics = new Set(
      tracking.trackers
        .filter((t) => !t.archived && isLoudness(t))
        .flatMap((t) => onlyOf(t))
        .flatMap((o) => (o.key === 'mic' && o.is.type === 'text' ? [o.is.value] : [])),
    )
    const seen = microphonesOf(await recent(LOUDNESS))
    const free = seen.filter((m) => !followedMics.has(m))
    if (free.length === 1) await make(preset, free[0])
    else if (free.length > 1) mics = free
    else {
      notify.info(
        seen.length > 0
          ? 'Each microphone your meetings name is followed already.'
          : 'No recent meeting says which microphone it was heard on.',
        { key: 'measure:mic' },
      )
    }
  }

  async function choose(tracker: Tracker) {
    if (open === tracker.id) {
      open = null
      return
    }
    open = tracker.id
    points = []
    names = new Map()
    if (tracker.source?.type !== 'measure') return
    const found = await recent(tracker.source.measure)
    const titles = await measures.seriesNames(found)
    if (open !== tracker.id) return
    points = found
    names = titles
  }

  const KEYS = [
    { key: 'mic', label: 'Microphone', any: 'Any microphone' },
    { key: 'group', label: 'Size', any: 'Any size' },
    { key: 'series', label: 'Meeting', any: 'Any meeting' },
  ]

  /** What one field can be set to: what recent meetings carry, and what the
   *  tracker is set to now even if none lately did. */
  function choices(tracker: Tracker, key: string): { only: Only; label: string }[] {
    const found: { only: Only; label: string }[] = conditionsOf(points, names).filter(
      (c) => c.only.key === key,
    )
    for (const only of onlyOf(tracker)) {
      if (only.key !== key || found.some((c) => sameOnly(c.only, only))) continue
      found.push({ only, label: circumstanceWords(key, only.is, names) })
    }
    return found
  }

  function chosen(tracker: Tracker, key: string): string {
    const only = onlyOf(tracker).find((o) => o.key === key)
    if (!only) return ''
    return String(choices(tracker, key).findIndex((c) => sameOnly(c.only, only)))
  }

  async function narrow(tracker: Tracker, key: string, index: string) {
    if (tracker.source?.type !== 'measure') return
    const next = index === '' ? null : choices(tracker, key)[Number(index)]?.only
    const only = onlyOf(tracker).filter((o) => o.key !== key)
    if (next) only.push(next)
    await tracking.saveTracker({
      ...$state.snapshot(tracker),
      source: { ...tracker.source, only: $state.snapshot(only) },
    })
  }

  async function rename(tracker: Tracker, name: string) {
    const next = name.trim().slice(0, 80)
    if (!next || next === tracker.name) return
    await tracking.saveTracker({ ...$state.snapshot(tracker), name: next })
  }

  async function setArchived(tracker: Tracker, archived: boolean) {
    open = null
    await tracking.saveTracker({ ...$state.snapshot(tracker), archived })
  }

  function summary(tracker: Tracker): string {
    if (isUnknownSource(tracker)) return UNKNOWN_SOURCE_WORDS
    if (tracker.archived) return 'Archived'
    const source = tracker.source
    if (source?.type === 'measure' && isScore(source.measure) && measures.loaded) {
      if (!measures.entries.some((e) => e.key === source.measure)) return UNTRUSTED_SCORE_WORDS
    }
    const only = onlyOf(tracker)
    return only.length > 0
      ? only.map((o) => circumstanceWords(o.key, o.is, names)).join(', ')
      : 'All meetings'
  }
</script>

{#if offered.length > 0 || followed.length > 0}
  <p class="glabel">Follow how you speak in meetings</p>
{/if}

{#if followed.length > 0}
  <ul class="followed">
    {#each followed as tracker (tracker.id)}
      <li>
        <div class="head">
          <TrackerIcon name={tracker.icon} color={tracker.color} size={30} />
          <div class="what">
            <span class="name">{tracker.name}</span>
            <span class="sub">{summary(tracker)}</span>
          </div>
          {#if !isUnknownSource(tracker)}
            {#if tracker.archived}
              <button class="link" onclick={() => setArchived(tracker, false)}>Restore</button>
            {:else}
              <button
                class="link"
                aria-expanded={open === tracker.id}
                onclick={() => choose(tracker)}
              >
                Change
              </button>
            {/if}
          {/if}
        </div>
        {#if open === tracker.id}
          <div class="body">
            <label>
              <span>Name</span>
              <input
                value={tracker.name}
                onchange={(e) => void rename(tracker, e.currentTarget.value)}
              />
            </label>
            {#each KEYS as k (k.key)}
              {@const options = choices(tracker, k.key)}
              {#if options.length > 0}
                <label>
                  <span>{k.label}</span>
                  <select
                    value={chosen(tracker, k.key)}
                    onchange={(e) => void narrow(tracker, k.key, e.currentTarget.value)}
                  >
                    <!-- Loudness from two microphones cannot be told apart
                         from a change of voice, so it keeps to one. -->
                    {#if !(k.key === 'mic' && isLoudness(tracker))}
                      <option value="">{k.any}</option>
                    {/if}
                    {#each options as option, i (i)}
                      <option value={String(i)}>{option.label}</option>
                    {/each}
                  </select>
                </label>
              {/if}
            {/each}
            <div class="foot">
              <button class="link" onclick={() => setArchived(tracker, true)}>Archive</button>
              <button class="link danger" onclick={() => (pendingDelete = tracker)}>Delete…</button>
            </div>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

{#if offered.length > 0}
  <div class="presets">
    {#each offered as preset (preset.measure)}
      <button
        class="preset"
        disabled={already(preset)}
        style="--c: {preset.color}"
        onclick={() => press(preset)}
      >
        <TrackerIcon name={preset.icon} color={preset.color} size={22} />
        {preset.name}
      </button>
    {/each}
  </div>
{/if}

{#if mics}
  {@const loudness = offered.find((p) => p.measure === LOUDNESS)}
  <div class="mics" role="group" aria-label="Which microphone">
    <span class="sub">Loudness is followed on one microphone. Which one?</span>
    {#each mics as mic (mic)}
      <button class="preset" onclick={() => loudness && make(loudness, mic)}>{mic}</button>
    {/each}
    <button class="link" onclick={() => (mics = null)}>Cancel</button>
  </div>
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title={'Delete “' + pendingDelete.name + '”?'}
    detail="The meetings it was worked out from are kept. Goals that aim for it lose that target."
    confirmLabel="Delete tracker"
    onconfirm={async () => {
      const gone = pendingDelete
      pendingDelete = null
      open = null
      if (gone) await tracking.deleteTracker(gone.id)
    }}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

<style>
  .glabel {
    margin: var(--sp-4) 0 var(--sp-2);
    color: var(--fg-faint);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .followed {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0 0 var(--sp-2);
    padding: 0;
    list-style: none;
  }
  .head,
  .foot,
  .mics {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .mics {
    flex-wrap: wrap;
    margin-top: var(--sp-2);
  }
  .what {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .sub {
    color: var(--fg-faint);
    font-size: var(--text-xs);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
    padding: var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-sm);
  }
  label span {
    width: 6rem;
    flex: none;
    color: var(--fg-subtle);
  }
  input,
  select {
    flex: 1;
    min-width: 0;
    height: 30px;
    padding: 0 var(--sp-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    font-size: var(--text-sm);
  }
  .foot {
    justify-content: space-between;
  }
  .link {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .link:hover {
    color: var(--fg);
  }
  .link.danger:hover {
    color: var(--danger);
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .preset {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-3) var(--sp-1) var(--sp-1);
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: var(--text-sm);
  }
  .preset:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .preset:disabled {
    opacity: 0.5;
  }
  /* A microphone's name stands alone in its pill, with no symbol before it. */
  .mics .preset {
    min-height: 30px;
    padding-left: var(--sp-3);
    text-align: left;
  }
  .mics .sub {
    flex-basis: 100%;
  }

  :global([data-phone]) input,
  :global([data-phone]) select {
    height: 44px;
    font-size: var(--text-md);
  }
  :global([data-phone]) .link,
  :global([data-phone]) .preset {
    min-height: 44px;
  }
</style>

<script lang="ts">
  // Training: this week's sets for every muscle against the person's own
  // range, how fresh each looks, the sessions just logged, records and the
  // eight-week load.
  //
  // Sets come from the vault's training summary, so a session logged here,
  // typed by the assistant or merged onto a watch workout is counted the
  // same way. The week is the last seven days, as every other "week" in
  // Health is. The muscle rows are sorted least-trained first: the one with
  // nothing done is the one worth seeing at the top.
  //
  // The logger is a dialog over this pane; finishing it leaves its summary
  // on screen until dismissed.

  import { health } from '../lib/health.svelte'
  import {
    MUSCLES,
    muscleName,
    openSession,
    sessionLastSetAt,
    sessionVolumeKg,
    sessionWorkingSets,
    formatNumber,
  } from '../lib/health'
  import { dateFormat, formatInstantTime, formatMinutes, plural, relativeTime } from '../lib/format'
  import type { Freshness, PersonalRecord, TrainingLoad } from '../lib/types'
  import HealthBody from './HealthBody.svelte'
  import HealthLoadChart from './HealthLoadChart.svelte'
  import HealthWorkoutLogger from './HealthWorkoutLogger.svelte'
  import HealthWorkoutSummary from './HealthWorkoutSummary.svelte'
  import Icon from './Icon.svelte'
  import Loading from './Loading.svelte'

  const ACCENT = 'var(--app-health, var(--accent))'

  const summary = $derived(health.training)
  const settings = $derived(health.settings)
  const range = $derived(
    settings?.training ?? { weeklySetsLow: 10, weeklySetsHigh: 20, restSeconds: 90 },
  )
  const sessions = $derived(health.trainingSessions)

  const open = $derived(openSession(sessions, new Date()))
  const openLast = $derived(open ? sessionLastSetAt(open) : null)

  const freshnessBy = $derived(
    new Map((summary?.freshness ?? []).map((state) => [state.muscle, state] as const)),
  )

  const rows = $derived.by(() => {
    if (!summary) return []
    return [...summary.volume]
      .map((row) => ({ ...row, freshness: freshnessBy.get(row.muscle) }))
      .sort((a, b) => a.sets - b.sets || MUSCLES.indexOf(a.muscle) - MUSCLES.indexOf(b.muscle))
  })

  const recordsByWorkout = $derived.by(() => {
    const map = new Map<string, PersonalRecord[]>()
    for (const record of summary?.records ?? []) {
      const list = map.get(record.workoutId) ?? []
      list.push(record)
      map.set(record.workoutId, list)
    }
    return map
  })

  const FRESHNESS_WORDS: Record<Freshness, string> = {
    fresh: 'Fresh',
    recovering: 'Recovering',
    fatigued: 'Fatigued',
  }

  function rangeBar(sets: number) {
    const low = Math.max(0, Math.min(range.weeklySetsLow, range.weeklySetsHigh))
    const high = Math.max(range.weeklySetsHigh, low, 1)
    const ceiling = Math.max(high * 1.5, sets, 1)
    return {
      fill: Math.min(100, (sets / ceiling) * 100),
      from: (low / ceiling) * 100,
      width: Math.max(0, ((high - low) / ceiling) * 100),
      low,
      high,
    }
  }

  function sessionDay(start: string): string {
    return `${dateFormat({ weekday: 'short', day: 'numeric', month: 'short' }).format(new Date(start))} · ${formatInstantTime(start)}`
  }

  function recordKind(kind: PersonalRecord['kind']): string {
    if (kind === 'heaviestWeight') return 'Heaviest weight'
    if (kind === 'bestE1rm') return 'Best estimated 1RM'
    if (kind === 'longestDistance') return 'Longest distance'
    if (kind === 'longestDuration') return 'Longest duration'
    if (kind === 'fastestPace') return 'Fastest pace'
    return 'Most reps'
  }

  function recordValue(record: PersonalRecord): string {
    if (record.kind === 'mostReps') return `${formatNumber(record.value)} reps`
    // Distance is held in metres, duration in seconds, pace in seconds a km.
    if (record.kind === 'longestDistance') {
      return `${formatNumber(Math.round(record.value / 10) / 100)} km`
    }
    if (record.kind === 'longestDuration') return formatMinutes(Math.round(record.value / 60))
    if (record.kind === 'fastestPace') {
      const secs = Math.round(record.value)
      return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')} /km`
    }
    return health.display('weight', record.value)
  }

  function loadBandText(load: TrainingLoad): string {
    if (load.band === 'unknown') {
      return 'Not enough training yet to compare the last week with your usual.'
    }
    const ratio = load.ratio != null ? `${load.ratio.toFixed(1)}×` : ''
    if (load.band === 'building') {
      return `Building fast — the last week was ${ratio} your usual.`
    }
    if (load.band === 'easing') {
      return `Easing — the last week was ${ratio} your usual.`
    }
    return `Steady — the last week was ${ratio} your usual.`
  }

  function recordDay(at: string): string {
    return dateFormat({ day: 'numeric', month: 'short' }).format(new Date(at))
  }
</script>

<div class="training scroll">
  <div class="page">
    <div class="start">
      <button class="btn btn-primary start-btn" onclick={() => void health.startSession()}>
        <Icon name="play" size={14} />
        {open ? 'Resume workout' : 'Start workout'}
      </button>
      {#if open && openLast}
        <p class="quiet">
          Started at {formatInstantTime(open.start)} · last set {relativeTime(openLast)}
        </p>
      {:else if !open}
        <p class="quiet">Log sets as you go; every change is saved.</p>
      {/if}
    </div>

    <HealthBody initialLens="muscles" />

    {#if !summary}
      <Loading centred />
    {:else}
      <section class="card page-card" aria-labelledby="ht-week">
        <div class="card-head">
          <h2 class="eyebrow" id="ht-week">This week</h2>
          <span class="quiet">Target {range.weeklySetsLow}–{range.weeklySetsHigh} sets a week</span>
        </div>
        {#if rows.length === 0}
          <p class="quiet">No sets logged in the last seven days.</p>
        {:else}
          <ul class="muscles">
            {#each rows as row (row.muscle)}
              {@const bar = rangeBar(row.sets)}
              {@const state = row.freshness?.state ?? 'fresh'}
              <li class="muscle-row">
                <div class="muscle-top">
                  <span class="muscle-name">{muscleName(row.muscle)}</span>
                  <span class="chip fresh-{state}">
                    {FRESHNESS_WORDS[state]}
                  </span>
                </div>
                <div
                  class="range-track"
                  role="img"
                  aria-label="{muscleName(row.muscle)}: {formatNumber(
                    row.sets,
                    1,
                  )} sets of {bar.low}–{bar.high}, {FRESHNESS_WORDS[state].toLowerCase()}"
                >
                  <span class="range-band" style="left: {bar.from}%; width: {bar.width}%"></span>
                  <span class="range-fill" style="width: {bar.fill}%"></span>
                </div>
                <div class="muscle-note">
                  {formatNumber(row.sets, 1)}
                  {row.sets === 1 ? 'set' : 'sets'}
                  {#if row.freshness?.recoveredAt}
                    · ready {relativeTime(row.freshness.recoveredAt)}
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <div class="pair">
        <section class="card page-card" aria-labelledby="ht-recent">
          <h2 class="eyebrow" id="ht-recent">Recent sessions</h2>
          {#if sessions.length === 0}
            <p class="quiet">No logged sessions yet. Start a workout to see one here.</p>
          {:else}
            <ul class="sessions">
              {#each sessions.slice(0, 8) as workout (workout.id)}
                {@const prs = recordsByWorkout.get(workout.id) ?? []}
                <li>
                  <button class="session-row" onclick={() => health.openWorkout(workout.id)}>
                    <span class="session-head">
                      <span class="session-when">{sessionDay(workout.start)}</span>
                      <span class="session-figs">
                        {plural(sessionWorkingSets(workout), 'set')} ·
                        {health.display('weight', sessionVolumeKg(workout))}
                      </span>
                    </span>
                    {#if workout.name}<span class="session-name">{workout.name}</span>{/if}
                    <span class="session-ex">
                      {(workout.exercises ?? []).map((log) => log.name).join(' · ')}
                    </span>
                    {#if prs.length > 0}
                      <span class="chips">
                        {#each prs as record, i (i)}
                          <span class="pr" title="{recordKind(record.kind)}: {recordValue(record)}">
                            PR · {record.name}
                          </span>
                        {/each}
                      </span>
                    {/if}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </section>

        <section class="card page-card" aria-labelledby="ht-records">
          <h2 class="eyebrow" id="ht-records">Records</h2>
          {#if !summary.records || summary.records.length === 0}
            <p class="quiet">No records yet. They appear as you log sets with weights or reps.</p>
          {:else}
            <ul class="records">
              {#each summary.records as record, i (i)}
                <li>
                  <button class="record-row" onclick={() => health.openWorkout(record.workoutId)}>
                    <span class="record-what">
                      <span class="record-name">{record.name}</span>
                      <span class="record-kind">{recordKind(record.kind)}</span>
                    </span>
                    <span class="record-val">{recordValue(record)}</span>
                    <span class="record-when">{recordDay(record.at)}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </section>
      </div>

      <section class="card page-card" aria-labelledby="ht-load">
        <div class="card-head">
          <h2 class="eyebrow" id="ht-load">Load</h2>
          <span class="quiet">Last 8 weeks</span>
        </div>
        <p class="band">{loadBandText(summary.load)}</p>
        <div class="load-stats">
          <span><b>{formatNumber(summary.load.acute, 0)}</b> acute</span>
          <span><b>{formatNumber(summary.load.chronic, 0)}</b> chronic</span>
          {#if summary.load.ratio != null}
            <span><b>{summary.load.ratio.toFixed(2)}×</b> ratio</span>
          {/if}
        </div>
        <HealthLoadChart days={summary.load.byDay} color={ACCENT} />
      </section>

      {#if settings && settings.routines.length > 0}
        <section class="card page-card" aria-labelledby="ht-routines">
          <h2 class="eyebrow" id="ht-routines">Routines</h2>
          <ul class="routines">
            {#each settings.routines as routine (routine.id)}
              <li>
                <button
                  class="routine-row"
                  onclick={() => void health.startSessionFromRoutine(routine)}
                >
                  <span class="routine-what">
                    <span class="routine-name">{routine.name}</span>
                    <span class="routine-note">
                      {plural(routine.items.length, 'exercise')} ·
                      {plural(
                        routine.items.reduce((n, item) => n + item.sets, 0),
                        'set',
                      )}
                    </span>
                  </span>
                  <span class="routine-start">Start</span>
                </button>
                <button
                  class="icon-btn danger"
                  aria-label="Delete routine {routine.name}"
                  title="Delete routine"
                  onclick={() => health.deleteRoutine(routine)}
                >
                  <Icon name="trash" size={14} />
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/if}
  </div>
</div>

{#if health.logger}
  <HealthWorkoutLogger />
{:else if health.sessionSummary}
  <HealthWorkoutSummary workout={health.sessionSummary} />
{/if}

<style>
  .training {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .page {
    max-width: var(--page-w);
    margin: 0 auto;
    padding: var(--sp-2) var(--sp-6) var(--fab-clear);
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
  }
  .start {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-4);
  }
  .start-btn {
    min-height: 42px;
    padding-inline: var(--sp-5);
  }
  .quiet {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
  }
  .card-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: var(--sp-5);
    align-items: start;
  }

  .muscles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
    gap: var(--sp-3) var(--sp-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .muscle-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .muscle-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .muscle-name {
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 550;
  }
  .chip {
    flex: none;
    border-radius: var(--radius-pill);
    padding: 2px 8px;
    font-size: var(--text-xs);
    font-weight: 600;
    background: var(--bg-sunken);
    color: var(--fg-muted);
  }
  .chip.fresh-fresh {
    color: var(--success);
    background: color-mix(in oklab, var(--success) 14%, transparent);
  }
  .chip.fresh-recovering {
    color: var(--warning);
    background: color-mix(in oklab, var(--warning) 14%, transparent);
  }
  .chip.fresh-fatigued {
    color: var(--danger);
    background: color-mix(in oklab, var(--danger) 14%, transparent);
  }
  /* A real width for the percentages to resolve against; the range band is
     the person's own target, shaded, under the fill. */
  .range-track {
    position: relative;
    width: 100%;
    height: 8px;
    border-radius: var(--radius-pill);
    background: var(--bg-sunken);
    overflow: hidden;
  }
  .range-band {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in oklab, var(--success) 26%, transparent);
  }
  .range-fill {
    position: absolute;
    inset: 0 auto 0 0;
    max-width: 100%;
    border-radius: var(--radius-pill);
    background: var(--app-health, var(--accent));
    opacity: 0.8;
  }
  .muscle-note {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }

  .sessions,
  .records,
  .routines {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .sessions li + li,
  .records li + li,
  .routines li + li {
    border-top: 1px solid color-mix(in oklab, var(--border) 55%, transparent);
  }
  .session-row,
  .record-row,
  .routine-row {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 3px;
    width: 100%;
    padding: var(--sp-2) var(--sp-2);
    margin-inline: 0;
    text-align: left;
    border-radius: var(--radius-sm);
  }
  .session-row:hover,
  .record-row:hover,
  .routine-row:hover {
    background: var(--bg-hover);
  }
  .session-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2);
  }
  .session-when {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .session-figs {
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .session-name {
    color: var(--fg);
    font-size: var(--text-base);
    font-weight: 550;
  }
  .session-ex {
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    margin-top: 2px;
  }
  .pr {
    display: inline-flex;
    padding: 1px 7px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--star) 18%, transparent);
    color: var(--fg);
    font-size: var(--text-xs);
    font-weight: 600;
  }
  .record-row {
    flex-direction: row;
    align-items: center;
    gap: var(--sp-2);
  }
  .record-what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .record-name {
    color: var(--fg);
    font-size: var(--text-sm);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .record-kind {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .record-val {
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .record-when {
    flex: none;
    width: 4.2em;
    text-align: right;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }

  .band {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-base);
    line-height: var(--leading-snug);
  }
  .load-stats {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-4);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .load-stats b {
    color: var(--fg);
    font-weight: 650;
  }

  .routines li {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  .routine-row {
    flex: 1;
    min-width: 0;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  .routine-what {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .routine-name {
    color: var(--fg);
    font-size: var(--text-base);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .routine-note {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .routine-start {
    flex: none;
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .icon-btn {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
  }
  .icon-btn.danger:hover {
    background: color-mix(in oklab, var(--danger) 12%, transparent);
    color: var(--danger);
  }

  :global([data-phone]) .page {
    gap: var(--sp-3);
  }
  :global([data-phone]) .pair {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--sp-3);
  }
  :global([data-phone]) .muscles {
    grid-template-columns: minmax(0, 1fr);
  }
  :global([data-phone]) .session-row,
  :global([data-phone]) .record-row {
    min-height: 44px;
  }
  :global([data-phone]) .icon-btn {
    width: 40px;
    height: 40px;
  }
</style>

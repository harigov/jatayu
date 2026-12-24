<script lang="ts">
  // The habits: today's chips, and every chain.

  import { overview } from '../../lib/overview/overview.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import { boundsFor, describeStreak, MAX_SHIELDS, streakTarget } from '../../lib/trackers/habits'
  import { isMeasured, isUnknownSource, UNKNOWN_SOURCE_WORDS } from '../../lib/trackers/measures'
  import { currentDay } from '../../lib/today.svelte'
  import { formatValue } from '../../lib/trackers/tracker'
  import type { Widget } from '../../lib/boards/dashboard'
  import type { Tracker } from '../../lib/types'
  import TrackerIcon from '../trackers/TrackerIcon.svelte'

  const { widget }: { widget: Widget } = $props()

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  /**
   * Trackers, longest chain first. One that follows a measure has a chain only
   * once a goal asks something of it: that there were meetings is no habit.
   */
  const streaks = $derived(
    tracking.live
      .filter((tracker) => !isMeasured(tracker) || boundsOf(tracker).length > 0)
      .map((tracker) => ({ tracker, summary: overview.habit(tracker.id) }))
      .sort((a, b) => b.summary.streak - a.summary.streak),
  )

  /**
   * A tap on a habit's chip. An unlit one logs; a lit one is not a second log
   * by accident -- see `tracking.tapLit` -- and either way the toast says what
   * happened and offers to put it back.
   */
  async function tapHabit(tracker: Tracker, done: boolean) {
    if (!done) {
      await tracking.log(tracker, tracker.defaultValue)
      return
    }
    const result = await tracking.tapLit(tracker, today)
    if (!result) return
    notify.info(result.message, {
      key: `habit:${tracker.id}`,
      action: { label: 'Undo', run: () => void result.undo() },
    })
  }

  /**
   * The tiny version of a habit, logged: what keeps the day on a hard one.
   * A check has no amount, so its tiny is a plain tick -- and a habit already
   * lit is left alone rather than logged twice.
   */
  async function tapTiny(tracker: Tracker, tiny: number) {
    await tracking.log(tracker, tracker.kind === 'check' ? 1 : tiny)
  }

  /** What every goal asks of one tracker: targets live on goals. */
  const boundsOf = (tracker: Tracker) =>
    boundsFor(
      purpose.goals.flatMap((g) => g.targets ?? []),
      tracker.id,
    )

  /** Why a tracker has no chain to show, where it can have none. */
  function noStreakWords(tracker: Tracker): string | null {
    return isUnknownSource(tracker) ? UNKNOWN_SOURCE_WORDS : null
  }

  /** The tiny amount of the tracker's habit target, when it has one. */
  function tinyOf(tracker: Tracker): number | null {
    const bounds = boundsOf(tracker)
    const tiny = streakTarget(bounds).tiny
    // The streak target is a days target; the amount's own target (the ring)
    // can be the one with the tiny, so look at every target with a minimum.
    const own = bounds.find((t) => t.tiny != null && t.min != null)
    return tiny ?? own?.tiny ?? null
  }

  /** "12 of last 14 days" -- how a habit has gone, before any streak. */
  function keptLine(trackerId: string): string | null {
    const c = overview.consistency(trackerId)
    if (!c || c.of === 0) return null
    return `${c.kept} of last ${c.of} ${c.unit}`
  }
</script>

<!-- ── Today's habits ────────────────────────────────────────────── -->
{#if widget.type === 'habitsToday'}
  {#if tracking.loggable.length === 0}
    <p class="dim">
      Nothing is tracked yet. “Log a habit” at the top of this page makes one out of what you type.
    </p>
  {:else}
    <div class="chips">
      {#each tracking.loggable as tracker (tracker.id)}
        {@const summary = overview.habit(tracker.id)}
        {@const done = summary.days.includes(today)}
        {@const tiny = tinyOf(tracker)}
        {@const kept = keptLine(tracker.id)}
        <span class="habit-wrap">
          <button
            class="habit-chip"
            class:on={done}
            style="--c: {tracker.color}"
            title={done
              ? tracker.kind === 'check'
                ? `${tracker.name} — done today. Tap to take it back`
                : `${tracker.name} — logged today. Tap to log another`
              : `Log ${tracker.name}`}
            aria-pressed={tracker.kind === 'check' ? done : undefined}
            onclick={() => void tapHabit(tracker, done)}
          >
            <TrackerIcon name={tracker.icon} color={tracker.color} size={22} solid={done} />
            <span class="cname">{tracker.name}</span>
            {#if summary.streak > 0}<span class="streak">{summary.streak}</span>{/if}
          </button>
          {#if tiny != null && !done}
            <button
              class="tiny-act"
              title="The tiny version, {formatValue(
                tracker,
                tiny,
              )}: it counts as kept on a hard day"
              aria-label="Log the tiny version of {tracker.name}"
              onclick={() => void tapTiny(tracker, tiny)}
            >
              tiny
            </button>
          {/if}
          {#if kept}<span class="kept-line">{kept}</span>{/if}
        </span>
      {/each}
    </div>
  {/if}
  <!-- ── Streaks ───────────────────────────────────────────────────── -->
{:else if widget.type === 'habitStreaks'}
  {#if streaks.length === 0}
    <p class="dim">Nothing is tracked yet.</p>
  {:else}
    <ul class="plain">
      {#each streaks as row (row.tracker.id)}
        {@const uncounted = noStreakWords(row.tracker)}
        {#if uncounted}
          <li class="streak-row">
            <TrackerIcon name={row.tracker.icon} color={row.tracker.color} size={18} />
            <span class="sname">{row.tracker.name}</span>
            <span class="dim">{uncounted}</span>
          </li>
        {:else}
          {@const c = overview.consistency(row.tracker.id)}
          <li class="streak-row">
            <TrackerIcon name={row.tracker.icon} color={row.tracker.color} size={18} />
            <span class="sname">{row.tracker.name}</span>
            <!-- Together, so that on a narrow card they wrap under one another
                 beside their own name. -->
            <span class="figures">
              {#if c && c.of > 0}
                <span class="kept-line">{c.kept} of last {c.of} {c.unit}</span>
              {:else if row.summary.rate !== null}
                <span class="dim">{Math.round(row.summary.rate * 100)}% kept</span>
              {/if}
              <span class="chain">
                {describeStreak(
                  c?.streak ?? row.summary.streak,
                  streakTarget(boundsOf(row.tracker)).per,
                )}
              </span>
              {#if c && c.shields > 0}
                <span
                  class="shields"
                  title="{c.shields} of {MAX_SHIELDS} shields: a missed {c.unit === 'days'
                    ? 'day'
                    : 'week'} is covered"
                  role="img"
                  aria-label="{c.shields} shield{c.shields === 1 ? '' : 's'} held"
                >
                  {#each { length: c.shields } as _, i (i)}
                    <svg viewBox="0 0 24 24" width="13" height="13" aria-hidden="true">
                      <path d="M12 3 5 6v5c0 4.5 3 8 7 10 4-2 7-5.5 7-10V6Z" />
                    </svg>
                  {/each}
                </span>
              {/if}
              {#if c && c.best > 0}<span class="dim">best {c.best}</span>{/if}
              {#if c && c.returns > 0}<span class="dim">came back {c.returns}×</span>{/if}
            </span>
          </li>
        {/if}
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .habit-wrap {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .tiny-act {
    padding: 0 var(--sp-2);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-pill);
    background: none;
    color: var(--fg-muted);
    font-size: var(--text-xs);
  }
  .tiny-act:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .kept-line {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .shields {
    display: inline-flex;
    gap: 2px;
    color: var(--accent);
  }
  .shields svg {
    fill: color-mix(in oklab, currentColor 25%, transparent);
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
  }

  .dim {
    margin: 0;
    color: var(--fg-faint);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* ── Today's habits ─────────────────────────────────────────────── */

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }

  .habit-chip {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: 38px;
    padding: 0 var(--sp-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    background: var(--bg);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .habit-chip.on {
    border-color: color-mix(in oklab, var(--c) 55%, transparent);
    background: color-mix(in oklab, var(--c) 12%, transparent);
    color: var(--fg);
  }
  .habit-chip:hover {
    border-color: var(--border-strong);
  }
  .cname {
    max-width: 12rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .streak {
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    font-size: var(--text-xs);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  /* ── Rows ───────────────────────────────────────────────────────── */

  .streak-row {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    font-size: var(--text-base);
    color: var(--fg-muted);
  }

  .sname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }
  .streak-row .sname {
    flex: 1 1 8rem;
  }

  .figures {
    max-width: 62%;
    display: flex;
    flex: 0 1 auto;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: var(--sp-2);
    margin-left: auto;
    min-width: 0;
  }

  .chain {
    flex: none;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--fg);
    font-variant-numeric: tabular-nums;
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .habit-chip {
    min-height: 44px;
  }
</style>

<script lang="ts">
  // The habits: today's, each in its ring, and every chain.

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
  import InfoTip from '../settings/InfoTip.svelte'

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
   * A tap on a habit. An unlit one logs; a lit one is not a second log
   * by accident -- see `tracking.tapLit` -- and either way the toast says what
   * happened and offers to put it back.
   */
  async function tapHabit(tracker: Tracker, done: boolean) {
    if (!done) {
      await tracking.log(tracker, tracker.defaultValue, null, today)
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
    await tracking.log(tracker, tracker.kind === 'check' ? 1 : tiny, null, today)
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

  /** "12 of last 14 days" -- how a habit has gone, before any streak. A habit
   *  begun today has nothing to be out of yet, so it says nothing. */
  function keptLine(trackerId: string): string | null {
    const c = overview.consistency(trackerId)
    if (!c || c.of < 2) return null
    return `${c.kept} of last ${c.of} ${c.unit}`
  }
</script>

<!-- ── Today's habits ────────────────────────────────────────────── -->
{#if widget.type === 'habitsToday'}
  {#if tracking.loggable.length === 0}
    <p class="dim">No habits yet. Choose Log a habit and type one, like “walk”.</p>
  {:else}
    <div class="habits">
      {#each tracking.loggable as tracker (tracker.id)}
        {@const summary = overview.habit(tracker.id)}
        {@const done = summary.days.includes(today)}
        {@const tiny = tinyOf(tracker)}
        {@const kept = keptLine(tracker.id)}
        <span class="habit-wrap">
          <button
            class="habit"
            class:on={done}
            style="--c: {tracker.color}"
            title={done
              ? tracker.kind === 'check'
                ? `${tracker.name}: done today. Select to undo.`
                : `${tracker.name}: logged today. Select to log again.`
              : `Log ${tracker.name}`}
            aria-pressed={tracker.kind === 'check' ? done : undefined}
            onclick={() => void tapHabit(tracker, done)}
          >
            <span class="ring">
              <svg width="36" height="36" viewBox="0 0 36 36" aria-hidden="true">
                <circle cx="18" cy="18" r="16.5" />
              </svg>
              <TrackerIcon name={tracker.icon} color={tracker.color} size={28} />
            </span>
            <span class="words">
              <span class="title">
                <span class="cname">{tracker.name}</span>
                {#if summary.streak > 0}<span class="streak">{summary.streak}</span>{/if}
              </span>
              {#if kept}<span class="kept-line">{kept}</span>{/if}
            </span>
          </button>
          {#if tiny != null && !done}
            <button
              class="tiny-act"
              title="Tiny version, {formatValue(tracker, tiny)}. It still counts on a hard day."
              aria-label="Log the tiny version of {tracker.name}"
              onclick={() => void tapTiny(tracker, tiny)}
            >
              tiny
            </button>
          {/if}
        </span>
      {/each}
    </div>
  {/if}
  <!-- ── Streaks ───────────────────────────────────────────────────── -->
{:else if widget.type === 'habitStreaks'}
  {#if streaks.length === 0}
    <p class="dim">No habits yet. Log one and its streak shows here.</p>
  {:else}
    <ul class="plain">
      {#each streaks as row (row.tracker.id)}
        {@const uncounted = noStreakWords(row.tracker)}
        {#if uncounted}
          <li class="streak-row">
            <TrackerIcon name={row.tracker.icon} color={row.tracker.color} size={18} />
            <span class="sname">{row.tracker.name}</span>
            <span class="uncounted">{uncounted}</span>
          </li>
        {:else}
          {@const c = overview.consistency(row.tracker.id)}
          <li class="streak-row">
            <TrackerIcon name={row.tracker.icon} color={row.tracker.color} size={18} />
            <span class="sname">{row.tracker.name}</span>
            <!-- The words beside them say the same, so the dots are only seen. -->
            {#if c && c.of > 0}
              <span class="dots" style="--c: {row.tracker.color}" aria-hidden="true">
                {#each c.counted as p (p.start)}
                  <span class="day" class:kept={p.kept}></span>
                {/each}
              </span>
            {/if}
            <span class="chain">
              {describeStreak(
                c?.streak ?? row.summary.streak,
                streakTarget(boundsOf(row.tracker)).per,
              )}
            </span>
            <span class="rest">
              {#if keptLine(row.tracker.id)}
                <span class="kept-line">{keptLine(row.tracker.id)}</span>
              {:else if c?.of !== 1 && row.summary.rate !== null}
                <span>{Math.round(row.summary.rate * 100)}% kept</span>
              {/if}
              {#if c && c.shields > 0}
                <span
                  class="shields"
                  title="{c.shields} of {MAX_SHIELDS} shields. A shield covers one missed {c.unit ===
                  'days'
                    ? 'day'
                    : 'week'}."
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
              {#if c && c.best > 0}<span>best {c.best}</span>{/if}
              {#if c && c.returns > 0}
                <span>came back {c.returns === 1 ? 'once' : `${c.returns} times`}</span>
              {/if}
            </span>
          </li>
        {/if}
      {/each}
    </ul>
    {#if streaks.some((row) => (overview.consistency(row.tracker.id)?.shields ?? 0) > 0)}
      <p class="footnote">
        Shields
        <InfoTip
          label="shields"
          text="A shield is earned by 7 kept days in a row, or 4 kept weeks. It covers one miss so your streak survives. You can hold {MAX_SHIELDS}."
        />
      </p>
    {/if}
  {/if}
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .kept-line {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  /* ── Today's habits ─────────────────────────────────────────────── */

  /* Pulled out by a row's padding, so the rings line up with the card's title. */
  .habits {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(13rem, 100%), 1fr));
    gap: var(--sp-1) var(--sp-3);
    margin: 0 calc(-1 * var(--sp-2));
  }

  .habit-wrap {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-width: 0;
  }

  .habit {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--sp-3);
    min-width: 0;
    min-height: 52px;
    padding: var(--sp-2);
    border-radius: var(--radius);
    color: var(--fg);
    text-align: left;
  }
  .habit:hover {
    background: var(--bg-hover);
  }

  .ring {
    display: grid;
    flex: none;
    place-items: center;
  }
  .ring > :global(*) {
    grid-area: 1 / 1;
  }
  .ring circle {
    fill: none;
    stroke: var(--chart-track);
    stroke-width: 3;
  }
  .habit.on .ring circle {
    stroke: var(--c);
  }

  .words {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  .cname {
    overflow: hidden;
    font-size: var(--text-base);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .streak {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }

  .tiny-act {
    flex: none;
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .tiny-act:hover {
    background: var(--bg-active);
    color: var(--fg);
  }

  /* ── Streaks ───────────────────────────────────────────────────── */

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
    container-type: inline-size;
  }

  /* Narrow: the dots and the rest wrap under the name. Each column past the
     name has a width of its own, so they line up from row to row. */
  .streak-row {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) auto;
    grid-template-areas:
      'icon name chain'
      '. dots dots'
      '. rest rest';
    align-items: center;
    column-gap: var(--sp-3);
    min-height: var(--ctl-lg);
    font-size: var(--text-base);
  }
  .streak-row > :global(:first-child) {
    grid-area: icon;
  }

  .sname {
    grid-area: name;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }

  /* Seven pixels a day, three between: fourteen come to 137. */
  .dots {
    display: flex;
    grid-area: dots;
    gap: 3px;
    padding: var(--sp-1) 0;
  }
  .day {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--chart-track);
  }
  .day.kept {
    background: var(--c);
  }

  .chain {
    grid-area: chain;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-align: right;
    white-space: nowrap;
  }

  .rest,
  .uncounted {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .rest {
    display: flex;
    flex-wrap: wrap;
    grid-area: rest;
    align-items: center;
    gap: 0 var(--sp-2);
  }
  .uncounted {
    grid-area: rest;
  }

  .shields {
    display: inline-flex;
    gap: 2px;
    color: var(--fg-muted);
  }
  .shields svg {
    fill: color-mix(in oklab, currentColor 25%, transparent);
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
  }

  @container (min-width: 440px) {
    .streak-row {
      grid-template-columns: 18px minmax(0, 1fr) 137px 6rem;
      grid-template-areas:
        'icon name dots chain'
        '. rest rest rest';
    }
    /* A week's eight dots end where a day's fourteen do: the latest line up. */
    .dots {
      justify-content: flex-end;
    }
  }
  @container (min-width: 720px) {
    .streak-row {
      grid-template-columns: 18px minmax(0, 1fr) 137px 6rem 17rem;
      grid-template-areas: 'icon name dots chain rest';
    }
    .rest {
      justify-content: flex-end;
    }
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .tiny-act {
    height: 40px;
  }
</style>

<script lang="ts">
  // The rank, the total and a square a day.

  import { friendlyDate, plural } from '../../lib/format'
  import { KARMA_DAYS, overview } from '../../lib/overview/overview.svelte'
  import {
    karmaSummary,
    RANK_NAMES,
    RANK_THRESHOLDS,
    SIDDHI_EARNED_BY,
    SIDDHI_TITLES,
    signed,
    standingFor,
  } from '../../lib/trackers/karma'
  import { addDays, localeWeekStart } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { RANKS, SIDDHIS, type Rank } from '../../lib/types'
  import Gauge from '../ui/charts/Gauge.svelte'
  import KarmaHeatmap from '../trackers/KarmaHeatmap.svelte'
  import Loading from '../ui/Loading.svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  const { widget }: { widget: Widget } = $props()

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  const weekStart = localeWeekStart()

  /** How far from this rank's first point to the next one's. The rank is kept
   *  when points are lost, so this can be behind its own start: nothing, then. */
  function toNextRank(stand: { rank: Rank; next?: Rank | null }, total: number): number {
    if (!stand.next) return 1
    const from = RANK_THRESHOLDS[stand.rank]
    return Math.max(0, (total - from) / (RANK_THRESHOLDS[stand.next] - from))
  }
</script>

<!-- ── Karma ─────────────────────────────────────────────────────── -->
{#if !overview.karma}
  {#if overview.loading}
    <Loading label="Adding up your Karma…" />
  {:else}
    <p class="dim">No Karma yet.</p>
  {/if}
{:else}
  {@const k = overview.karma}
  {@const sum = karmaSummary(k.days, today, weekStart)}
  {@const stand = k.standing ?? standingFor(k.total)}
  {@const earned = k.siddhis ?? []}
  <!-- The total and its few companions in a column of their own, beside
       the squares on a wide card and above them on a narrow one. It was a
       heading over a fixed-size grid, which on a full-width card left two
       thirds of it empty and the numbers crowded into a corner. -->
  <div class="karma">
    <div class="karma-grid">
      <div class="karma-sum">
        <!-- The rank leads, because it only ever goes up; the number is
             information and can be put away without losing the card. With it
             put away the gauge is how many ranks have been reached. -->
        <div class="karma-lead">
          {#if overview.hidePoints}
            <Gauge
              value={(RANKS.indexOf(stand.rank) + 1) / RANKS.length}
              figure={String(RANKS.indexOf(stand.rank) + 1)}
              label="of {RANKS.length} ranks"
              color="var(--app-overview)"
              size={124}
            />
          {:else}
            <Gauge
              value={toNextRank(stand, k.total)}
              figure={signed(k.total)}
              label="Karma"
              color="var(--app-overview)"
              size={124}
            />
          {/if}
          <div>
            <p class="karma-rank">
              {RANK_NAMES[stand.rank]}
              <InfoTip
                label="ranks"
                text="Seven ranks, from Shishya to Siddha, mark your lifetime total. A rank is never lost."
              />
            </p>
            {#if !stand.next}
              <p class="karma-since">The highest rank</p>
            {:else if stand.toNext != null && !overview.hidePoints}
              <p class="karma-since">
                {stand.toNext.toLocaleString()} to {RANK_NAMES[stand.next]}
              </p>
            {/if}
            <p class="karma-since">
              Counting since {k.since === today ? 'today' : friendlyDate(k.since)}
            </p>
          </div>
        </div>
        {#if !overview.hidePoints}
          <dl class="karma-stats">
            <div>
              <dt>Today</dt>
              <dd>{signed(k.today)}</dd>
            </div>
            <div>
              <dt>This week</dt>
              <dd>{signed(sum.week)}</dd>
            </div>
            <div>
              <dt>Best day</dt>
              <dd>{sum.best === null ? '—' : signed(sum.best)}</dd>
            </div>
            <div>
              <dt>Streak</dt>
              <dd>{plural(sum.streak, 'day')}</dd>
            </div>
          </dl>
        {/if}
        {#if earned.length > 0 || SIDDHIS.length > 0}
          <ul class="siddhis" aria-label="Milestones earned">
            {#each earned as s (s.siddhi)}
              <li class="siddhi">
                <InfoTip
                  label={SIDDHI_TITLES[s.siddhi]}
                  text="{SIDDHI_EARNED_BY[s.siddhi]}{s.evidence ? ` ${s.evidence}` : ''}"
                >
                  <span>{SIDDHI_TITLES[s.siddhi]}</span>
                  <span class="siddhi-on">{friendlyDate(s.on)}</span>
                </InfoTip>
              </li>
            {/each}
          </ul>
          <p class="karma-since found">
            {#if earned.length >= SIDDHIS.length}
              Every milestone earned.
            {:else}
              {earned.length} of {SIDDHIS.length} milestones earned
            {/if}
            <InfoTip
              label="milestones"
              text="Milestones are one-time marks for real changes, such as four weeks of one habit. Once earned, you keep them."
            />
          </p>
        {/if}
        <label class="karma-hide">
          <input
            type="checkbox"
            checked={overview.hidePoints}
            onchange={(e) => overview.setHidePoints(e.currentTarget.checked)}
          />
          Hide points
        </label>
      </div>
      <div class="karma-map">
        <KarmaHeatmap
          days={k.days}
          from={addDays(today, widget.size === 'large' ? -KARMA_DAYS : -139)}
          to={today}
          since={k.since}
          {weekStart}
        />
        <!-- Always there, and short: what Karma is, the question a total with
             no explanation raises. What earns it is behind the (i). -->
        <p class="footnote">
          How much of what you meant to do you did, as one number a day.
          <InfoTip
            label="what earns Karma"
            text="Tasks, habits, journal entries, time on goals, finished Library items and coming back after a miss earn it. Habits you’re breaking cost it. Set what a habit is worth on its goal, or in journal settings."
          />
        </p>
        {#if k.days.length === 0 || k.since === today}
          <p class="footnote">
            Karma started {k.since === today ? 'today' : friendlyDate(k.since)} at zero. Finish tasks,
            keep habits, write in your journal or spend time on goals to earn it.
          </p>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  /* ── Karma ──────────────────────────────────────────────────────── */

  /* Laid out by the card's own width, not the window's: the same card is
     a third of the page or all of it. */
  .karma {
    container-type: inline-size;
  }
  .karma-grid {
    display: grid;
    gap: var(--sp-5);
  }
  @container (min-width: 760px) {
    .karma-grid {
      grid-template-columns: 17rem minmax(0, 1fr);
      gap: var(--sp-8);
      align-items: start;
    }
  }

  .karma-lead {
    display: flex;
    align-items: center;
    gap: var(--sp-4);
  }
  .karma-rank {
    margin: 0 0 var(--sp-1);
    color: var(--fg);
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: -0.01em;
  }
  .siddhis {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-4);
    margin: var(--sp-3) 0 0;
    padding: 0;
    list-style: none;
  }
  .siddhi {
    display: flex;
    font-size: var(--text-xs);
  }
  .siddhi-on {
    color: var(--fg-subtle);
  }
  .karma-hide {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .karma-since {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .karma-since.found {
    margin-top: var(--sp-2);
  }

  /* Four figures: in a square beside the squares, in a row above them. */
  .karma-stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(7rem, 1fr));
    gap: var(--sp-3) var(--sp-4);
    margin: var(--sp-5) 0 0;
  }
  @container (min-width: 760px) {
    .karma-stats {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .karma-stats dt {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .karma-stats dd {
    margin: 2px 0 0;
    color: var(--fg);
    font-size: var(--text-lg);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .karma-map {
    min-width: 0;
  }

  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
</style>

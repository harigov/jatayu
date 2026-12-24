<script lang="ts">
  // The rank, the total and a square a day.

  import { friendlyDate, plural } from '../../lib/format'
  import { KARMA_DAYS, overview } from '../../lib/overview/overview.svelte'
  import {
    DEED_LABELS,
    karmaSummary,
    RANK_NAMES,
    SIDDHI_EARNED_BY,
    SIDDHI_TITLES,
    signed,
    standingFor,
  } from '../../lib/trackers/karma'
  import { addDays, localeWeekStart } from '../../lib/time'
  import { currentDay } from '../../lib/today.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { SIDDHIS } from '../../lib/types'
  import KarmaHeatmap from '../trackers/KarmaHeatmap.svelte'
  import Loading from '../ui/Loading.svelte'

  const { widget }: { widget: Widget } = $props()

  // Followed across midnight: an Overview left open overnight counts the
  // week and the streak up to the day it is, not the day it was opened.
  const today = $derived(currentDay())

  const weekStart = localeWeekStart()
</script>

<!-- ── Karma ─────────────────────────────────────────────────────── -->
{#if !overview.karma}
  {#if overview.loading}
    <Loading label="Adding up your Karma…" />
  {:else}
    <p class="dim">Karma has not been worked out yet.</p>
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
             information and can be put away without losing the card. -->
        <p class="karma-rank">
          <span class="karma-rank-name">{RANK_NAMES[stand.rank]}</span>
          {#if stand.next && stand.toNext != null}
            {#if !overview.hidePoints}
              <span class="karma-rank-next">
                · {stand.toNext.toLocaleString()} to {RANK_NAMES[stand.next]}
              </span>
            {/if}
          {:else if !stand.next}
            <span class="karma-rank-next">· the highest rank</span>
          {/if}
        </p>
        {#if !overview.hidePoints}
          <p class="karma-total" class:neg={k.total < 0}>
            <span class="karma-num">{signed(k.total)}</span>
            <span class="karma-unit">Karma</span>
          </p>
        {/if}
        <p class="karma-since">
          Counting since {k.since === today ? 'today' : friendlyDate(k.since)}
        </p>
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
          <ul class="siddhis" aria-label="Siddhis earned">
            {#each earned as s (s.siddhi)}
              <li
                class="siddhi"
                title="{SIDDHI_EARNED_BY[s.siddhi]}{s.evidence ? ` ${s.evidence}` : ''}"
              >
                <span>{SIDDHI_TITLES[s.siddhi]}</span>
                <span class="siddhi-on">{friendlyDate(s.on)}</span>
              </li>
            {/each}
          </ul>
          <p class="karma-since">
            {#if earned.length >= SIDDHIS.length}
              Every Siddhi earned.
            {:else}
              {earned.length === 0 ? '' : `${earned.length} earned, `}{SIDDHIS.length -
                earned.length} to find
            {/if}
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
        <!-- Always there, and short: what Karma counts is the question a
             total with no explanation raises, and the long answer below
             only shows while the page is new. -->
        <p class="footnote">
          What counts: {Object.values(DEED_LABELS).join(' · ')}. A habit you are breaking costs
          Karma.
        </p>
        {#if k.days.length === 0 || k.since === today}
          <p class="footnote">
            Karma started {k.since === today ? 'today' : friendlyDate(k.since)}, at zero. Tasks
            finished, habits kept, a journal entry and time on your goals earn it; a habit you are
            breaking, like a drink, costs it. Set what each habit is worth on the goal it belongs
            to.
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
      grid-template-columns: 15rem minmax(0, 1fr);
      gap: var(--sp-8);
      align-items: start;
    }
  }

  .karma-total {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    margin: 0;
  }
  .karma-num {
    color: var(--fg);
    font-size: 40px;
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }
  /* Below zero is the day's net being honest, not a failure: no red. */
  .karma-total.neg .karma-num {
    color: var(--fg-muted);
  }
  .karma-rank {
    margin: 0 0 var(--sp-2);
    color: var(--fg);
    font-size: var(--text-md);
  }
  .karma-rank-name {
    font-weight: 600;
  }
  .karma-rank-next {
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }
  .siddhis {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    margin: var(--sp-3) 0 0;
    padding: 0;
    list-style: none;
  }
  .siddhi {
    display: flex;
    gap: var(--sp-2);
    padding: 1px var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-pill);
    color: var(--fg);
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
  .karma-unit {
    color: var(--fg-muted);
    font-size: var(--text-md);
    font-weight: 500;
  }
  .karma-since {
    margin: var(--sp-2) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  /* Four small wells: in a square beside the squares, in a row above them. */
  .karma-stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(7rem, 1fr));
    gap: var(--sp-2);
    margin: var(--sp-4) 0 0;
  }
  @container (min-width: 760px) {
    .karma-stats {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .karma-stats div {
    padding: var(--sp-2) var(--sp-3);
    border-radius: var(--radius);
    background: var(--bg-sunken);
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
    color: var(--fg-faint);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-faint);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }
</style>

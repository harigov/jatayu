<script lang="ts">
  // The week in two sentences, written when asked and kept for the week.

  import { formatMinutes } from '../../lib/format'
  import { api } from '../../lib/api'
  import { overview } from '../../lib/overview/overview.svelte'
  import { ask, quick } from '../../lib/assistant/quick.svelte'
  import { purpose } from '../../lib/goals/purpose.svelte'
  import { byArea } from '../../lib/overview/balance'
  import type { AreaTotals } from '../../lib/overview/balance'
  import { addDays } from '../../lib/time'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'

  // ── the week, in words ───────────────────────────────────────────────
  //
  // The totals are rendered here and sent as prose rather than re-derived in
  // Rust, so the sentence and the bars above it cannot disagree about what
  // the week contained.
  //
  // Cached in `localStorage` against the ISO week, beside the layout, for the
  // reason the layout is there: it decides what is drawn, not what is true.
  // The cache is the load-bearing part -- without it this card bills somebody
  // every time they reopen the window.

  const weekKey = $derived(`jatayu:week-words:${overview.weekStart}`)

  let composing = $state(false)

  // Writable-derived: it re-reads when the week changes, and `writeTheWeek`
  // assigns straight into it after a run. A `$state` plus an `$effect` would
  // be the same thing with a frame of the previous week's sentence in it.
  let weekWords = $derived(localStorage.getItem(weekKey) ?? '')

  /** One line per area, as a model can read it. */
  function render(rows: AreaTotals[]): string {
    const lines = rows
      .filter((r) => r.actualMinutes + r.eventMinutes > 0)
      .map((r) => `${r.name}: ${formatMinutes(r.actualMinutes + r.eventMinutes)} recorded`)
    return lines.join('\n') || 'Nothing recorded.'
  }

  async function writeTheWeek() {
    composing = true

    // The week before, fetched here rather than left empty. The job's
    // instruction asks for "the one thing that changed most against the week
    // before" and forbids conclusions the numbers do not support -- so
    // sending nothing to compare against was asking for either an invented
    // comparison or a refusal, and this card's whole claim is the comparison.
    //
    // One extra query, on a button, once a week. `overview` holds only the
    // week on screen, and widening its load for a card that is off by default
    // would make every other card pay for this one.
    const priorStart = addDays(overview.weekStart, -7)
    const prior = await api
      .balance(priorStart, addDays(priorStart, 6))
      .then((report) => byArea(report, purpose.areas, purpose.goals))
      .catch(() => null)

    const text = await ask('overview.week', () =>
      api.quickWeekNote({
        thisWeek: render(overview.areas),
        // Empty rather than "Nothing recorded" when the query failed: the
        // instruction treats an absent field as nothing to compare with,
        // where a sentence saying nothing was recorded is a claim about a
        // week we did not actually read.
        lastWeek: prior ? render(prior) : '',
      }),
    )
    composing = false
    if (!text) return
    weekWords = text
    localStorage.setItem(weekKey, text)
  }
</script>

<!-- ── The week, in words ────────────────────────────────────────── -->
<!-- Every other widget on this page is a number; none of them says "you
     logged eleven hours against Parent and two against Yourself, which is
     the reverse of the fortnight before". The catalogue's editorial rule is
     that a widget names something you would act on, and this one does.

     Behind a button and cached per week, not fired on mount. The Overview
     is the page the app opens on, and a card that made a request every time
     somebody reopened a window would bill them for reopening a window. -->
{#if weekWords}
  <p class="words">{weekWords}</p>
  <button class="footnote-btn" onclick={() => void writeTheWeek()} disabled={composing}>
    Write it again
  </button>
{:else if composing}
  <Loading label="Reading the week…" />
{:else if quick.enabled('overview.week')}
  <button class="btn btn-outline btn-sm action" onclick={() => void writeTheWeek()}>
    <Icon name="sparkle" size={12} /> Write the week
  </button>
{:else}
  <p class="footnote">Switch on “Write the week” under the quick model in Settings.</p>
{/if}

<style>
  /* Prose, held to a length that can be read however wide the card is. */
  .words {
    max-width: 68ch;
    margin: 0;
    color: var(--fg);
    font-size: var(--text-md);
    line-height: var(--leading-normal);
  }

  .footnote-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    margin-top: var(--sp-3);
    padding: 0;
    border: 0;
    background: none;
    color: var(--fg-subtle);
    font: inherit;
    font-size: var(--text-xs);
    cursor: pointer;
  }

  .footnote-btn:hover:not(:disabled) {
    color: var(--fg-muted);
  }

  /* A card's one action, as a button: a faint footnote link is for the
     second thing on a card, not the only thing on it. */
  .action {
    margin-top: var(--sp-2);
  }

  .footnote {
    margin: var(--sp-3) 0 0;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    line-height: var(--leading-normal);
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .action,
  :global([data-phone]) .footnote-btn {
    min-height: 40px;
  }
</style>

<script lang="ts">
  // The newest brief, and the full one opening inside the card.

  import { overview } from '../../lib/overview/overview.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import { panels } from '../../lib/ui/panels.svelte'
  import { briefs } from '../../lib/brief/brief.svelte'
  import { briefDay, KIND_INFO } from '../../lib/brief/brief'
  import { listening } from '../../lib/player/listen.svelte'
  import { todayIso } from '../../lib/time'
  import { renderMarkdown } from '../../lib/editor/markdown'
  import type { BriefKind, RoutineRun } from '../../lib/types'
  import BriefStats from '../brief/BriefStats.svelte'
  import BriefView from '../brief/BriefView.svelte'
  import BriefTimeline from '../brief/BriefTimeline.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'

  const { widget }: { widget: Widget } = $props()

  // The newest brief of any kind, drawn from the briefs store the Brief panel
  // and Settings → Briefs share. The counts and the timeline are the digest
  // the brief was written from, not another read of the calendar, so the
  // card and the words it opens can never disagree.

  const latestBrief = $derived(briefs.latest)

  /** The brief "Make one now" makes when there is none: the evening one
   *  after six, when a morning brief would be about a day nearly over. */
  const firstKind = $derived<BriefKind>(new Date().getHours() >= 18 ? 'evening' : 'morning')

  /** What the card says with no brief to show, naming when the next one
   *  comes if one is switched on. */
  const briefEmpty = $derived.by(() => {
    const on = (['morning', 'evening', 'weekly'] as BriefKind[])
      .map((k) => briefs.routineOf(k))
      .find((r) => r?.enabled)
    if (!on) {
      return 'No brief yet. A brief is the day ahead in a few minutes: what matters most, who you’re meeting, what’s due.'
    }
    const when = on.when ? on.when.charAt(0).toLowerCase() + on.when.slice(1) : ''
    return when
      ? `No brief yet. The ${on.name.toLowerCase()} comes ${when}, or make one now.`
      : 'No brief yet. Make one now to see what it says.'
  })

  /** Read a brief aloud in the player in the top bar, or stop if it already is. */
  function listenToBrief(run: RoutineRun) {
    if (briefs.isListening(run)) listening.stop()
    else void briefs.listen(run)
  }
</script>

{#if !briefs.enabled}
  <p class="dim">Briefs aren’t available on this device.</p>
{:else if latestBrief?.brief}
  {@const run = latestBrief}
  {@const b = latestBrief.brief}
  {@const reading = briefs.isListening(run)}
  <div class="brief">
    <!-- On the card's own heading line. -->
    <div class="brief-actions on-heading">
      {#if !overview.briefOpen}
        <button
          class="btn btn-sm pill"
          aria-pressed={reading}
          disabled={!listening.available}
          title={listening.available
            ? reading
              ? 'Stop reading it aloud'
              : 'Hear this brief read aloud'
            : 'You can’t listen in this window.'}
          onclick={() => listenToBrief(run)}
        >
          <Icon name={reading ? 'stop' : 'play'} size={12} />
          {reading ? 'Stop' : 'Listen'}
        </button>
      {/if}
      <button
        class="btn btn-sm pill"
        aria-expanded={overview.briefOpen}
        onclick={() => (overview.briefOpen = !overview.briefOpen)}
      >
        {overview.briefOpen ? 'Show less' : 'Read'}
      </button>
    </div>
    <!-- A disabled button's tooltip is out of reach of touch and keys. -->
    {#if !listening.available && !overview.briefOpen}
      <p class="footnote unheard">You can’t listen in this window.</p>
    {/if}
    {#if !overview.briefOpen}
      <!-- Which day, only when it is not this one: the page says today's. -->
      {#if b.day !== todayIso()}<p class="eyebrow brief-eyebrow">{briefDay(b.day)}</p>{/if}
      <!-- The model's own sentence, **bold** and all: rendered, not shown
           as the asterisks it was written with. `renderMarkdown` escapes
           before it marks anything up. -->
      <!-- eslint-disable-next-line svelte/no-at-html-tags -->
      <div class="brief-headline">{@html renderMarkdown(b.headline, { linkHosts: true })}</div>
      {@const day = b.digest.sections.includes('schedule')}
      <BriefStats digest={b.digest} compact clashes={!day} />
      {#if day}<BriefTimeline digest={b.digest} compact />{/if}
    {/if}
    {#if overview.briefOpen}
      <div class="brief-full">
        <BriefView panel={widget.id} />
      </div>
    {/if}
    {#if briefs.error}<p class="footnote">{briefs.error}</p>{/if}
  </div>
{:else if !briefs.loaded}
  <Loading label="Reading your briefs…" />
{:else}
  <p class="dim">
    {briefs.isMaking(firstKind)
      ? `Making your ${KIND_INFO[firstKind].name.toLowerCase()}. It takes a minute or two.`
      : briefEmpty}
  </p>
  <div class="brief-actions">
    <button
      class="btn btn-outline btn-sm"
      disabled={briefs.isMaking(firstKind)}
      onclick={() => void briefs.makeNow(firstKind)}
    >
      {briefs.isMaking(firstKind) ? 'Making it…' : 'Make one now'}
    </button>
    <button class="btn btn-sm" onclick={() => panels.openSettings('briefs')}>
      Set up briefs
    </button>
  </div>
  {#if briefs.error}<p class="footnote">{briefs.error}</p>{/if}
{/if}

<style>
  /* ── Today's brief ──────────────────────────────────────────────── */

  .brief {
    display: flex;
    flex-direction: column;
    gap: var(--sp-5);
    min-width: 0;
    container-type: inline-size;
  }
  .brief-eyebrow {
    margin: 0 0 calc(-1 * var(--sp-3));
  }
  /* The one sentence the brief opens on, set the way the page sets reading,
     and the largest words on the page it is on. */
  .brief-headline {
    max-width: 44em;
    color: var(--fg);
    font-family: var(--font-read);
    font-size: var(--text-lg);
    line-height: var(--leading-snug);
    text-wrap: pretty;
  }
  @container (min-width: 640px) {
    .brief-headline {
      font-size: var(--text-xl);
      line-height: 1.38;
    }
  }
  .brief-headline :global(p) {
    margin: 0;
  }
  .brief-headline :global(strong) {
    font-weight: 600;
  }
  .brief-full {
    margin-top: var(--sp-2);
  }
  .brief-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  /* Beside the card's name, where they do not come between the sentence and
     the day under it. Not while the page is arranged: the handles are there. */
  .on-heading {
    justify-content: flex-end;
    height: 28px;
    margin: calc(-28px - var(--card-gap)) 0 calc(var(--card-gap) - var(--sp-5));
  }
  :global([data-phone]) .on-heading {
    margin-bottom: calc(var(--card-gap) - var(--sp-4));
  }
  :global(.card.editing) .on-heading {
    display: none;
  }
  .pill {
    border-radius: var(--radius-pill);
    background: color-mix(in oklab, var(--bg-raised) 72%, transparent);
    color: var(--fg);
  }
  .pill:hover:not(:disabled) {
    background: var(--bg-raised);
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
  /* The column's own gap spaces it. */
  .unheard {
    margin: 0;
  }
</style>

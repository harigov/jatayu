<script lang="ts">
  // How it is done: a few short lines, the whole of the steps for who asks, and
  // a video. The lines of an exercise are the library's, and of any other step
  // what was written of it as its session was started.

  import { untrack } from 'svelte'
  import { muscleName } from '../../lib/health/health'
  import { howto } from '../../lib/sessions/howto.svelte'
  import Loading from '../ui/Loading.svelte'
  import VideoCard from '../video/VideoCard.svelte'

  let {
    what,
    exercise,
    glanced = false,
  }: {
    what: string
    /** Its id, '' for an exercise with none, null for any other step. */
    exercise: string | null
    /** The cues are said above already: where the window is tall enough, or
     *  at any height. */
    glanced?: boolean | 'always'
  } = $props()

  /** Longer than this is not read between two sets. */
  const SHORT = 140

  const known = $derived(howto.of(what, exercise))
  const info = $derived(known.exercise)
  const name = $derived(info?.name ?? what)
  const steps = $derived(info?.instructions ?? [])
  const cues = $derived.by(() => {
    if (info?.cues?.length) return info.cues
    const first = steps.slice(0, 3)
    return first.length && first.every((s) => s.length <= SHORT) ? first : known.lines
  })
  const muscles = $derived(
    [...(info?.primary ?? []), ...(info?.secondary ?? [])].map(muscleName).join(' · '),
  )
  /** The steps say more than the list above them does. */
  const more = $derived(!!info?.cues?.length || !howto.shown || steps.length > cues.length)

  let all = $state(false)

  $effect(() => {
    const [w, e] = [what, exercise]
    untrack(() => void howto.read(w, e))
  })
</script>

<section class="how" aria-label="How it’s done">
  <div class="head">
    <h3 class="eyebrow">How it’s done</h3>
    {#if cues.length}
      <button
        type="button"
        class="btn btn-sm"
        aria-expanded={howto.shown}
        onclick={() => (howto.shown = !howto.shown)}
      >
        {howto.shown ? 'Hide' : 'Show'}
      </button>
    {/if}
  </div>

  {#if howto.shown && cues.length}
    <ol class={['cues', { glanced, always: glanced === 'always' }]}>
      {#each cues as cue, at (at)}<li>{cue}</li>{/each}
    </ol>
  {/if}
  {#if muscles}<p class="quiet">{muscles}</p>{/if}

  {#if steps.length && more}
    <button type="button" class="link" aria-expanded={all} onclick={() => (all = !all)}>
      All the steps
    </button>
    {#if all}
      <ol>
        {#each steps as step, at (at)}<li>{step}</li>{/each}
      </ol>
    {/if}
  {/if}

  {#if known.read}
    {#if known.video}
      {#key known.video.url}<VideoCard link={known.video} alone />{/key}
    {/if}
    {#if known.busy || (known.looking && !known.video)}
      <Loading label="Looking on YouTube…" />
    {:else if known.error}
      <p class="quiet" role="alert">{known.error}</p>
      <button
        type="button"
        class="btn btn-outline btn-sm"
        onclick={() => void howto.find(what, exercise, known.another)}
      >
        Try again
      </button>
    {:else}
      <div class="find">
        <button
          type="button"
          class="btn btn-outline btn-sm"
          onclick={() => void howto.find(what, exercise, !!known.video)}
        >
          {known.video ? 'Another video' : 'Find a video'}
        </button>
        <span class="quiet">Searches YouTube for “{known.search || name}”.</span>
      </div>
    {/if}
  {/if}
</section>

<style>
  .how {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--sp-2);
    text-align: left;
  }
  .head {
    display: flex;
    align-self: stretch;
    align-items: center;
    justify-content: space-between;
    min-height: var(--ctl-sm);
  }
  h3 {
    margin: 0;
  }
  ol {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding-left: var(--sp-5);
    color: var(--fg-muted);
  }
  .quiet {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .link {
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .how > :global(figure) {
    align-self: stretch;
  }
  .find {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-3);
  }
  :global([data-phone]) .head {
    min-height: 44px;
  }
  :global([data-phone]) .cues {
    font-size: var(--text-md);
  }
  :global([data-phone]) .how .btn,
  :global([data-phone]) .link {
    min-height: 44px;
  }
  .cues.always {
    display: none;
  }
  /* The same height as `.glance` in `SessionStep`. */
  @media (min-height: 760px) {
    .cues.glanced {
      display: none;
    }
  }
</style>

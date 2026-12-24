<script lang="ts">
  // One thing to try, and how the last one went.

  import { growth } from '../../lib/assistant/growth.svelte'
  import type { GrowthCadence, GrowthNote, GrowthResponse } from '../../lib/types'
  import Loading from '../ui/Loading.svelte'

  // ── Today's brief ────────────────────────────────────────────────────
  //
  // One thing to try: today's note, else the look back that is due, else the
  // week's theme. The store holds the answer; a refused one is said under it.
  const tryView = $derived(growth.view)

  // Nothing to answer while feedback is off -- switched off, or the
  // assistant not on or not dreaming: the card says so instead.
  const tryNote = $derived(tryView?.on ? (tryView.current ?? null) : null)

  const tryDue = $derived(tryNote || !tryView?.on ? null : (tryView.due[0] ?? null))

  let tryError = $state<string | null>(null)

  async function tryAnswer(id: string, response: GrowthResponse) {
    tryError = null
    try {
      await growth.respond(id, response)
    } catch (e) {
      tryError = e instanceof Error ? e.message : String(e)
    }
  }

  async function tryAddCheck(n: GrowthNote) {
    tryError = null
    try {
      await growth.addSendCheck(n)
    } catch (e) {
      tryError = e instanceof Error ? e.message : String(e)
    }
  }

  function aboutOf(n: GrowthNote): string | null {
    const a = n.about
    if (!a) return null
    return a.type === 'person' ? `about ${a.name || a.email}` : `about ${a.title}`
  }

  const CADENCE_QUIET: Record<GrowthCadence, string> = {
    off: 'Feedback is off. Turn it on in About you.',
    weekly: 'Nothing today. Feedback comes about once a week.',
    fewAWeek: 'Nothing today. Feedback comes a few times a week.',
    daily: 'Nothing today. A note comes when there is something worth saying.',
  }
</script>

<!-- ── One thing to try ──────────────────────────────────────────── -->
{#if !tryView}
  {#if growth.error}
    <p class="dim">{growth.error}</p>
  {:else}
    <Loading />
  {/if}
{:else if tryNote}
  <div class="try">
    <p class="try-obs">{tryNote.observation}</p>
    <p class="try-suggestion">{tryNote.suggestion}</p>
    {#if aboutOf(tryNote)}<p class="try-about">{aboutOf(tryNote)}</p>{/if}
    <div class="try-actions">
      <button
        class="btn btn-sm btn-outline"
        disabled={growth.answering !== null}
        onclick={() => void tryAnswer(tryNote.id, 'try')}
      >
        I’ll try it
      </button>
      <button
        class="btn btn-sm"
        disabled={growth.answering !== null}
        onclick={() => void tryAnswer(tryNote.id, 'notForMe')}
      >
        Not for me
      </button>
      {#if tryNote.sendCheck}
        {#if growth.checks[tryNote.id]}
          <span class="try-added" role="status">
            {growth.checks[tryNote.id] === 'added'
              ? 'Added to your send checks'
              : 'Already in your send checks'}
          </span>
        {:else}
          <button
            class="btn btn-sm"
            disabled={growth.adding !== null}
            onclick={() => void tryAddCheck(tryNote)}
          >
            Add to send checks
          </button>
        {/if}
      {/if}
    </div>
  </div>
{:else if tryDue}
  <div class="try">
    <p class="try-obs">You were trying:</p>
    <p class="try-suggestion">{tryDue.suggestion}</p>
    <div class="try-actions" role="group" aria-label="How did it go?">
      <button
        class="btn btn-sm btn-outline"
        disabled={growth.answering !== null}
        onclick={() => void tryAnswer(tryDue.id, 'helped')}
      >
        It helped
      </button>
      <button
        class="btn btn-sm btn-outline"
        disabled={growth.answering !== null}
        onclick={() => void tryAnswer(tryDue.id, 'notHelpful')}
      >
        Not really
      </button>
      <button
        class="btn btn-sm btn-outline"
        disabled={growth.answering !== null}
        onclick={() => void tryAnswer(tryDue.id, 'stillTrying')}
      >
        Still trying
      </button>
    </div>
  </div>
{:else if tryView.on && tryView.week}
  <div class="try">
    <p class="try-obs">This week</p>
    <p class="try-suggestion">{tryView.week.text}</p>
    {#if tryView.week.why}<p class="try-obs">{tryView.week.why}</p>{/if}
  </div>
{:else}
  <p class="dim">
    {tryView.on || tryView.settings.cadence === 'off'
      ? CADENCE_QUIET[tryView.settings.cadence]
      : 'To get feedback, turn on Assistant and the nightly review in Settings.'}
  </p>
{/if}
{#if tryError}<p class="footnote" role="alert">{tryError}</p>{/if}

<style>
  .try {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
  }
  /* Prose, held to a length that can be read however wide the card is. */
  .try p {
    max-width: 68ch;
    margin: 0;
    overflow-wrap: anywhere;
    line-height: var(--leading-normal);
  }
  .try-obs {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .try-suggestion {
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 500;
  }
  .try-about {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .try-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-top: var(--sp-2);
  }
  .try-added {
    align-self: center;
    color: var(--fg-muted);
    font-size: var(--text-xs);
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

  :global([data-phone]) .try-actions .btn {
    min-height: 40px;
  }
</style>

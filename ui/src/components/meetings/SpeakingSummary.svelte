<!--
  How the person spoke in this meeting, under its note: their own figures,
  keeping the meeting out of what they track, and, when scoring is on or a
  score is there, how well they put it. For the owner of the vault alone, and
  drawn without colour that would read as a grade: these are numbers among
  numbers.
-->
<script lang="ts">
  import { api } from '../../lib/api'
  import InfoTip from '../settings/InfoTip.svelte'
  import { sentence } from '../../lib/settings/backup'
  import { meetings } from '../../lib/meetings/meetings.svelte'
  import {
    opinionLine,
    overallScore,
    scoreAreas,
    scoreLabel,
    scoreMethod,
    speakingFigures,
  } from '../../lib/meetings/speaking-format'
  import { errorMessage } from '../../lib/state.svelte'
  import type { MeetingSpeaking, NoteId } from '../../lib/types'

  let {
    noteId,
    revision,
    usualDb,
  }: {
    noteId: NoteId
    /** Moves when the transcript or what was read from it has changed. */
    revision: number
    /** The owner's usual level on this meeting's microphone, when known. */
    usualDb?: number | null
  } = $props()

  let spoke = $state<MeetingSpeaking | null>(null)
  let problem = $state<string | null>(null)
  let busy = $state<'leaving' | 'scoring' | 'rating' | null>(null)
  let shownFor: NoteId | null = null
  let asked = 0

  /** Only the newest answer for the open note counts. */
  async function load(id: NoteId) {
    const turn = ++asked
    try {
      const s = await api.meetingSpeaking(id)
      if (id === noteId && turn === asked) spoke = s
    } catch {
      // Keep what is on screen; the next change tries again.
    }
  }

  $effect(() => {
    const id = noteId
    void revision
    if (shownFor !== id) {
      shownFor = id
      spoke = null
      problem = null
      busy = null
    }
    void load(id)
  })

  async function act(what: NonNullable<typeof busy>, run: (id: NoteId) => Promise<unknown>) {
    const id = noteId
    busy = what
    problem = null
    try {
      await run(id)
      if (id === noteId) await load(id)
    } catch (e) {
      if (id === noteId) problem = sentence(errorMessage(e))
    } finally {
      if (id === noteId) busy = null
    }
  }

  const leave = (out: boolean) => act('leaving', (id) => api.leaveMeetingOut(id, out))
  const score = () => act('scoring', (id) => api.scoreEloquence(id))
  const rate = (rating: number) => act('rating', (id) => api.rateEloquence(id, rating))

  const figures = $derived(spoke?.observation ? speakingFigures(spoke.observation, usualDb) : [])
  const eloquence = $derived(spoke?.rateFirst ? null : (spoke?.eloquence ?? null))
  const trusted = $derived(meetings.view?.settings.eloquence?.trusted ?? null)
  const offersLeaving = $derived(
    !!spoke && (spoke.leftOut || !!spoke.observation || !!spoke.eloquence),
  )
  const MARKS = Array.from({ length: 10 }, (_, i) => i + 1)
</script>

{#if spoke}
  <section class="spoke" aria-label="How you spoke">
    <span>
      <span class="eyebrow">How you spoke</span>
      <InfoTip
        label="About how you spoke"
        text="Worked out from your own part of the recording. Only you see it."
      />
    </span>

    {#if figures.length > 0}
      <dl class="figures">
        {#each figures as f (f.id)}
          <div title={f.title}>
            <dt>{f.label}</dt>
            <dd>
              {f.value}
              {#if f.detail}<span class="detail">{f.detail}</span>{/if}
            </dd>
          </div>
        {/each}
      </dl>
    {:else if spoke.whyNone}
      <p>{sentence(spoke.whyNone)}</p>
    {/if}

    {#if spoke.rateFirst}
      <div class="rate">
        <span id="rate-{noteId}">How well did you put it? 1 to 10</span>
        <div class="marks" role="group" aria-labelledby="rate-{noteId}">
          {#each MARKS as n (n)}
            <button class="mark" disabled={busy !== null} onclick={() => void rate(n)}>{n}</button>
          {/each}
        </div>
        <span class="detail">Rate it first, then see Jatayu’s score.</span>
      </div>
    {:else if eloquence}
      <div class="scores">
        <p class="overall">Speaking score: {scoreLabel(overallScore(eloquence))} of 10</p>
        <ul>
          {#each scoreAreas(eloquence) as area (area.key)}
            <li>
              <span class="area">{area.label} <b>{scoreLabel(area.score)}</b></span>
              <q>{area.quote}</q>
              {#if area.why}<span class="detail">{area.why}</span>{/if}
            </li>
          {/each}
        </ul>
        {#if eloquence.suggestion}<p>Next time: {eloquence.suggestion}</p>{/if}
        <p class="detail">{opinionLine(trusted === scoreMethod(eloquence))}</p>
      </div>
    {:else if spoke.scoring && spoke.observation}
      <div class="row">
        <button
          class="btn btn-sm btn-outline"
          disabled={busy !== null}
          onclick={() => void score()}
        >
          {busy === 'scoring' ? 'Scoring…' : 'Score this meeting'}
        </button>
      </div>
    {/if}

    {#if offersLeaving}
      <div class="row">
        <button
          class="btn btn-sm btn-outline"
          disabled={busy !== null}
          onclick={() => void leave(!spoke!.leftOut)}
        >
          {spoke.leftOut ? 'Count this meeting' : 'Leave this meeting out'}
        </button>
        <span class="detail">
          {spoke.leftOut ? 'Puts it back into' : 'Takes it out of'} your charts, trackers and experiments.
        </span>
      </div>
    {/if}

    {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  </section>
{/if}

<style>
  .spoke {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-2) 0;
    margin-bottom: var(--sp-2);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  p {
    margin: 0;
  }
  .figures {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-5);
    margin: 0;
  }
  /* A long remark under one figure wraps in its own place rather than pushing
     the others apart. */
  .figures div {
    min-width: 0;
    max-width: 12rem;
  }
  dt {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  dd {
    margin: 0;
    color: var(--fg);
    font-variant-numeric: tabular-nums;
  }
  .detail {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  dd .detail {
    display: block;
  }
  .scores {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .overall {
    color: var(--fg);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-direction: column;
    overflow-wrap: anywhere;
  }
  .area b {
    font-weight: 600;
    color: var(--fg);
    font-variant-numeric: tabular-nums;
  }
  .rate {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .mark {
    min-width: 32px;
    height: 32px;
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg);
    font-variant-numeric: tabular-nums;
  }
  /* Two rows of five under a finger, never nine and one. */
  :global([data-phone]) .marks {
    display: grid;
    grid-template-columns: repeat(5, minmax(44px, 1fr));
    max-width: 20rem;
  }
  :global([data-phone]) .mark {
    height: 44px;
  }
  :global([data-phone]) dt,
  :global([data-phone]) .detail {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .row button {
    min-height: 44px;
  }
  .mark:hover:not(:disabled) {
    background: var(--bg-active);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .error {
    color: var(--danger);
  }
</style>

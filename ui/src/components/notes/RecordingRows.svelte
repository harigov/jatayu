<!--
  The recordings that are not notes yet: moving through the pipeline, or
  stopped on a failure. Rows at the head of the notes list, where the note
  each becomes will be, and folded into one when there are several: what they
  have to say is passing, and the notes are what the list is for.
-->
<script lang="ts">
  import { stageLabel } from '../../lib/meetings/meetings-format'
  import { meetings } from '../../lib/meetings/meetings.svelte'
  import { notes } from '../../lib/notes/notes.svelte'
  import { details } from '../../lib/phone/phone.svelte'
  import type { Recording } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'

  /** Being written up: not still being recorded, and not stopped. */
  const writing = $derived(
    meetings.recordings.filter((r) => r.stage.type !== 'failed' && r.stage.type !== 'recording'),
  )
  const folded = $derived(writing.length > 2)
  let unfolded = $state(false)

  const shown = $derived(
    meetings.recordings.filter((r) => !folded || unfolded || !writing.includes(r)),
  )

  let busy = $state<string | null>(null)
  /** The failure read in full, by a press: a finger has no tooltip. */
  let whole = $state<string | null>(null)

  /** How long ago it began, in as few letters as say it. */
  function age(iso: string): string {
    const minutes = Math.max(0, Math.round((Date.now() - Date.parse(iso)) / 60_000))
    if (minutes < 60) return `${minutes} min`
    const hours = Math.round(minutes / 60)
    return hours < 24 ? `${hours} hr` : `${Math.round(hours / 24)} d`
  }

  /** Open the draft note, over the list on a phone, as `NotesNav` does. */
  async function openNote(id: string) {
    await notes.openNote(id)
    details.open('notes')
  }

  async function act(r: Recording, what: (id: string) => Promise<unknown>) {
    busy = r.id
    try {
      await what(r.id)
    } finally {
      busy = null
    }
  }
</script>

{#snippet summary(r: Recording, line: string)}
  <span class="title">
    {#if r.stage.type === 'failed'}
      <span class="mark failed"><Icon name="alert" size={13} /></span>
    {:else}
      <span class="mark"><span class="spinner" aria-hidden="true"></span></span>
    {/if}
    <span class="name">{r.title}</span>
  </span>
  <span class="sub">{line} · {age(r.startedAt)}</span>
{/snippet}

<div class="recordings">
  {#if folded}
    <button class="rec press" aria-expanded={unfolded} onclick={() => (unfolded = !unfolded)}>
      <span class="title">
        <span class="mark"><span class="spinner" aria-hidden="true"></span></span>
        <span class="name">Writing up {writing.length} meetings</span>
        <span class="chevron" class:open={unfolded}><Icon name="chevron" size={12} /></span>
      </span>
    </button>
  {/if}
  {#each shown as r (r.id)}
    {#if r.stage.type === 'failed'}
      <div class="rec">
        {@render summary(r, 'Failed')}
        <!-- Two lines: a long error made this the loudest thing in the list.
             A draft note says it in full, so only a row without one has to. -->
        <button
          type="button"
          class="reason"
          class:whole={whole === r.id}
          aria-expanded={whole === r.id}
          title={r.noteId ? undefined : r.stage.reason}
          onclick={() => (whole = whole === r.id ? null : r.id)}
        >
          <span>{r.stage.reason}</span>
        </button>
        <div class="actions">
          <button
            class="btn btn-outline btn-sm"
            disabled={busy === r.id}
            onclick={() => void act(r, (id) => meetings.retryRecording(id))}>Try again</button
          >
          {#if r.noteId}
            <button class="btn btn-sm" onclick={() => void openNote(r.noteId!)}>Open note</button>
          {/if}
          <button
            class="btn btn-sm"
            disabled={busy === r.id}
            onclick={() => void act(r, (id) => meetings.discardRecording(id))}>Discard</button
          >
        </div>
      </div>
    {:else if r.noteId}
      <button class="rec press" onclick={() => void openNote(r.noteId!)}>
        {@render summary(r, 'Writing the summary')}
      </button>
    {:else}
      <div class="rec">{@render summary(r, stageLabel(r.stage))}</div>
    {/if}
  {/each}
</div>

<style>
  .recordings {
    display: flex;
    flex: none;
    flex-direction: column;
  }
  /* A row of the list: its words on the list's edge, its mark at the start of
     the title, no box. */
  .rec {
    display: flex;
    flex-direction: column;
    gap: 1px;
    width: 100%;
    padding: var(--sp-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .press {
    cursor: pointer;
  }
  .press:hover {
    background: var(--bg-hover);
  }
  .title {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  .name {
    overflow: hidden;
    color: var(--fg);
    font-size: var(--text-base);
    font-weight: 500;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .mark {
    display: grid;
    flex: none;
    place-items: center;
    width: 13px;
  }
  .mark.failed {
    color: var(--danger);
  }
  .chevron {
    display: grid;
    flex: none;
    margin-left: auto;
    color: var(--fg-subtle);
    transform: rotate(180deg);
  }
  .chevron.open {
    transform: rotate(-90deg);
  }
  .sub {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .reason {
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    text-align: left;
    cursor: pointer;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  /* Clamped inside the button: WebKit does not clamp a button's own box. */
  .reason span {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .reason.whole span {
    display: block;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1);
    margin-top: var(--sp-1);
  }
  :global([data-phone]) .actions :global(.btn) {
    height: 40px;
  }
  .spinner {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    border: 1.5px solid var(--fg-faint);
    border-top-color: var(--accent);
    /* Smooth for the first ten seconds, then a slower stepped turn: the
       notes can take minutes, and a ring that is still turning says they are
       still being made without being redrawn every frame to say it. */
    animation:
      ky-spin 0.8s linear 12,
      ky-spin 1.2s steps(8) 9.6s infinite;
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }
</style>

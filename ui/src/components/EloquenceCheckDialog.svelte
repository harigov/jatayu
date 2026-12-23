<!--
  The meetings of the eloquence check, to rate one by one. A rating is given
  without seeing the model's score, so no score is drawn here.
-->
<script lang="ts">
  import { sentence } from '../lib/backup'
  import { friendlyDate } from '../lib/format'
  import { isoDate } from '../lib/time'
  import { notes } from '../lib/notes.svelte'
  import { panels } from '../lib/panels.svelte'
  import { app } from '../lib/state.svelte'
  import type { EloquenceCheckMeeting, NoteId } from '../lib/types'
  import Sheet from './Sheet.svelte'

  let {
    meetings,
    problem,
    onrate,
    onclose,
  }: {
    meetings: EloquenceCheckMeeting[]
    problem: string | null
    onrate: (noteId: NoteId, rating: number | null) => unknown
    onclose: () => void
  } = $props()

  const MARKS = Array.from({ length: 10 }, (_, i) => i + 1)
  /** The day a meeting began, where this is being read. */
  const dayOf = (at: string) => friendlyDate(isoDate(new Date(at)))

  async function open(noteId: NoteId) {
    onclose()
    panels.closeSettings()
    if (await app.goTo('notes')) await notes.openNote(noteId)
  }
</script>

<Sheet label="Rate your meetings" sheetClass="rate-meetings" fit {onclose}>
  <h2>Rate your meetings</h2>
  <p class="hint">How well did you put it in each? 1 to 10.</p>
  {#if problem}<p class="error" role="alert">{sentence(problem)}</p>{/if}
  <ul class="sheet-scroll">
    {#each meetings as m (m.noteId)}
      <li>
        <button class="meeting" onclick={() => void open(m.noteId)}>
          <span class="title">{m.title || 'Untitled meeting'}</span>
          <span class="when">{dayOf(m.startedAt)}{m.locked ? ' · Score seen' : ''}</span>
        </button>
        <select
          class="field"
          aria-label="Your rating for {m.title || 'Untitled meeting'}, {dayOf(m.startedAt)}"
          value={m.own ?? ''}
          disabled={m.locked}
          onchange={(e) =>
            void onrate(m.noteId, e.currentTarget.value ? Number(e.currentTarget.value) : null)}
        >
          <option value="">Not rated</option>
          {#each MARKS as n (n)}<option value={n}>{n}</option>{/each}
        </select>
      </li>
    {/each}
  </ul>
  <div class="sheet-row">
    <span class="spacer"></span>
    <button class="btn btn-primary" onclick={onclose}>Done</button>
  </div>
</Sheet>

<style>
  /* Thirty meetings are taller than any window: the list scrolls and the way
     out stays in reach. A phone's height is the shared sheet's. */
  :global(:root:not([data-phone]) .sheet.rate-meetings) {
    top: 10vh;
    max-height: 80vh;
  }
  h2 {
    margin: 0 0 var(--sp-1);
    font-size: var(--text-lg);
  }
  ul {
    margin: var(--sp-3) 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-1) 0;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .meeting {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    text-align: left;
  }
  .title {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--accent);
  }
  .when {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  select {
    flex: none;
    width: auto;
  }
  :global([data-phone]) .meeting,
  :global([data-phone]) select {
    min-height: 44px;
  }
  .error {
    color: var(--danger);
    font-size: var(--text-sm);
  }
</style>

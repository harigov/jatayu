<script lang="ts">
  import type { Entry, Purpose } from '../../lib/types'
  import { app } from '../../lib/state.svelte'
  import Icon from '../ui/Icon.svelte'
  import PurposeField from '../goals/PurposeField.svelte'
  import TagEditor from '../ui/TagEditor.svelte'

  let { entry }: { entry: Entry } = $props()
</script>

<div class="meta">
  {#if entry.location?.placeName || entry.location?.locality}
    <span class="place">
      <Icon name="place" size={13} weight={1.6} />
      {entry.location.placeName ?? entry.location.locality}
    </span>
  {/if}

  <TagEditor
    tags={entry.tags}
    onchange={(next: string[]) => {
      entry.tags = next
      app.scheduleSave()
    }}
    id="entry-tag-options"
  />

  {#if app.supportsOverview}
    <!-- The same field, worded the same, as a note's: what this day was for.
         Written through the store's own setter, which saves at once and keeps
         the list behind the page in step. -->
    <PurposeField
      value={entry.purpose}
      onchange={(next: Purpose | null) => void app.setEntryPurpose(entry.id, next)}
    />
  {/if}
</div>

<style>
  /* One line of what is known about the day: words that can be pressed, with
     no fills, as a note's are. Pulled left by their padding. */
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1);
    margin: var(--sp-3) 0 0 calc(var(--sp-2) * -1);
  }

  .place,
  .meta :global(.chip),
  .meta :global(.add) {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: var(--ctl-sm);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    background: none;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .meta :global(.chip:hover),
  .meta :global(.add:hover) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .meta :global(.purposefield .value) {
    color: var(--fg-subtle);
  }
  .meta :global(.purposefield .value.set) {
    color: var(--fg);
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  :global([data-phone]) .place,
  :global([data-phone]) .meta :global(.chip),
  :global([data-phone]) .meta :global(.add) {
    height: 40px;
  }
</style>

<script lang="ts">
  // The files going with a message being written, each with a way to take it
  // off. A picture in the words is not one of them (`MailCompose`).

  import type { DraftAttachment } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'

  let {
    attachments,
    onremove,
  }: {
    /** The chips, with where each sits in the draft's own attachments. */
    attachments: { attachment: DraftAttachment; index: number }[]
    onremove: (index: number) => void
  } = $props()
</script>

{#if attachments.length > 0}
  <div class="attachments">
    {#each attachments as { attachment: a, index } (index)}
      <span class="chip"
        >{a.filename}<button aria-label="Remove {a.filename}" onclick={() => onremove(index)}
          ><Icon name="close" size={10} /></button
        ></span
      >
    {/each}
  </div>
{/if}

<style>
  .attachments {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    font-size: var(--text-sm);
  }
  .chip button {
    display: grid;
    place-items: center;
    color: var(--fg-faint);
  }

  :global([data-phone]) .chip {
    min-height: 32px;
    padding: 0 0 0 var(--sp-3);
  }
  :global([data-phone]) .chip button {
    width: 32px;
    height: 32px;
  }
</style>

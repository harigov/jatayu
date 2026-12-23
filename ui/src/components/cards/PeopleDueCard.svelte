<script lang="ts">
  // Who is due a catch-up.

  import { friendlyDate } from '../../lib/format'
  import { lastLine, lateness } from '../../lib/library/keepintouch'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { library } from '../../lib/library/library.svelte'
  import type { Widget } from '../../lib/boards/dashboard'

  const { widget }: { widget: Widget } = $props()

  async function openItem(id: string) {
    if (!(await app.goTo('library'))) return
    await library.open(id)
  }

  /** Who is past due, most overdue first, as the backend ranked them. */
  const overdue = $derived(overview.peopleDue.filter((p) => p.daysOver >= 0))
</script>

<!-- ── Who to get in touch with ──────────────────────────────────── -->
{#if overdue.length === 0}
  <p class="dim">
    {overview.peopleDue.length === 0
      ? 'Nobody has a circle yet. Give people on the Contacts shelf one, and whoever is due a catch-up shows here.'
      : 'Nobody is overdue a catch-up.'}
  </p>
{:else}
  <ul class="plain">
    {#each overdue.slice(0, widget.size === 'small' ? 3 : widget.size === 'large' ? 12 : 6) as p (p.itemId)}
      <li>
        <button class="notelink" onclick={() => void openItem(p.itemId)}>
          <span class="nname">{p.name}</span>
          <span class="dim">{lateness(p)}</span>
        </button>
        {#if widget.size !== 'small'}
          <span class="footnote">{lastLine(p, friendlyDate)}</span>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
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

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .notelink {
    display: flex;
    align-items: baseline;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-1) var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  .nname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    min-height: 40px;
  }
  :global([data-phone]) .notelink:not(.mail-row) {
    align-items: center;
  }
</style>

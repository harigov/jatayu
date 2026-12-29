<script lang="ts">
  // Who is due a catch-up: their initials, why, and how late.

  import { friendlyDate } from '../../lib/format'
  import { lastLine, lateness } from '../../lib/library/keepintouch'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { library } from '../../lib/library/library.svelte'
  import type { Widget } from '../../lib/boards/dashboard'
  import Avatar from '../ui/Avatar.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  const { widget }: { widget: Widget } = $props()

  async function openItem(id: string) {
    if (handedOver('library', `item:${id}`)) return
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
      ? 'Choose how often to catch up with people in Contacts. Whoever is due shows here.'
      : 'Nobody is overdue a catch-up.'}
  </p>
{:else}
  <ul class="plain">
    {#each overdue.slice(0, widget.size === 'small' ? 3 : widget.size === 'large' ? 12 : 6) as p (p.itemId)}
      <li>
        <button class="notelink" onclick={() => void openItem(p.itemId)}>
          <Avatar name={p.name} size={32} />
          <span class="person">
            <span class="nname">{p.name}</span>
            {#if widget.size !== 'small'}
              <span class="why">{lastLine(p, friendlyDate)}</span>
            {/if}
          </span>
          <span class="late" class:past={p.daysOver > 0}>{lateness(p)}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .dim {
    margin: 0;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .plain {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .notelink {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    /* Wider than its column by the padding, so the words stand on the card's
       own margins. */
    width: calc(100% + var(--sp-2) * 2);
    padding: 6px var(--sp-2);
    margin: 0 calc(var(--sp-2) * -1);
    border-radius: var(--radius);
    text-align: left;
    color: var(--fg-muted);
    font-size: var(--text-base);
  }
  .notelink:hover {
    background: var(--bg-hover);
  }
  .person {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .nname,
  .why {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nname {
    color: var(--fg);
    font-weight: 500;
  }
  .why,
  .late {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .late {
    flex: none;
  }
  .late.past {
    color: var(--danger);
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    min-height: 40px;
  }
</style>

<script lang="ts">
  // Tomorrow's proposed tasks and time, to be answered before bed. Marking them
  // seen is `OverviewWidget`'s, not this card's: it happens whatever cards are on
  // the page.

  import { formatClock, timeOfDay } from '../../lib/format'
  import { calendar } from '../../lib/calendar/calendar.svelte'
  import { recordAs } from '../../lib/assistant/proposals.svelte'
  import ProposalGhost from '../assistant/ProposalGhost.svelte'
  import { proposedTomorrow } from '../../lib/cards/tomorrow'

  const tomorrowProposals = $derived(proposedTomorrow())
</script>

<!-- ── Plan for tomorrow ─────────────────────────────────────────── -->
{#if tomorrowProposals.length === 0}
  <p class="dim">No suggestions for tomorrow. Jatayu makes them in its nightly review.</p>
{:else}
  <ul class="plain plan-list">
    {#each tomorrowProposals as p (p.id)}
      {@const task = recordAs(p, 'task')}
      {@const block = recordAs(p, 'block')}
      <li>
        <ProposalGhost
          proposal={p}
          color={p.kind === 'block' ? calendar.colorOfSubject(block!.subject) : 'var(--app-todo)'}
        >
          <span class="plan-time">
            {#if block}{timeOfDay(new Date(block.start))}{:else if task?.dueTime}{formatClock(
                task.dueTime,
              )}{:else}All day{/if}
          </span>
          <span class="plan-title">
            {task?.title ?? (block ? calendar.titleOfBlock(block) : p.caption)}
          </span>
        </ProposalGhost>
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

  /* Not `display: flex`: each `<li>` wraps exactly one `ProposalGhost`, and
     a row-flex parent sizes a lone, non-growing child from its *content*
     rather than stretching it -- which `ProposalGhost`'s own
     `container-type: inline-size` (for its own internal wrap query) cannot
     supply, having removed content-based sizing from the contract. Left as
     a plain block, the `<li>` stretches to the list's width the way every
     other `ProposalGhost` caller's container already does, and the ghost
     fills it; row-flexed, every proposal on this card drew its time and
     title at zero width and showed only the "proposed" badge and buttons. */
  .plan-time {
    flex: none;
    margin-right: var(--sp-2);
    font-variant-numeric: tabular-nums;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
  .plan-title {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>

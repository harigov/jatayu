<script lang="ts">
  // The record, by day: one line a row, and where the view folds, neighbours
  // alike as one line that opens in place.

  import { APPS, APP_ORDER } from '../../lib/apps'
  import {
    byDay,
    fold,
    foldDetail,
    foldTitle,
    rowTime,
    under,
    type Entry,
  } from '../../lib/activity/activity'
  import type { IconName } from '../../lib/icons'
  import { sourceName } from '../../lib/notices/notices'
  import { notices } from '../../lib/notices/notices.svelte'
  import type { ActivityRow, ActivityKind } from '../../lib/types'
  import SettingsSection from '../settings/SettingsSection.svelte'
  import Icon from '../ui/Icon.svelte'
  import Symbol from '../ui/Symbol.svelte'

  let {
    rows,
    folding = false,
    openId,
    onopen,
  }: {
    rows: readonly ActivityRow[]
    folding?: boolean
    openId: string | null
    onopen: (id: string) => void
  } = $props()

  const days = $derived(
    byDay(rows).map((day) => ({
      ...day,
      entries: folding
        ? fold(day.rows)
        : day.rows.map((row): Entry => ({ fold: false, id: row.id, row })),
    })),
  )

  /** The folds opened in place. One holding the open row is open besides. */
  let unfolded = $state<string[]>([])

  function toggle(id: string) {
    unfolded = unfolded.includes(id) ? unfolded.filter((u) => u !== id) : [...unfolded, id]
  }

  /** For a row with no app of its own. */
  const KIND_ICONS: Record<ActivityKind, IconName> = {
    notice: 'bell',
    work: 'sparkle',
    chat: 'quote',
    tool: 'link',
    mailRule: 'mail',
    use: 'monitor',
    security: 'lock',
    other: 'info',
  }

  const source = (row: ActivityRow) => sourceName(row.source ?? '', notices.sources)
</script>

{#snippet mark(row: ActivityRow)}
  {@const section = APP_ORDER.find((s) => s === row.app)}
  <span
    class="mark"
    class:failed={row.outcome === 'failed'}
    style:--app={section ? `var(--app-${section})` : undefined}
    aria-hidden="true"
  >
    {#if section}<Symbol name={APPS[section].symbol} size={18} />
    {:else}<Icon name={KIND_ICONS[row.kind] ?? 'info'} size={16} />{/if}
  </span>
{/snippet}

{#snippet line(row: ActivityRow, child: boolean)}
  <button
    type="button"
    class="set-row set-link"
    class:child
    class:open={row.id === openId}
    aria-current={row.id === openId ? 'true' : undefined}
    data-row={row.id}
    onclick={() => onopen(row.id)}
  >
    {@render mark(row)}
    <span class="set-words">
      <span class="set-name">{row.text}</span>
      {#if under(row, source(row))}
        <span class="set-hint" class:failed={row.outcome === 'failed'}>
          {under(row, source(row))}
        </span>
      {/if}
    </span>
    <span class="time">{rowTime(row)}</span>
  </button>
{/snippet}

<div>
  {#each days as day (day.key)}
    <SettingsSection title={day.label}>
      {#each day.entries as entry (entry.id)}
        {#if entry.fold}
          {@const first = entry.rows[0]!}
          {@const open = unfolded.includes(entry.id) || entry.rows.some((r) => r.id === openId)}
          <button
            type="button"
            class="set-row set-link"
            aria-expanded={open}
            onclick={() => toggle(entry.id)}
          >
            {@render mark(first)}
            <span class="set-words">
              <span class="set-name">{foldTitle(entry.rows)}</span>
              <span class="set-hint">{foldDetail(entry.rows, source(first))}</span>
            </span>
            <span class="time">{rowTime(first)}</span>
          </button>
          {#if open}
            {#each entry.rows as row (row.id)}{@render line(row, true)}{/each}
          {/if}
        {:else if !entry.fold}
          {@render line(entry.row, false)}
        {/if}
      {/each}
    </SettingsSection>
  {/each}
</div>

<style>
  .set-row {
    gap: var(--sp-3);
  }
  .set-row.open {
    background: var(--bg-selected);
  }
  .set-words {
    flex: 1;
    min-width: 0;
  }
  .set-name,
  .set-hint {
    overflow: hidden;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow-wrap: anywhere;
  }
  .mark {
    display: inline-flex;
    justify-content: center;
    flex: none;
    width: 20px;
    color: var(--app, var(--fg-subtle));
  }
  .mark.failed,
  .set-hint.failed {
    color: var(--danger);
  }
  .time {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
</style>

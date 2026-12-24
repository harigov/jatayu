<script lang="ts">
  // The three Inbox cards: what is important, who is waiting on whom, and what
  // is coming back. One file because they are one kind of list, over `MailRow`.

  import { plural } from '../../lib/format'
  import { overview } from '../../lib/overview/overview.svelte'
  import { app } from '../../lib/state.svelte'
  import { snoozedUntilLabel, threadListDate, waitingSinceLabel } from '../../lib/mail/mail'
  import type { Widget } from '../../lib/boards/dashboard'
  import type { Thread } from '../../lib/types'
  import { rowsInList } from '../../lib/cards/rows'
  import MailRow from './MailRow.svelte'

  const { widget }: { widget: Widget } = $props()

  /** Rows a list card draws: a few when narrow, a page's worth across. */
  const listRows = $derived(rowsInList(widget.size))

  /** What a mail card says while it has no rows, for each card's own empty. */
  function inboxWaiting(empty: string): string {
    if (!app.supportsMail) return 'Mail isn’t available on this device.'
    return overview.loading ? 'Reading the Inbox…' : empty
  }

  /**
   * "Mail to follow up", split by who is waiting on whom, each thread once.
   *
   * The rows are shared between the two halves rather than given to each:
   * half each when both have plenty, and whatever one cannot use goes to the
   * other -- so a narrow card with nine replies owed and nothing to chase
   * shows five replies, not three and an empty half.
   */
  const followGroups = $derived.by(() => {
    const seen = new Set<string>()
    const reply: Thread[] = []
    const nudge: Thread[] = []
    for (const thread of overview.followUps) {
      const kind = thread.followUp?.kind
      if (!kind || seen.has(thread.id)) continue
      seen.add(thread.id)
      ;(kind === 'reply' ? reply : nudge).push(thread)
    }
    const half = Math.ceil(listRows / 2)
    const replies = Math.min(reply.length, Math.max(half, listRows - nudge.length))
    const nudges = Math.min(nudge.length, listRows - replies)
    return [
      {
        key: 'reply',
        label: 'Waiting on you',
        rows: reply.slice(0, replies),
        more: reply.length - replies,
      },
      {
        key: 'nudge',
        label: 'Waiting on them',
        rows: nudge.slice(0, nudges),
        more: nudge.length - nudges,
      },
    ].filter((g) => g.rows.length > 0)
  })
</script>

<!-- ── Important mail ────────────────────────────────────────────── -->
{#if widget.type === 'importantMail'}
  {#if overview.importantMail.length === 0}
    <p class="dim">{inboxWaiting('Nothing important is unread or waiting on your reply.')}</p>
  {:else}
    <ul class="plain">
      {#each overview.importantMail.slice(0, listRows) as thread (thread.id)}
        <MailRow
          {thread}
          meta={thread.followUp?.kind === 'reply'
            ? `Reply · ${threadListDate(thread.lastDate)}`
            : threadListDate(thread.lastDate)}
        />
      {/each}
    </ul>
    {#if overview.importantMail.length > listRows}
      <p class="footnote">
        And {plural(overview.importantMail.length - listRows, 'more thread')}.
      </p>
    {/if}
  {/if}
  <!-- ── Mail to follow up ─────────────────────────────────────────── -->
{:else if widget.type === 'mailFollowUps'}
  {#if followGroups.length === 0}
    <p class="dim">
      {inboxWaiting('Nobody is waiting on you, and you are not waiting on anybody.')}
    </p>
  {:else}
    {#each followGroups as group (group.key)}
      <h4 class="group-head">{group.label}</h4>
      <ul class="plain">
        {#each group.rows as thread (thread.id)}
          <MailRow
            {thread}
            meta={thread.followUp ? waitingSinceLabel(thread.followUp.since) : ''}
          />
        {/each}
      </ul>
      {#if group.more > 0}
        <p class="footnote">And {group.more.toLocaleString()} more.</p>
      {/if}
    {/each}
  {/if}
  <!-- ── Snoozed mail ──────────────────────────────────────────────── -->
{:else if widget.type === 'snoozedMail'}
  {#if overview.snoozedMail.length === 0}
    <p class="dim">{inboxWaiting('Nothing is snoozed.')}</p>
  {:else}
    <ul class="plain">
      {#each overview.snoozedMail.slice(0, listRows) as thread (thread.id)}
        <MailRow
          {thread}
          meta={thread.snoozedUntil
            ? snoozedUntilLabel(thread.snoozedUntil)
            : threadListDate(thread.lastDate)}
        />
      {/each}
    </ul>
    {#if overview.snoozedMail.length > listRows}
      <p class="footnote">And {plural(overview.snoozedMail.length - listRows, 'more thread')}.</p>
    {/if}
  {/if}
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
  /* "Waiting on you" over one half, "Waiting on them" over the other: the
     same small capitals "What's going on" labels its rows with. */
  .group-head {
    margin: var(--sp-3) 0 var(--sp-1);
    color: var(--fg-faint);
    font-size: var(--text-xs);
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  .group-head:first-child {
    margin-top: 0;
  }
</style>

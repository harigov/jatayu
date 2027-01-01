<script lang="ts">
  // The list column `MailView` swaps in for a mailbox's threads once an
  // Outbox row is picked in `MailNav` -- every message asked to be sent that
  // the server would not take, newest first (`outbox` in `mail.rs`): one
  // failing and waiting to be tried again, or one that failed for good and is
  // back to being written. Each says why, in the server's own words, with
  // what there is to do about it: edit it, send it again, or throw it away.

  import { formatSenders } from '../../lib/mail/mail'
  import { mail } from '../../lib/mail/mail.svelte'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { relativeTime } from '../../lib/format'
  import type { AccountId, OutboxItem } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'

  /** One account's Outbox, or every account's (`null`). */
  let { accountId }: { accountId: AccountId | null } = $props()

  const items = $derived(
    mail.outbox.filter((i) => accountId === null || i.draft.accountId === accountId),
  )

  function recipientsOf(item: OutboxItem): string {
    return (
      formatSenders([...item.draft.to, ...item.draft.cc, ...item.draft.bcc], 3) || '(no recipients)'
    )
  }

  /** What went wrong, in plain words, for the refusals mail servers make
   *  most; `''` for anything else, which is then said as it came. */
  function plainly(error: string): string {
    if (/\b5\.1\.1\b|user (address )?unknown|no such user|does not exist/i.test(error))
      return 'That address doesn’t exist.'
    if (/\b[45]\.2\.2\b|mailbox (is )?full|over quota/i.test(error)) return 'Their mailbox is full.'
    if (/\b5\.3\.4\b|\b552\b|too large|size limit/i.test(error)) return 'The message is too large.'
    if (/\b535\b|authentication (failed|unsuccessful)/i.test(error))
      return 'Your mail provider didn’t accept the password.'
    return ''
  }

  function status(item: OutboxItem): string {
    // Queued and due a while ago, never tried: its account has not got to
    // it. Not an error -- nothing has refused it -- but not on its way either.
    if (item.waiting) {
      return item.nextAttempt
        ? `Waiting to send · due ${relativeTime(item.nextAttempt)}`
        : 'Waiting to send'
    }
    if (!item.nextAttempt) return 'Not sent'
    const tries = item.attempts === 1 ? 'Tried once' : `Tried ${item.attempts} times`
    return `${tries} · trying again ${relativeTime(item.nextAttempt)}`
  }

  function more(e: MouseEvent, item: OutboxItem) {
    if (menu.at) return menu.close()
    menu.show(e, [
      {
        label: 'Discard',
        icon: 'trash',
        danger: true,
        run: () => void mail.discardOutbox(item),
      },
    ])
  }
</script>

{#if items.length === 0}
  <div class="empty-pull" use:pullToRefresh={{ refresh: () => mail.refreshOutbox() }}>
    <EmptyState lead="Nothing in the Outbox">
      {#snippet note()}Messages that couldn’t be sent wait here.{/snippet}
    </EmptyState>
  </div>
{:else}
  <div class="scroll outbox-rows" use:pullToRefresh={{ refresh: () => mail.refreshOutbox() }}>
    {#each items as item (item.draft.id)}
      <div class="row">
        <div class="body">
          <div class="line1">
            <span class="to">{recipientsOf(item)}</span>
            {#if accountId === null}
              <span class="from"
                >{accounts.account(item.draft.accountId)?.address ?? item.draft.identity}</span
              >
            {/if}
          </div>
          <div class="line2">
            <span class="subject">{item.draft.subject || '(no subject)'}</span>
          </div>
          <div class="state">{status(item)}</div>
          {#if item.draft.sendError}
            {@const plain = plainly(item.draft.sendError)}
            <div class="why" title={item.draft.sendError}>
              {plain ? `${plain} ${item.draft.sendError}` : item.draft.sendError}
            </div>
          {/if}
          <div class="actions">
            {#if item.waiting}
              <!-- Never tried, so there is nothing to stop and its undo window
                   is long gone: what helps is waking its account, whose next
                   round sends what is due. -->
              <button
                class="btn btn-sm btn-outline"
                onclick={() => void mail.syncNow(item.draft.accountId)}
              >
                Try now
              </button>
            {:else}
              <button class="btn btn-sm btn-outline" onclick={() => void mail.editOutbox(item)}>
                Edit
              </button>
              <button class="btn btn-sm btn-outline" onclick={() => void mail.retryOutbox(item)}>
                {item.nextAttempt ? 'Try now' : 'Send again'}
              </button>
            {/if}
            <IconButton icon="more" label="More" menu onclick={(e: MouseEvent) => more(e, item)} />
          </div>
        </div>
      </div>
    {/each}
  </div>
{/if}

<style>
  .outbox-rows {
    flex: 1;
    min-height: 0;
  }
  .row {
    display: flex;
    padding: var(--sp-2) var(--sp-4);
    border-bottom: 1px solid var(--border);
  }
  .body {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .line1,
  .line2 {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    overflow: hidden;
  }
  .to,
  .subject {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
  }
  .to {
    color: var(--fg);
  }
  .from {
    flex: none;
    max-width: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .subject {
    color: var(--fg);
    font-weight: 500;
  }
  .state {
    font-size: var(--text-xs);
    color: var(--danger);
    font-weight: 500;
  }
  .why {
    font-size: var(--text-sm);
    color: var(--fg-muted);
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-1);
  }

  /* ── On a phone ─────────────────────────────────────────────────────
     Lined up with the heading above, in a size to read, with the row's
     actions as buttons a finger can hit rather than small words. */
  :global([data-phone]) .row {
    padding: var(--sp-3) var(--sp-4) var(--sp-1);
  }
  :global([data-phone]) .to,
  :global([data-phone]) .subject {
    font-size: var(--text-base);
  }
  :global([data-phone]) .state,
  :global([data-phone]) .why {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .actions {
    margin-bottom: var(--sp-2);
  }
  :global([data-phone]) .actions .btn {
    min-height: 44px;
  }
  :global([data-phone]) .outbox-rows {
    padding-bottom: var(--fab-clear);
  }
</style>

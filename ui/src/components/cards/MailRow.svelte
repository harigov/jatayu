<script lang="ts">
  // One mail row, the same on all three Inbox cards: who, and the card's own
  // word on it -- when it came, how long it has waited, when it comes back --
  // over the subject. Two lines rather than one, because a narrow card is a
  // third of the page, and a sender and a subject on one line at that width
  // is neither.

  import { mail as mailStore } from '../../lib/mail/mail.svelte'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { threadPeople } from '../../lib/mail/mail'
  import type { Thread } from '../../lib/types'

  const { thread, meta }: { thread: Thread; meta: string } = $props()

  /** Who a mail row is from: the mail list's own rule, "Me" and all. */
  function mailWho(thread: Thread): string {
    return threadPeople(thread.participants, accounts.ownAddresses(thread.accountId)) || 'Nobody'
  }
</script>

<li>
  <button
    class="notelink mail-row"
    class:unread={thread.unreadCount > 0}
    onclick={() => void mailStore.openFromElsewhere(thread.id)}
  >
    <span class="mail-line">
      <span class="nname">{mailWho(thread)}</span>
      <span class="mail-meta">{meta}</span>
    </span>
    <span class="mail-subject">{thread.subject.trim() || '(no subject)'}</span>
  </button>
</li>

<style>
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

  /* Mail: who and when on the first line, the subject under it. */
  .mail-row {
    flex-direction: column;
    align-items: stretch;
    gap: 1px;
  }
  .mail-line {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  .mail-row.unread .nname {
    font-weight: 600;
  }
  .mail-meta {
    flex: none;
    color: var(--fg-faint);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .mail-subject {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-muted);
    font-size: var(--text-sm);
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

<script lang="ts">
  // One mail row, the same on all three Inbox cards: their initials, then who,
  // and the card's own word on it -- when it came, how long it has waited, when
  // it comes back -- over the subject. Two lines rather than one, because a
  // narrow card is a third of the page, and a sender and a subject on one line
  // at that width is neither.

  import { mail as mailStore } from '../../lib/mail/mail.svelte'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { threadPeople } from '../../lib/mail/mail'
  import type { Thread } from '../../lib/types'
  import Avatar from '../ui/Avatar.svelte'

  const { thread, meta }: { thread: Thread; meta: string } = $props()

  const own = $derived(accounts.ownAddresses(thread.accountId))

  /** Who a mail row is from: the mail list's own rule, "Me" and all. */
  const who = $derived(threadPeople(thread.participants, own) || 'Nobody')

  /** Whose initials to draw: the first who is not this account, or this account
   *  where nobody else has written yet. */
  const sender = $derived(
    thread.participants.find((p) => !own.has(p.email.toLowerCase())) ?? thread.participants[0],
  )
</script>

<li>
  <button
    class="notelink mail-row"
    class:unread={thread.unreadCount > 0}
    onclick={() => void mailStore.openFromElsewhere(thread.id)}
  >
    <!-- A row with no sender keeps the space, so the names stay in line. -->
    {#if sender}
      <Avatar name={sender.name} email={sender.email} size={28} />
    {:else}
      <span class="no-face" aria-hidden="true"></span>
    {/if}
    <span class="mail-text">
      <span class="mail-line">
        <span class="nname">{who}</span>
        <span class="mail-meta">{meta}</span>
      </span>
      <span class="mail-subject">{thread.subject.trim() || '(no subject)'}</span>
    </span>
  </button>
</li>

<style>
  .notelink {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    /* Wider than its column by the padding, so the initials and the date stand
       on the card's own margins. */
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
  .no-face {
    flex: none;
    width: 28px;
  }
  .mail-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  /* Who and when on the first line, the subject under it. */
  .mail-line {
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  .nname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
    font-weight: 500;
  }
  .mail-row.unread .nname {
    font-weight: 600;
  }
  .mail-meta {
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .mail-subject {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  /* A phone: what a card lists is a thing to press, and a pointer's target is
     not a fingertip's. */
  :global([data-phone]) .notelink {
    min-height: 40px;
  }
</style>

<script lang="ts">
  // One conversation in a list of them: the mailbox's own and a search's draw
  // the same row, and an Inbox's follow-ups and invitations are that row with
  // something beside or under it. What a row does when pressed or swiped is the
  // list's to say (`MailView`), and comes in as `rows`.

  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { accountColor } from '../../lib/ui/avatar'
  import { phone } from '../../lib/phone/phone.svelte'
  import {
    followUpPill,
    inviteRowWhen,
    searchPlace,
    snippetText,
    threadPeople,
  } from '../../lib/mail/mail'
  import { mail } from '../../lib/mail/mail.svelte'
  import type { SwipeAction } from '../../lib/ui/swipe'
  import { sorting } from '../../lib/mail/sorting.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import type { MenuItem } from '../../lib/ui/menu'
  import type { AccountId, FollowUpKind, Thread, ThreadId } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import SwipeRow from '../ui/SwipeRow.svelte'

  let {
    thread: t,
    followUp = null,
    invite = false,
    unified,
    dots = null,
    rows,
  }: {
    thread: Thread
    /** The section at the top it is drawn in, if any. */
    followUp?: FollowUpKind | null
    /** Drawn as an invitation waiting for an answer. */
    invite?: boolean
    /** Every account's mail in one list, so a row says whose it is. */
    unified: boolean
    /** Every mail account, for their colors, where the list holds more than
     *  one account's mail; else no dot. */
    dots?: readonly AccountId[] | null
    rows: {
      swipeRight: (t: Thread) => SwipeAction[]
      swipeLeft: (t: Thread) => SwipeAction[]
      click: (e: MouseEvent, id: ThreadId) => void
      menu: (t: Thread) => MenuItem[]
      /** What the date column says. */
      date: (t: Thread) => string
      accountLabel: (id: AccountId) => string
    }
  } = $props()

  /** What a follow-up row's pill means, for its title. */
  const WAITING: Record<FollowUpKind, string> = {
    reply: 'Waiting on your reply',
    nudge: 'Nobody has answered your last message',
  }

  function answerInvite(t: Thread, response: 'accepted' | 'tentative' | 'declined') {
    const invite = t.invite
    if (!invite) return
    void mail.respondToInvite(invite.message, response)
  }

  /** Shift+click would otherwise also select the text of every row between
   *  the two -- the browser's own range selection, not ours. */
  function noTextRange(e: MouseEvent) {
    if (e.shiftKey) e.preventDefault()
  }
</script>

<!-- One thread in a list -- the mailbox's own and a search's draw the same
   row. Whether it is unread is said once, down the left edge, and by how
   bright its words are, and everything else on the row keeps quiet: most of
   an inbox can be unread at once, so anything louder repeats on every line.
   The tick takes the dot's place once the row is picked. `followUp` is the
   section at the top it is drawn in, if any, which a pill names. -->
{#snippet threadButton(followUp: FollowUpKind | null, invite = false)}
  {@const picked = mail.checked.has(t.id)}
  {@const preview = snippetText(t.snippet)}
  {@const sorted = sorting.categoryOf(t)}
  <button
    class="row list-row"
    data-thread={t.id}
    class:sel={mail.selectedThread === t.id}
    class:checked={picked}
    class:unread={t.unreadCount > 0}
    class:follow={followUp !== null && !phone.on}
    class:invite
    aria-current={mail.selectedThread === t.id ? 'true' : undefined}
    aria-pressed={picked ? true : undefined}
    onmousedown={noTextRange}
    onclick={(e) => rows.click(e, t.id)}
    oncontextmenu={(e) => menu.show(e, rows.menu(t))}
  >
    {#if picked}
      <span class="tick" aria-hidden="true"><Icon name="tick" size={11} weight={2.5} /></span>
    {:else}
      <span class="dot" class:on={t.unreadCount > 0} aria-hidden="true"></span>
    {/if}
    <span class="who">
      {#if t.unreadCount > 0}<span class="sr-only">Unread, </span>{/if}
      <span class="from">{threadPeople(t.participants, accounts.ownAddresses(t.accountId))}</span>
      {#if t.messageCount > 1}<span class="count">{t.messageCount}</span>{/if}
    </span>
    <span class="gist">
      <span class="words">
        <span class="subject">{t.subject || '(no subject)'}</span>
        {#if preview}<span class="snippet">{preview}</span>{/if}
      </span>
    </span>
    <span class="side">
      <!-- One word of where it stands, by the date: why a follow-up is at the
         top, else where a search found it. The category is the tab it is
         filed under, so it is only said where the row has room to spare, and
         not beside the flag that already says Priority. -->
      {#if followUp && t.followUp}
        <span class="sorted waiting" title={WAITING[followUp]}>{followUpPill(t.followUp)}</span>
      {:else if mail.searchQuery.trim() && searchPlace(mail.searchPlaces[t.id])}
        <span class="sorted place" title="Where this conversation is"
          >{searchPlace(mail.searchPlaces[t.id])}</span
        >
      {:else if sorted && !(t.category === 'priority' && sorted.treatAs === 'priority')}
        <span class="sorted filed" title="Sorted as {sorted.name}">{sorted.name}</span>
      {/if}
      {#if t.category === 'priority'}
        <span class="mark priority" title="Priority"
          ><Icon name="flag" size={12} /><span class="sr-only">Priority</span></span
        >
      {/if}
      {#if t.starred}
        <span class="mark starred" title="Starred"
          ><Icon name="star" size={12} filled /><span class="sr-only">Starred</span></span
        >
      {/if}
      {#if t.hasAttachments}
        <span class="mark" title="Has an attachment"
          ><Icon name="paperclip" size={12} /><span class="sr-only">Has an attachment</span></span
        >
      {/if}
      <!-- Which account, where the list mixes them: at this end, away from the
         unread dot. -->
      {#if dots}
        <span
          class="acct"
          style:background={accountColor(t.accountId, dots)}
          title={rows.accountLabel(t.accountId)}
          aria-hidden="true"
        ></span>
      {/if}
      <span class="date">
        {#if invite && t.invite}{inviteRowWhen(t.invite)}{:else}{rows.date(t)}{/if}
      </span>
      {#if unified}
        <span class="sr-only">{rows.accountLabel(t.accountId)}</span>
      {/if}
    </span>
  </button>
{/snippet}

{#if invite}
  <!-- An invitation waiting for an answer: the ordinary row with its event's
     day and time in the date column, and the three answers in a strip under
     it -- siblings of the row, not children, so a click answers without
     opening the conversation. -->
  <SwipeRow
    toRight={() => rows.swipeRight(t)}
    toLeft={() => rows.swipeLeft(t)}
    disabled={mail.checked.size > 0}
  >
    <div class="invite-row">
      {@render threadButton(null, true)}
      {#if t.invite?.method === 'request'}
        <div class="invite-actions">
          <button
            class="invite-act"
            onclick={(e) => {
              e.stopPropagation()
              answerInvite(t, 'accepted')
            }}>Accept</button
          >
          <button
            class="invite-act"
            onclick={(e) => {
              e.stopPropagation()
              answerInvite(t, 'tentative')
            }}>Maybe</button
          >
          <button
            class="invite-act"
            onclick={(e) => {
              e.stopPropagation()
              answerInvite(t, 'declined')
            }}>Decline</button
          >
        </div>
      {/if}
    </div>
  </SwipeRow>
{:else if followUp}
  <!-- A row in a follow-up section at the top of the Inbox: the ordinary row,
     and beside it -- not inside it, a button cannot hold another -- the tick
     that says it is not needed, in a gutter the row leaves for it. -->
  <SwipeRow
    toRight={() => rows.swipeRight(t)}
    toLeft={() => rows.swipeLeft(t)}
    disabled={mail.checked.size > 0}
  >
    <div class="follow-row">
      {@render threadButton(followUp)}
      <!-- A phone has it in the row's menu, on a long press. -->
      {#if !phone.on}
        <IconButton
          icon="close"
          label="Remove from follow-ups"
          size="small"
          class="follow-done"
          onclick={() => void mail.dismissFollowUp(t.id)}
        />
      {/if}
    </div>
  </SwipeRow>
{:else}
  <SwipeRow
    toRight={() => rows.swipeRight(t)}
    toLeft={() => rows.swipeLeft(t)}
    disabled={mail.checked.size > 0}
  >
    {@render threadButton(null)}
  </SwipeRow>
{/if}

<style>
  /* Each row is the shared `.list-row` (app.css's "Lists"); what is here is
     the thread row's own layout inside it. Two lines in the column's usual
     width, who and when over what it is about; one line once the column is
     dragged wide enough to hold all three side by side. Its words start on
     the list's title's left edge, with the dot in the gutter before them. */
  .row {
    display: grid;
    grid-template:
      'who side' auto
      'gist gist' auto
      / minmax(0, 1fr) auto;
    gap: 1px var(--sp-3);
    align-content: center;
    align-items: baseline;
    width: calc(100% - var(--sp-2));
    min-height: 56px;
    margin-inline: var(--sp-1);
    padding: var(--sp-2) var(--sp-3);
    line-height: 20px;
  }
  @container (min-width: 560px) {
    .row {
      /* All of the list's width: the gist runs on to the date at the far
         edge, so a list with nothing open beside it shows as much of each
         message as it has room for, rather than stopping half way across a
         wide window. The names' column grows a little with the list. */
      grid-template: 'who gist side' auto / clamp(168px, 18cqi, 240px) minmax(0, 1fr) auto;
      column-gap: var(--sp-4);
      min-height: 40px;
    }
  }
  /* Picked, one of several: drawn as the open row is, with its tick. */
  .row.checked {
    background: var(--bg-selected);
  }
  .dot,
  .tick {
    position: absolute;
  }
  .dot {
    left: 3px;
    top: calc(50% - 13px);
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }
  @container (min-width: 560px) {
    .dot {
      top: calc(50% - 3px);
    }
  }
  .dot.on {
    background: var(--accent);
  }
  .tick {
    left: 0;
    top: calc(50% - 16px);
    display: grid;
    color: var(--accent);
  }
  .who {
    grid-area: who;
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }
  .from {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-base);
    color: var(--fg);
  }
  /* How many messages: a bare number beside the names, which it counts. */
  .count {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .gist {
    grid-area: gist;
    display: flex;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
    line-height: 18px;
  }
  /* The subject with the start of the message running on after it, on the one
     line. Where there is not room for eight characters of the message, it
     wraps under the clipped line rather than showing as a letter or two. */
  .words {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    column-gap: var(--sp-2);
    min-width: 0;
    height: 18px;
    overflow: hidden;
    font-size: var(--text-sm);
    white-space: nowrap;
  }
  .subject,
  .snippet {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .subject {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 100%;
    color: var(--fg);
  }
  .snippet {
    flex: 1 1 8ch;
    min-width: 8ch;
    color: var(--fg-subtle);
  }
  /* Unread is the dot and the heavier words. */
  .row.unread .from {
    font-weight: 600;
  }
  .row.unread .subject {
    font-weight: 500;
  }
  .side {
    grid-area: side;
    display: flex;
    align-items: center;
    gap: 6px;
    align-self: center;
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--fg-subtle);
  }
  .mark.priority {
    color: var(--fg-muted);
  }
  .mark.starred {
    color: var(--star);
  }
  .acct {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }
  .date {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  /* The category a decision model sorted the thread into: a quiet word -- the
     tab it is filed under already says what kind of mail it is; this says which
     of the person's own names for it. */
  .sorted {
    flex: none;
    max-width: 9rem;
    overflow: hidden;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .sorted.filed {
    display: none;
  }
  @container (min-width: 560px) {
    .sorted.filed {
      display: inline;
    }
  }
  /* Why a follow-up is at the top: a step stronger than a category. */
  .sorted.waiting {
    color: var(--fg-muted);
    font-weight: 500;
  }

  /* A follow-up row and its cross, which is beside the row button and not in
     it. */
  .follow-row {
    position: relative;
  }
  /* Hovering the cross is still hovering the row it belongs to. */
  .follow-row:hover .row:not(.sel):not(.checked) {
    background: var(--bg-hover);
  }
  .follow-row :global(.icon-button.follow-done) {
    position: absolute;
    top: 4px;
    right: var(--sp-2);
  }
  /* Beside a pointer the cross shows in the date's place, so every row's date
     stands on one edge. */
  @media (hover: hover) {
    .follow-row :global(.icon-button.follow-done) {
      opacity: 0;
    }
    .follow-row:hover :global(.icon-button.follow-done),
    .follow-row :global(.icon-button.follow-done:focus-visible) {
      opacity: 1;
    }
    .follow-row:hover .side,
    .follow-row:has(:global(.follow-done:focus-visible)) .side {
      visibility: hidden;
    }
  }
  /* A touch screen on a desktop has nothing to hover, so the cross keeps a
     gutter of its own. */
  @media (hover: none) {
    .row.follow {
      padding-right: calc(var(--sp-3) + 28px);
    }
  }

  /* An invitation row and its answers. Room is left under the row's two
     lines for the three small buttons, which sit in that space rather than
     inside the row button so answering never opens the thread. */
  .invite-row {
    position: relative;
  }
  .row.invite {
    padding-bottom: calc(var(--sp-2) + var(--ctl-sm) + var(--sp-1));
  }
  .invite-row:hover .row:not(.sel):not(.checked) {
    background: var(--bg-hover);
  }
  .invite-actions {
    position: absolute;
    right: calc(var(--sp-1) + var(--sp-3));
    bottom: var(--sp-2);
    display: flex;
    gap: var(--sp-2);
  }
  .invite-act {
    height: var(--ctl-sm);
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
    transition: background var(--fast) var(--ease);
  }
  .invite-act:hover {
    background: color-mix(in oklab, var(--fg) 12%, transparent);
  }

  /* ── On a phone ───────────────────────────────────────────────────── */

  :global([data-phone]) .row.invite {
    padding-bottom: calc(var(--sp-2) + 40px + var(--sp-1));
  }
  :global([data-phone]) .invite-act {
    height: 40px;
    padding: 0 var(--sp-4);
  }

  /* A phone's row is three lines, not the desktop's two squeezed: who and
     when, then the subject, then the start of the message. */
  :global([data-phone]) .words {
    flex-direction: column;
    flex-wrap: nowrap;
    gap: 1px;
    height: auto;
  }
  :global([data-phone]) .subject,
  :global([data-phone]) .snippet {
    flex: none;
    min-width: 0;
  }
  :global([data-phone]) .subject {
    font-size: var(--text-base);
    line-height: 20px;
  }
  :global([data-phone]) .sorted {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .dot {
    top: 15px;
  }
  :global([data-phone]) .tick {
    top: 12px;
  }
</style>

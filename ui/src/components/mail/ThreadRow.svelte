<script lang="ts">
  // One conversation in a list of them: the mailbox's own and a search's draw
  // the same row, and an Inbox's follow-ups and invitations are that row with
  // something beside or under it. What a row does when pressed or swiped is the
  // list's to say (`MailView`), and comes in as `rows`.

  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { accountColor } from '../../lib/ui/avatar'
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
    bandEnd = false,
    unified,
    accountIds,
    rows,
  }: {
    thread: Thread
    /** The section at the top it is drawn in, if any. */
    followUp?: FollowUpKind | null
    /** Drawn as an invitation waiting for an answer. */
    invite?: boolean
    /** The last row of a tinted band, which rounds it off. */
    bandEnd?: boolean
    /** Every account's mail in one list, so a row says whose it is. */
    unified: boolean
    accountIds: AccountId[]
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
{#snippet threadButton(followUp: FollowUpKind | null, invite = false, bandEnd = false)}
  {@const picked = mail.checked.has(t.id)}
  {@const preview = snippetText(t.snippet)}
  {@const sorted = sorting.categoryOf(t)}
  <button
    class="row list-row"
    data-thread={t.id}
    class:sel={mail.selectedThread === t.id}
    class:checked={picked}
    class:unread={t.unreadCount > 0}
    class:follow={followUp !== null}
    class:invite
    class:band={followUp === 'reply' || invite}
    class:band-end={bandEnd}
    aria-current={mail.selectedThread === t.id ? 'true' : undefined}
    aria-pressed={picked ? true : undefined}
    onmousedown={noTextRange}
    onclick={(e) => rows.click(e, t.id)}
    oncontextmenu={(e) => menu.show(e, rows.menu(t))}
  >
    {#if picked}
      <span class="tick" aria-hidden="true"><Icon name="tick" size={13} weight={2.5} /></span>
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
      {#if followUp && t.followUp}
        <span class="sorted waiting" title={WAITING[followUp]}>{followUpPill(t.followUp)}</span>
      {/if}
      {#if sorted}
        <span class="sorted" title="Sorted as {sorted.name}">{sorted.name}</span>
      {/if}
      {#if mail.searchQuery.trim()}
        {@const place = searchPlace(mail.searchPlaces[t.id])}
        {#if place}<span class="sorted place" title="Where this conversation is">{place}</span>{/if}
      {/if}
    </span>
    <span class="side">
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
      <span class="date">
        {#if invite && t.invite}{inviteRowWhen(t.invite)}{:else}{rows.date(t)}{/if}
      </span>
      {#if unified}
        <span
          class="acct"
          style:background={accountColor(t.accountId, accountIds)}
          title={rows.accountLabel(t.accountId)}
          ><span class="sr-only">{rows.accountLabel(t.accountId)}</span></span
        >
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
      {@render threadButton(null, true, bandEnd)}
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
      {@render threadButton(followUp, false, bandEnd)}
      <IconButton
        icon="close"
        label="Not needed — take it off the top"
        size="small"
        class="follow-done"
        onclick={() => void mail.dismissFollowUp(t.id)}
      />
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
  /* Each row is the shared `.list-row` card (app.css's "Lists"); what is
     here is the thread row's own layout inside it. Two lines in the column's
     usual width, who and when over what it is about; one line once the column
     is dragged wide enough to hold all three side by side. */
  .row {
    display: grid;
    grid-template:
      'who side' auto
      'gist gist' auto
      / minmax(0, 1fr) auto;
    gap: 1px var(--sp-3);
    align-items: baseline;
    padding: var(--sp-2) var(--sp-3) var(--sp-2) var(--sp-5);
  }
  @container (min-width: 560px) {
    .row {
      /* All of the list's width: the gist runs on to the date at the far
         edge, so a list with nothing open beside it shows as much of each
         message as it has room for, rather than stopping half way across a
         wide window. The names' column grows a little with the list. */
      grid-template: 'who gist side' auto / clamp(168px, 18cqi, 240px) minmax(0, 1fr) auto;
      column-gap: var(--sp-4);
    }
  }
  /* Picked, one of several: the same tint as the open row, a shade deeper. */
  .row.checked {
    background: color-mix(in oklab, var(--accent) 18%, transparent);
  }
  /* A row in one of the tinted bands: square between neighbours, rounded at
     the bottom of the band, with hover, selection and picking still on top. */
  .row.band {
    border-radius: 0;
    background: var(--section-tint);
  }
  .row.band.band-end {
    border-radius: 0 0 var(--radius-lg) var(--radius-lg);
  }
  .row.band:hover {
    background: var(--bg-hover);
  }
  .row.band.sel {
    background: var(--bg-selected);
  }
  .row.band.checked {
    background: color-mix(in oklab, var(--accent) 18%, transparent);
  }
  .dot,
  .tick {
    position: absolute;
    color: var(--accent);
  }
  .dot {
    left: 7px;
    top: calc(var(--sp-2) + 7px);
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }
  .dot.on {
    background: var(--accent);
  }
  .tick {
    left: 4px;
    top: calc(var(--sp-2) + 4px);
    display: grid;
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
    color: var(--fg-muted);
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
  }
  /* The subject with the start of the message running on after it, on the one
     line, so a short subject shows more and a long one simply hides the rest. */
  .words {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
  }
  .subject {
    color: var(--fg-muted);
  }
  .snippet {
    margin-left: var(--sp-2);
    color: var(--fg-subtle);
  }
  /* Unread is the words at full brightness and a little heavier; read mail
     stays a step back, so the two can be told apart from across the list. */
  .row.unread .from {
    font-weight: 600;
    color: var(--fg);
  }
  .row.unread .subject {
    font-weight: 500;
    color: var(--fg);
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
  .mark.priority,
  .mark.starred {
    color: var(--journal-accent, var(--accent));
  }
  .date {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .row.unread .date {
    color: var(--fg-muted);
  }
  /* Which account, in the unified Inbox: a short bar at the far edge. A dot
     beside the name read as a second way of saying unread. */
  .acct {
    flex: none;
    width: 3px;
    height: 12px;
    border-radius: 2px;
  }
  /* The category a decision model sorted the thread into: a quiet word -- the
     tab it is filed under already says what kind of mail it is; this says which
     of the person's own names for it. */
  .sorted {
    flex: none;
    max-width: 40%;
    overflow: hidden;
    font-size: var(--text-2xs);
    font-weight: 500;
    color: var(--fg-subtle);
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  /* A follow-up's pill: the same quiet word, in the accent, since why it is at
     the top is the one thing on the row worth saying first. */
  .sorted.waiting {
    color: var(--journal-accent, var(--accent));
    font-weight: 600;
  }

  /* A follow-up row and its tick. The row keeps its own card; the tick sits
     in a gutter the row leaves at its right edge, so it covers nothing. */
  .follow-row {
    position: relative;
  }
  .row.follow {
    padding-right: calc(var(--sp-3) + 28px);
  }
  /* Hovering the tick is still hovering the row it belongs to. */
  .follow-row:hover .row:not(.sel):not(.checked) {
    background: var(--bg-hover);
  }

  /* An invitation row and its answers. Room is left under the row's two
     lines for the three small buttons, which sit in that space rather than
     inside the row button so answering never opens the thread. */
  .invite-row {
    position: relative;
  }
  .row.invite {
    padding-bottom: calc(var(--sp-2) + 28px);
  }
  .invite-row:hover .row:not(.sel):not(.checked) {
    background: var(--bg-hover);
  }
  .invite-actions {
    position: absolute;
    right: calc(var(--sp-2) + var(--sp-3));
    bottom: var(--sp-2);
    display: flex;
    gap: 6px;
  }
  .invite-act {
    padding: 2px 9px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--bg-raised);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease),
      border-color var(--fast) var(--ease);
  }
  .invite-act:hover,
  .invite-act:focus-visible {
    border-color: var(--accent);
    color: var(--accent);
    outline: none;
  }
  .follow-row :global(.icon-button.follow-done) {
    position: absolute;
    top: 50%;
    right: calc(var(--sp-2) + 6px);
    translate: 0 -50%;
  }

  /* ── On a phone ───────────────────────────────────────────────────── */

  /* "Not needed" on a follow-up, in a gutter wide enough to hit. */
  :global([data-phone]) .row.follow {
    padding-right: calc(var(--sp-2) + 44px);
  }
  :global([data-phone]) .follow-row :global(.icon-button.follow-done) {
    width: 44px;
    height: 44px;
    right: 0;
  }

  /* A phone's row is three lines, not the desktop's two squeezed: who and
     when, then the subject, then the start of the message, with a category
     or follow-up word wrapping under rather than taking width from them. */
  :global([data-phone]) .gist {
    flex-wrap: wrap;
  }
  :global([data-phone]) .words {
    display: flex;
    flex: 1 1 100%;
    flex-direction: column;
    gap: 1px;
    overflow: visible;
    white-space: normal;
  }
  :global([data-phone]) .subject,
  :global([data-phone]) .snippet {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global([data-phone]) .snippet {
    margin-left: 0;
  }
</style>

<script lang="ts">
  // The list column `MailView` swaps in for a mailbox's threads once the
  // Scheduled row is picked in `MailNav` -- every draft still queued to
  // send later, soonest first (the ordering `scheduled_sends` itself
  // promises, see `mail-api.ts`'s own doc), with the four things there is
  // ever to do to one: edit it, reschedule it, send it now, or cancel it.

  import { formatSenders, scheduledSendLabel } from '../../lib/mail/mail'
  import { mail } from '../../lib/mail/mail.svelte'
  import { sendLaterChoices } from '../../lib/mail/mailwrite'
  import { toLocalInputValue } from '../../lib/format'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { app } from '../../lib/state.svelte'
  import type { AccountId, ScheduledSend } from '../../lib/types'
  import DateTimeField from '../ui/DateTimeField.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'

  /** One account’s Scheduled list, or every account’s (`null`). */
  let { accountId }: { accountId: AccountId | null } = $props()

  const sends = $derived(
    mail.scheduled.filter((s) => accountId === null || s.draft.accountId === accountId),
  )

  /** The row whose reschedule picker is open, or `null`. Component-local,
   *  unlike `mail.wantsSnooze`: nothing but this component ever needs to
   *  know which row's own picker is open. */
  let rescheduling = $state<ScheduledSend | null>(null)
  let customAt = $state('')

  function recipientsOf(s: ScheduledSend): string {
    return formatSenders(s.draft.to, 3) || '(no recipients)'
  }

  function openReschedule(s: ScheduledSend) {
    rescheduling = s
    customAt = toLocalInputValue(new Date(s.sendAt))
  }

  function reschedule(s: ScheduledSend, at: Date) {
    rescheduling = null
    void mail.rescheduleScheduled(s.draft.id, at)
  }

  function rescheduleCustom() {
    if (!rescheduling || !customAt) return
    reschedule(rescheduling, new Date(customAt))
  }

  function more(e: MouseEvent, s: ScheduledSend) {
    if (menu.at) return menu.close()
    menu.show(e, [
      { label: 'Send now', icon: 'arrow-up', run: () => void mail.sendScheduledNow(s.draft.id) },
      {
        label: 'Cancel send',
        icon: 'close',
        danger: true,
        run: () => void mail.cancelScheduled(s.draft.id),
      },
    ])
  }
</script>

{#if sends.length === 0}
  <div class="empty-pull" use:pullToRefresh={{ refresh: () => mail.refreshScheduled() }}>
    <EmptyState lead="Nothing scheduled">
      {#snippet note()}Choose Send later when writing, and the message waits here.{/snippet}
    </EmptyState>
  </div>
{:else}
  <div class="scroll scheduled-rows" use:pullToRefresh={{ refresh: () => mail.refreshScheduled() }}>
    {#if app.vaultOnThisPhone}
      <p class="hint late">This phone sends it when it next runs, so it can be late.</p>
    {/if}
    {#each sends as s (s.draft.id)}
      <div class="row">
        <div class="body">
          <div class="line1">
            <span class="from">{recipientsOf(s)}</span>
            {#if accountId === null}
              <span class="sender">{accounts.account(s.draft.accountId)?.address ?? ''}</span>
            {/if}
          </div>
          <div class="line2">
            <span class="subject">{s.draft.subject || '(no subject)'}</span>
          </div>
          <div class="when">{scheduledSendLabel(s.sendAt)}</div>
          <div class="actions">
            <button
              class="btn btn-sm btn-outline"
              onclick={() => void mail.editScheduled(s.draft.id)}>Edit</button
            >
            <button class="btn btn-sm btn-outline" onclick={() => openReschedule(s)}>
              Reschedule
            </button>
            <IconButton icon="more" label="More" menu onclick={(e: MouseEvent) => more(e, s)} />
          </div>
        </div>
      </div>
    {/each}
  </div>
{/if}

{#if rescheduling}
  {@const s = rescheduling}
  <Sheet
    title="Reschedule"
    label="Reschedule this message"
    onclose={() => (rescheduling = null)}
    onsubmit={rescheduleCustom}
  >
    <div class="choices">
      {#each sendLaterChoices() as choice (choice.key)}
        <button class="btn btn-sm btn-outline" onclick={() => reschedule(s, choice.at)}>
          {choice.label}
        </button>
      {/each}
    </div>
    <div class="custom">
      <DateTimeField bind:value={customAt} label="Send at" />
    </div>
    {#snippet footer()}
      <span class="spacer"></span>
      <button class="btn" onclick={() => (rescheduling = null)}>Cancel</button>
      <button class="btn btn-primary" disabled={!customAt} onclick={rescheduleCustom}>
        Reschedule
      </button>
    {/snippet}
  </Sheet>
{/if}

<style>
  .scheduled-rows {
    flex: 1;
    min-height: 0;
  }
  .late {
    padding: var(--sp-2) var(--sp-4);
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
    grid-template-columns: minmax(0, 1fr);
    gap: 2px;
  }
  .line1,
  .line2 {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    overflow: hidden;
  }
  .from {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg);
  }
  .sender {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .subject {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg);
    font-weight: 500;
  }
  .when {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    margin-top: var(--sp-1);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .custom {
    display: flex;
    margin-top: var(--sp-3);
    padding-top: var(--sp-3);
    border-top: 1px solid var(--border);
  }

  /* ── On a phone ─────────────────────────────────────────────────────
     Lined up with the heading above, in a size to read, with the row's
     actions as buttons a finger can hit rather than small words. */
  :global([data-phone]) .row {
    padding: var(--sp-3) var(--sp-4) var(--sp-1);
  }
  :global([data-phone]) .from,
  :global([data-phone]) .subject {
    font-size: var(--text-base);
  }
  :global([data-phone]) .when {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .actions {
    margin-bottom: var(--sp-2);
  }
  :global([data-phone]) .actions .btn,
  :global([data-phone]) .choices .btn {
    min-height: 44px;
  }
  :global([data-phone]) .scheduled-rows {
    padding-bottom: var(--fab-clear);
  }
</style>

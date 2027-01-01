<script lang="ts">
  // The list column `MailView` shows in place of a mailbox's threads while the
  // Screener row is picked in `MailNav`: one card for each sender waiting for
  // a decision, newest first, with what they sent and what to do about them.
  // A held thread is opened in the ordinary reading pane beside it.

  import { onMount } from 'svelte'
  import { accounts } from '../../lib/accounts/accounts.svelte'
  import { notify } from '../../lib/ui/notify.svelte'
  import { threadListDate } from '../../lib/mail/mail'
  import { mail } from '../../lib/mail/mail.svelte'
  import { screener } from '../../lib/mail/screener.svelte'
  import { isFadedReason, screenerReason, screenerSenderName } from '../../lib/mail/screener'
  import { sorting } from '../../lib/mail/sorting.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { pullToRefresh } from '../../lib/ui/pull-refresh'
  import type { ScreenerWaiting, ThreadId } from '../../lib/types'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import Loading from '../ui/Loading.svelte'
  import MailRemoveAll from './MailRemoveAll.svelte'

  void sorting.load()
  void screener.start()
  onMount(() => {
    if (!screener.view) void screener.refresh()
  })

  const waiting = $derived(screener.waiting)
  const categories = $derived(sorting.sorting?.categories ?? [])

  let listEl = $state<HTMLElement | null>(null)
  /** The sender whose "Block and move their mail to Trash" is asking first:
   *  the Remove all dialog counts what would move and confirms, and the
   *  block follows once it has gone. */
  let removing = $state<ScreenerWaiting | null>(null)
  let focused = $state(0)

  $effect(() => {
    if (waiting.length === 0) {
      if (focused !== 0) focused = 0
    } else if (focused > waiting.length - 1) {
      focused = waiting.length - 1
    }
  })

  function focusAt(index: number) {
    const next = Math.max(0, Math.min(index, waiting.length - 1))
    focused = next
    const cards = listEl?.querySelectorAll<HTMLElement>('.screener-card')
    cards?.[next]?.focus()
  }

  function openThread(id: ThreadId) {
    void mail.openThreadById(id)
  }

  function senderKey(sender: ScreenerWaiting): string {
    return `${sender.account}\n${sender.email}`
  }

  function allowOrKeep(sender: ScreenerWaiting) {
    if (isFadedReason(sender.reason)) void keep(sender)
    else void allow(sender)
  }

  async function act(run: () => Promise<boolean>, done: string) {
    if (!(await run())) return
    notify.success(done, { key: 'mail-screener' })
    focusAt(focused)
  }

  function allow(sender: ScreenerWaiting, categoryId: string | null = null) {
    const who = screenerSenderName(sender)
    const category = categoryId ? categories.find((c) => c.id === categoryId) : null
    void act(
      () => screener.allow(sender, categoryId),
      category
        ? `${who} allowed · new mail goes to ${category.name || 'that category'}`
        : `${who} allowed`,
    )
  }

  function allowOrganisation(sender: ScreenerWaiting) {
    void act(() => screener.allowOrganisation(sender), `Everyone at ${sender.organisation} allowed`)
  }

  function keep(sender: ScreenerWaiting) {
    void act(() => screener.keep(sender), `${screenerSenderName(sender)} kept`)
  }

  function block(sender: ScreenerWaiting) {
    void act(() => screener.block(sender), `${screenerSenderName(sender)} blocked`)
  }

  function blockAndUnsubscribe(sender: ScreenerWaiting) {
    void act(
      () => screener.blockAndUnsubscribe(sender),
      `${screenerSenderName(sender)} blocked · asked to unsubscribe`,
    )
  }

  function allowAsMenu(sender: ScreenerWaiting): MenuItem[] {
    return tidyMenu(
      categories.length > 0
        ? categories.map((category) => ({
            label: category.name || 'Unnamed category',
            icon: 'tag' as const,
            run: () => allow(sender, category.id),
          }))
        : [{ label: 'No categories yet', disabled: true }],
    )
  }

  function blockMenu(sender: ScreenerWaiting): MenuItem[] {
    return tidyMenu([
      { label: 'Block', icon: 'alert', run: () => block(sender) },
      {
        label: 'Block and move their mail to Trash',
        icon: 'trash',
        danger: true,
        run: () => (removing = sender),
      },
      {
        label: 'Block and unsubscribe',
        icon: 'mail-x',
        danger: true,
        run: () => blockAndUnsubscribe(sender),
      },
    ])
  }

  function cardKey(e: KeyboardEvent, sender: ScreenerWaiting, index: number) {
    if (e.metaKey || e.ctrlKey || e.altKey) return
    const key = e.key.toLowerCase()
    if (key === 'arrowdown' || key === 'arrowright') {
      e.preventDefault()
      focusAt(index + 1)
      return
    }
    if (key === 'arrowup' || key === 'arrowleft') {
      e.preventDefault()
      focusAt(index - 1)
      return
    }
    if (key !== 'a' && key !== 'b') return
    if (e.target instanceof HTMLElement && e.target.closest('button, a, input, select, textarea')) {
      return
    }
    e.preventDefault()
    focused = index
    if (key === 'a') allowOrKeep(sender)
    else block(sender)
  }

  function accountLabel(account: ScreenerWaiting['account']): string {
    const found = accounts.account(account)
    return found ? found.displayName || found.address : ''
  }
</script>

{#if !screener.view && screener.loading}
  <Loading centred />
{:else if !screener.view && screener.error}
  <div class="empty-pull" use:pullToRefresh={{ refresh: () => screener.refresh() }}>
    <EmptyState lead="Couldn’t load the Screener.">
      {#snippet note()}{screener.error}{/snippet}
      {#snippet action()}
        <button class="btn btn-outline" onclick={() => void screener.refresh()}>Try again</button>
      {/snippet}
    </EmptyState>
  </div>
{:else if waiting.length === 0}
  <div class="empty-pull" use:pullToRefresh={{ refresh: () => screener.refresh() }}>
    <EmptyState lead="Nobody new is waiting.">
      {#snippet note()}Mail from people you don’t know waits here until you allow them.{/snippet}
    </EmptyState>
  </div>
{:else}
  <p class="hint about">
    People you’ve never written to wait here. Allow them into your Inbox, or block them.
  </p>
  <div
    class="scroll screener-list"
    bind:this={listEl}
    use:pullToRefresh={{ refresh: () => screener.refresh() }}
    role="list"
    aria-label="Waiting senders"
  >
    {#each waiting as sender, index (senderKey(sender))}
      {@const who = screenerSenderName(sender)}
      {@const faded = isFadedReason(sender.reason)}
      {@const busy = screener.isBusy(sender)}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <article
        class="screener-card"
        class:focused={focused === index}
        role="listitem"
        tabindex="0"
        aria-label="{who}, {sender.email}"
        onfocus={() => (focused = index)}
        onkeydown={(e) => cardKey(e, sender, index)}
      >
        <div class="head">
          <div class="who">
            <span class="name">{who}</span>
            {#if who !== sender.email}<span class="address">{sender.email}</span>{/if}
          </div>
          {#if sender.organisation}
            <span class="org" title="Company or organization">
              <Icon name="landmark" size={12} />
              {sender.organisation}
            </span>
          {/if}
        </div>
        {#if accountLabel(sender.account)}
          <span class="account">{accountLabel(sender.account)}</span>
        {/if}
        <p class="reason">{screenerReason(sender.reason)}</p>
        {#if sender.letThrough}
          <p class="let-through">In your Inbox because it looked urgent</p>
        {/if}

        {#if sender.threads.length > 0}
          <ul class="subjects" aria-label="Latest messages from {who}">
            {#each sender.threads.slice(0, 3) as thread (thread.id)}
              <li>
                <button
                  class="subject-link"
                  title={thread.subject || '(no subject)'}
                  onclick={() => openThread(thread.id)}
                >
                  <span class="subject">{thread.subject || '(no subject)'}</span>
                  <span class="subject-date">{threadListDate(thread.date)}</span>
                </button>
              </li>
            {/each}
          </ul>
          {#if sender.count > sender.threads.length}
            <span class="more">+{sender.count - sender.threads.length} more</span>
          {/if}
        {/if}

        <div class="actions">
          {#if faded}
            <button
              class="btn btn-outline btn-sm"
              disabled={busy}
              title="Not asked again for 6 months"
              aria-label="Keep. You won’t be asked again for 6 months"
              onclick={() => keep(sender)}>Keep</button
            >
            <button
              class="btn btn-sm btn-ghost-danger"
              disabled={busy}
              aria-haspopup="menu"
              aria-label="Block"
              data-shortcut="mail:screener-block"
              aria-keyshortcuts="B"
              onclick={(e) => menu.show(e, blockMenu(sender))}>Block ▾</button
            >
          {:else}
            <button
              class="btn btn-outline btn-sm"
              disabled={busy}
              data-shortcut="mail:screener-allow"
              aria-keyshortcuts="A"
              onclick={() => allow(sender)}>Allow</button
            >
            <button
              class="btn btn-sm"
              disabled={busy}
              aria-haspopup="menu"
              aria-label="Allow as a category"
              onclick={(e) => menu.show(e, allowAsMenu(sender))}>Allow as ▾</button
            >
            <button
              class="btn btn-sm btn-ghost-danger"
              disabled={busy}
              aria-haspopup="menu"
              aria-label="Block"
              data-shortcut="mail:screener-block"
              aria-keyshortcuts="B"
              onclick={(e) => menu.show(e, blockMenu(sender))}>Block ▾</button
            >
            {#if sender.organisation}
              <button class="btn btn-sm" disabled={busy} onclick={() => allowOrganisation(sender)}
                >Allow everyone at {sender.organisation}</button
              >
            {/if}
          {/if}
        </div>
      </article>
    {/each}
  </div>
{/if}

{#if removing}
  {@const sender = removing}
  <MailRemoveAll
    senders={[{ account: sender.account, email: sender.email }]}
    ondone={() => block(sender)}
    onclose={() => (removing = null)}
  />
{/if}

<style>
  .about {
    flex: none;
    margin: 0;
    padding: var(--sp-2) var(--sp-4);
  }
  .screener-list {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 0 var(--sp-4) calc(var(--fab-clear) + var(--sp-4));
  }
  /* One sender to a row, told apart by a hairline. */
  .screener-card {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-4) 0;
    min-width: 0;
    outline: none;
  }
  .screener-card + .screener-card {
    border-top: 1px solid var(--border);
  }
  .screener-card:focus-visible,
  .screener-card.focused:focus {
    border-radius: var(--radius-sm);
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-2);
    min-width: 0;
  }
  .who {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--sp-2);
    min-width: 0;
  }
  .name {
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .address {
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .org {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .account {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    overflow-wrap: anywhere;
  }
  .reason {
    font-size: var(--text-sm);
    color: var(--fg-muted);
    line-height: var(--leading-normal);
  }
  .let-through {
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--fg-muted);
  }
  .subjects {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .subject-link {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--sp-3);
    width: 100%;
    padding: var(--sp-1) 0;
    text-align: left;
    color: var(--fg);
    font-size: var(--text-sm);
    min-width: 0;
  }
  .subject-link:hover .subject {
    text-decoration: underline;
  }
  .subject {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    overflow-wrap: anywhere;
  }
  .subject-date {
    flex: none;
    font-size: var(--text-xs);
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
  }
  .more {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1);
    padding-top: var(--sp-1);
  }
  :global([data-phone]) .actions {
    gap: var(--sp-2);
  }
  :global([data-phone]) .actions .btn {
    min-height: 44px;
    padding: 0 var(--sp-3);
  }
  :global([data-phone]) .subject-link {
    min-height: 40px;
  }
</style>

<script lang="ts">
  // The Assistant app's half of the sidebar: the conversations.
  //
  // It held the four panes and the routines, which are in Settings now; what
  // a sidebar beside a conversation is for is the other conversations. The
  // current one is highlighted, and the list is grouped by when each was
  // last spoken in, because "the one from yesterday" is how anybody goes
  // looking for one.
  //
  // The app's four standing pages are under the list, always there: what the
  // routines did, suggestions waiting for an answer, routines, memory. The
  // first two are half of the count on the app bar -- pressing Assistant
  // because of a number has to lead somewhere the number can be cleared.
  // "Select chats", in the ⋯ of the list's first heading and in every row's
  // menu, turns the rows into checkboxes, to delete many at once.
  //
  // "Needs you" is above the list, and only when there is something: the
  // notices router's questions and decisions from any source, the agents it
  // follows among them, answered under Settings → Activity.

  import { onMount, type Snippet } from 'svelte'
  import { threadGroups } from '../../lib/assistant/agent'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { assistant, type Pane } from '../../lib/assistant/assistant.svelte'
  import { jobs } from '../../lib/assistant/jobs.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { offer } from '../../lib/ui/offers'
  import { notices } from '../../lib/notices/notices.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { TopBarAction } from '../../lib/ui/topbar'
  import { panels } from '../../lib/ui/panels.svelte'
  import { details } from '../../lib/phone/phone.svelte'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import { app } from '../../lib/state.svelte'
  import type { ConversationSummary } from '../../lib/types'
  import DeleteChats from './DeleteChats.svelte'
  import PinChat from './PinChat.svelte'
  import RenameConversation from './RenameConversation.svelte'
  import Icon from '../ui/Icon.svelte'
  import SideHead from '../ui/sidebar/SideHead.svelte'
  import SidePick from '../ui/sidebar/SidePick.svelte'
  import SidePickRow from '../ui/sidebar/SidePickRow.svelte'
  import SideRow from '../ui/sidebar/SideRow.svelte'
  import Symbol from '../ui/Symbol.svelte'

  let {
    page = false,
  }: {
    /** Drawn as a phone's page, whose top bar names the picking and ends it. */
    page?: boolean
  } = $props()

  let deleting = $state<{ remove: (threads: ConversationSummary[]) => void } | null>(null)
  let renaming = $state<ConversationSummary | null>(null)
  let pinning = $state<ConversationSummary | null>(null)

  // The "Needs you" count is kept current while the sidebar is on screen:
  // notices are polled, not pushed, so something has to be looking.
  onMount(() => notices.use())
  // Less the questions on screen right now: a card in front of somebody is
  // not something they missed.
  const needsYou = $derived(notices.awayCount)

  // The pinned chats and the one Jatayu writes in now have places of their
  // own above the dates, and are not listed twice.
  const own = $derived(agent.own)
  const groups = $derived(threadGroups(agent.threads.filter((t) => !t.pin && t.id !== own?.id)))
  // ── Picking several ───────────────────────────────────────────────────

  const picked = $derived(agent.checked)
  /** The rows as they are drawn, for a press with Shift. */
  const order = $derived(
    [...(own ? [own] : []), ...agent.pinned, ...groups.flatMap((g) => g.threads)].map((t) => t.id),
  )
  const checkable = $derived(agent.checkable)
  const allPicked = $derived(checkable.length > 0 && checkable.every((id) => agent.isChecked(id)))
  /** What "All" left out, said once it has been pressed. */
  const pickNote = $derived.by(() => {
    if (!allPicked) return null
    const pins = agent.pinned.some((t) => !agent.isChecked(t.id))
    const wing = own !== null && !agent.isChecked(own.id)
    if (pins && wing) return 'Pinned chats and From Jatayu stay unless you select them.'
    if (pins) return 'Pinned chats stay unless you select them.'
    return wing ? 'From Jatayu stays unless you select it.' : null
  })

  /** What is done to them. A pinned one is asked about first. */
  const remove = $derived<TopBarAction>({
    id: 'delete',
    label:
      (picked.length === 1 ? 'Delete chat' : 'Delete chats') +
      (picked.some((t) => t.pin) ? '…' : ''),
    icon: 'trash',
    danger: true,
    shortcut: 'assistant:delete',
    run: () => deleting?.remove(picked),
  })

  // What Delete and # press.
  $effect(() => offer(() => [agent.selecting && picked.length > 0 && remove]))

  function pickAll() {
    if (allPicked) agent.clearChecked()
    else agent.checkAll()
  }

  function toggleSelecting() {
    if (agent.selecting) agent.stopSelecting()
    else agent.startSelecting()
  }

  /** "What it did", unseen: routine runs and background jobs, which are
   *  listed together there. Jobs do not need routines to exist. */
  const didUnseen = $derived(
    (app.supportsRoutines ? assistant.unseen : 0) + (app.supportsJobs ? jobs.unseen : 0),
  )

  /**
   * A conversation chosen from the list. On a phone it is shown over the list
   * (see `details`), at once rather than when it has loaded, so the screen
   * answers the tap; a reply being written into the one on screen is not
   * interrupted by choosing another, as on a desktop, where the row does
   * nothing until it has finished.
   */
  function open(thread: ConversationSummary) {
    if (agent.busy && thread.id !== agent.conversationId) return
    assistant.pane = null
    void agent.openThread(thread.id)
    details.open('assistant')
  }

  /** A fresh conversation, with the caret in its box once it is on screen. */
  function start() {
    assistant.pane = null
    void agent.startThread()
    details.open('assistant')
  }

  /**
   * One of the standing tabs, beside the conversations. It opens in this app
   * and the row stays selected; only from a place that is not the app does it
   * go to Settings (see `setPane`).
   */
  function openPane(pane: Pane) {
    assistant.setPane(pane)
    if (assistant.pane === pane) details.open('assistant')
  }

  function threadMenu(thread: ConversationSummary): MenuItem[] {
    return tidyMenu([
      {
        label: 'Open',
        icon: 'quote',
        disabled: agent.busy,
        run: () => open(thread),
      },
      { label: 'Rename…', icon: 'pencil', run: () => (renaming = thread) },
      {
        label: thread.pin ? 'Change pin…' : 'Pin chat…',
        icon: 'pin',
        run: () => (pinning = thread),
      },
      !!thread.pin && {
        label: 'Unpin',
        icon: 'close',
        run: () => void agent.unpinThread(thread.id),
      },
      {
        label: agent.isChecked(thread.id) ? 'Deselect' : 'Select',
        icon: 'check',
        disabled: !agent.canDelete(thread.id),
        run: () =>
          agent.selecting ? agent.toggleChecked(thread.id) : agent.startSelecting(thread.id),
      },
      SEP,
      {
        label: thread.pin ? 'Delete chat…' : 'Delete chat',
        icon: 'trash',
        danger: true,
        disabled: !agent.canDelete(thread.id),
        run: () => deleting?.remove([thread]),
      },
    ])
  }

  const selectItem = (): MenuItem => ({
    label: agent.selecting ? 'Done selecting' : 'Select chats',
    icon: 'check',
    disabled: agent.threads.length === 0,
    run: toggleSelecting,
  })

  /** What the first heading's ⋯ holds. */
  function listMenu(): MenuItem[] {
    return [
      selectItem(),
      { label: 'Recently deleted', icon: 'trash', run: () => panels.openSettings('trash') },
    ]
  }

  function navMenu(): MenuItem[] {
    return tidyMenu([
      {
        label: 'New chat',
        icon: 'plus',
        hint: 'C',
        disabled: agent.busy,
        run: start,
      },
      selectItem(),
      SEP,
      { label: 'Routines', icon: 'clock', run: () => openPane('routines') },
      { label: 'Memory', icon: 'sparkle', run: () => openPane('memory') },
      {
        label: 'Assistant settings',
        icon: 'settings',
        run: () => panels.openSettings('assistant'),
      },
    ])
  }
</script>

{#snippet pickRow(thread: ConversationSummary, label: string, leading?: Snippet)}
  <SidePickRow
    {label}
    {leading}
    picked={agent.isChecked(thread.id)}
    disabled={!agent.canDelete(thread.id)}
    keys
    title={label}
    ontoggle={(through) => agent.toggleChecked(thread.id, through ? order : undefined)}
    oncontextmenu={(e: MouseEvent) => {
      e.stopPropagation()
      menu.show(e, threadMenu(thread))
    }}
  />
{/snippet}

{#snippet chat(thread: ConversationSummary)}
  {#if agent.selecting}
    {@render pickRow(thread, thread.title || 'Untitled', thread.pin ? emoji : undefined)}
  {:else}
    <SideRow
      label={thread.title || 'Untitled'}
      selected={assistant.pane === null && thread.id === agent.conversationId}
      data-row={thread.id}
      onclick={() => open(thread)}
      oncontextmenu={(e: MouseEvent) => {
        e.stopPropagation()
        menu.show(e, threadMenu(thread))
      }}
      title={thread.title || 'Untitled'}
      leading={thread.pin ? emoji : undefined}
    />
  {/if}
  {#snippet emoji()}
    <span class="side-icon" aria-hidden="true">{thread.pin?.emoji}</span>
  {/snippet}
{/snippet}

{#snippet more()}
  {#if !agent.selecting}
    <button
      class="side-add"
      aria-label="More for your chats"
      aria-haspopup="menu"
      onclick={(e) => (menu.at ? menu.close() : menu.show(e, listMenu()))}
    >
      <Icon name="more" size={15} />
    </button>
  {/if}
{/snippet}

<nav
  class="scroll side-nav"
  data-key-list
  oncontextmenu={(e: MouseEvent) => menu.show(e, navMenu())}
>
  <SideRow
    label="New chat"
    icon="plus"
    class="new"
    onclick={start}
    disabled={agent.busy || !agent.ready}
  />

  {#if agent.selecting}
    {#if !page}
      <SideHead label="Select chats">
        <button class="side-pick" title="Done selecting" onclick={toggleSelecting}>Done</button>
      </SideHead>
    {/if}
    <SidePick
      label="Selected chats"
      count={picked.length}
      all={allPicked}
      some={picked.length > 0}
      disabled={checkable.length === 0}
      keys
      note={pickNote}
      onall={pickAll}
      actions={[remove]}
    />
  {/if}

  {#if own && agent.selecting}
    {@render pickRow(own, 'From Jatayu', wing)}
    {#snippet wing()}
      <span class="side-icon"><Symbol name="wing" size={17} /></span>
    {/snippet}
  {:else if own}
    <SideRow
      label="From Jatayu"
      icon="wing"
      selected={assistant.pane === null && own.id === agent.conversationId}
      data-row={own.id}
      onclick={() => open(own)}
      oncontextmenu={(e: MouseEvent) => {
        e.stopPropagation()
        menu.show(e, threadMenu(own))
      }}
      title={own.title || 'From Jatayu'}
    >
      {#if agent.ownFresh}
        <span class="fresh" aria-hidden="true"></span>
        <span class="sr-only">, something new</span>
      {/if}
    </SideRow>
  {/if}

  {#if needsYou > 0}
    <!-- Not a pane of this app: its panes are the four at the foot. It opens
         Settings at the notices that need an answer. -->
    <SideRow
      label="Needs you"
      icon="bell"
      count={needsYou}
      strong
      onclick={() => panels.openSettings('activity', 'needs')}
    />
  {/if}

  {#if agent.pinned.length > 0}
    <SideHead label="Pinned">{@render more()}</SideHead>
    {#each agent.pinned as thread (thread.id)}
      {@render chat(thread)}
    {/each}
  {/if}

  {#each groups as group, i (group.label)}
    <SideHead label={group.label}>
      {#if i === 0 && agent.pinned.length === 0}{@render more()}{/if}
    </SideHead>
    {#each group.threads as thread (thread.id)}
      {@render chat(thread)}
    {/each}
  {/each}
  {#if agent.threads.length === 0}
    <p class="hint">Your chats are kept here.</p>
  {/if}
</nav>

<!-- The app's standing pages, always in the same place. The first two count
     what nobody has looked at yet: with "Needs you" they are the app bar's
     number broken down, and looking is what clears them. -->
<footer class="foot">
  <SideRow
    label="What Jatayu did"
    icon="inbox"
    size={16}
    selected={assistant.pane === 'runs'}
    current={assistant.pane === 'runs'}
    count={didUnseen || null}
    onclick={() => openPane('runs')}
  />
  {#if app.supportsProposals}
    <SideRow
      label="Suggestions"
      icon="tick"
      size={16}
      selected={assistant.pane === 'proposals'}
      current={assistant.pane === 'proposals'}
      count={proposals.unseen || null}
      onclick={() => openPane('proposals')}
    />
  {/if}
  <SideRow
    label="Routines"
    icon="clock"
    size={16}
    selected={assistant.pane === 'routines'}
    onclick={() => openPane('routines')}
  />
  <SideRow
    label="Memory"
    icon="sparkle"
    size={16}
    selected={assistant.pane === 'memory'}
    onclick={() => openPane('memory')}
  />
</footer>

{#if renaming}
  <RenameConversation thread={renaming} onclose={() => (renaming = null)} />
{/if}

{#if pinning}
  <PinChat thread={pinning} onclose={() => (pinning = null)} />
{/if}

<DeleteChats bind:this={deleting} />

<style>
  /* The headings, rows, counts and selection are the shared sidebar's --
     see app.css's "Sidebars". What is the assistant's own: the New row, and
     the foot under the list. */

  /* New conversation: the one row here that makes something rather than
     going somewhere, so it is drawn in full ink rather than the rows'
     muted grey. */
  .side-nav :global(.side-row.new) {
    color: var(--fg);
    font-weight: 500;
  }
  /* Not while a reply is still coming in, or before there is a model to
     talk to -- and no hover then, which would say it could be pressed. */
  .side-nav :global(.side-row.new:disabled) {
    opacity: 0.5;
    background: none;
  }

  /* Jatayu wrote there since it was last looked at. */
  .fresh {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }

  .hint {
    padding: var(--sp-4) var(--sp-3);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }

  /* Under the list rather than in it, and quieter than it: the way into
     Settings, not one of the conversations. Inset by the same amount as the
     list above, so its row lines up with theirs. */
  .foot {
    flex: none;
    padding: var(--sp-2) var(--sp-3);
    border-top: 1px solid var(--border);
  }

  :global([data-phone]) .foot {
    padding-bottom: calc(var(--sp-2) + var(--bar-clear));
  }

  .foot :global(.side-row) {
    color: var(--fg-subtle);
    font-size: var(--text-sm);
  }
</style>

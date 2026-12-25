<script lang="ts">
  // The chats kept at hand, as round buttons at the start of the Assistant's
  // header: the everyday ones, the one Jatayu writes in, and each pinned one as
  // its emoji. The title beside them names the one that is open.
  //
  // Nothing at all until there is something besides the everyday chats to
  // switch to. A phone lists the same under its title (`AssistantView`).

  import { agent } from '../../lib/assistant/agent.svelte'
  import { assistant } from '../../lib/assistant/assistant.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { ConversationSummary } from '../../lib/types'
  import ConfirmDialog from '../ui/ConfirmDialog.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import PinChat from './PinChat.svelte'

  let {
    onselect,
  }: {
    /** A chat was chosen: whatever stands in its place is put away. */
    onselect: () => void
  } = $props()

  let changing = $state<ConversationSummary | null>(null)
  let pendingDelete = $state<ConversationSummary | null>(null)

  const own = $derived(agent.own)
  const shown = $derived(agent.pinned.length > 0 || own !== null)
  /** Over a standing tab no chat is on screen, so none is drawn open. */
  const openId = $derived(assistant.pane === null ? agent.conversationId : null)
  const regular = $derived(assistant.pane === null && agent.onRegular)

  function choose(thread: ConversationSummary) {
    onselect()
    if (thread.id !== agent.conversationId) void agent.openThread(thread.id)
  }

  function pinMenu(thread: ConversationSummary): MenuItem[] {
    return tidyMenu([
      { label: 'Rename or change emoji…', icon: 'pencil', run: () => (changing = thread) },
      { label: 'Unpin', icon: 'close', run: () => void agent.unpinThread(thread.id) },
      SEP,
      {
        label: 'Delete chat…',
        icon: 'trash',
        danger: true,
        disabled: agent.busy && thread.id === agent.conversationId,
        run: () => (pendingDelete = thread),
      },
    ])
  }

  function remove() {
    const thread = pendingDelete
    pendingDelete = null
    if (thread) void agent.deleteThread(thread.id)
  }
</script>

{#if shown}
  <div class="pins" role="group" aria-label="Chats kept at hand">
    <IconButton
      icon="chat"
      label="Recent"
      size="large"
      on={regular}
      disabled={agent.busy && !regular}
      onclick={() => {
        onselect()
        void agent.openRegular()
      }}
    />
    {#if own}
      <span class="own">
        <IconButton
          icon="wing"
          label={agent.ownFresh ? 'From Jatayu, something new' : 'From Jatayu'}
          size="large"
          on={own.id === openId}
          disabled={agent.busy && own.id !== openId}
          onclick={() => choose(own)}
        />
        {#if agent.ownFresh}<span class="fresh" aria-hidden="true"></span>{/if}
      </span>
    {/if}
    {#each agent.pinned as thread (thread.id)}
      <button
        type="button"
        class="pin"
        aria-label={thread.title || 'Untitled'}
        aria-pressed={thread.id === openId}
        disabled={agent.busy && thread.id !== openId}
        onclick={() => choose(thread)}
        oncontextmenu={(e) => menu.show(e, pinMenu(thread))}
      >
        {thread.pin?.emoji}
      </button>
    {/each}
  </div>
  <span class="line" aria-hidden="true"></span>
{/if}

{#if changing}
  <PinChat thread={changing} onclose={() => (changing = null)} />
{/if}

{#if pendingDelete}
  <ConfirmDialog
    title="Delete this chat?"
    detail={'“' +
      (pendingDelete.title || 'Untitled') +
      '” will be removed. Notes and tasks made in it stay. A chat waits in Recently deleted. The record of a routine or background run doesn’t.'}
    confirmLabel="Delete chat"
    onconfirm={remove}
    oncancel={() => (pendingDelete = null)}
  />
{/if}

<style>
  /* One line that scrolls, so that many pins never push the header's own
     buttons off. The padding, taken back by the margin, keeps a focus ring
     from being cut off by the scrolling box. */
  .pins {
    display: flex;
    flex: 0 1 auto;
    align-items: center;
    gap: var(--sp-1);
    min-width: 0;
    margin: -4px;
    padding: 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .pins::-webkit-scrollbar {
    display: none;
  }
  /* The shape of a large `IconButton`, with an emoji where its icon is. */
  .pin {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    font-size: var(--text-lg);
    line-height: 1;
  }
  .pin:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .pin[aria-pressed='true'] {
    background: var(--bg-active);
  }
  .pin:disabled {
    opacity: 0.35;
    cursor: default;
  }
  /* Between them and the name of the open one, whose bird would otherwise pass
     for one more of them. */
  .line {
    flex: none;
    width: 1px;
    height: 20px;
    margin-inline: var(--sp-1);
    background: var(--border);
  }
  .own {
    position: relative;
    display: flex;
    flex: none;
  }
  .fresh {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    pointer-events: none;
  }
  /* A tablet: a finger's size, though the header is a desktop's. */
  :global([data-phone]) .pin {
    width: 40px;
    height: 40px;
  }
</style>

<script lang="ts">
  // The Assistant app: the conversation, and nothing else.
  //
  // It was four panes -- what it did, its routines, its memory, what it was
  // waiting on -- and the one thing nobody could do here was talk to it. That
  // happened in the rail, a 380px column that started a fresh thread every
  // session, so the app called Assistant was where the assistant was
  // configured and the assistant itself was somewhere else. The four panes
  // are tabs of Settings now (see `AssistantPanes.svelte`), and this is the
  // place to sit down and talk: one long conversation, the whole window, that
  // carries on from wherever it was left until somebody presses New.
  //
  // It is the same thread the rail shows in every other app -- one store,
  // `agent.svelte.ts` -- so a conversation started here can be carried into
  // the todo app and continued there, and the rail is not drawn while this is
  // open, because it would be this page again, narrower.

  import { onMount, untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { models } from '../../lib/models/models.svelte'
  import { assistant, PANE_LABELS, PANES, type Pane } from '../../lib/assistant/assistant.svelte'
  import { lookOf } from '../../lib/assistant/companion'
  import { splitDigest } from '../../lib/assistant/dream'
  import { panels } from '../../lib/ui/panels.svelte'
  import { closesOnBack, details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import { sidebar } from '../../lib/shell/sidebar.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { ConversationSummary } from '../../lib/types'
  import AssistantCompanion from './AssistantCompanion.svelte'
  import AssistantNav from './AssistantNav.svelte'
  import AssistantPanes from './AssistantPanes.svelte'
  import ChatPins from './ChatPins.svelte'
  import ChatThread from './ChatThread.svelte'
  import DeleteChats from './DeleteChats.svelte'
  import PinChat from './PinChat.svelte'
  import RenameConversation from './RenameConversation.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import SubTabs from '../ui/SubTabs.svelte'
  import { jobs } from '../../lib/assistant/jobs.svelte'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import { app } from '../../lib/state.svelte'

  // Each time the page appears: the settings may have changed in the
  // meantime, and the thread list has moved if the rail was used elsewhere.
  // It does not change which conversation is open.
  void agent.load()

  // Young Jatayu is a small face before the chat's title once something has
  // been said; over an empty chat it is in the greeting (`ChatThread`). The
  // header is a row of its own, so the words scroll under a solid edge.
  const bird = $derived(agent.settings === null || lookOf(agent.settings.companion) !== null)

  // ── On a phone ──────────────────────────────────────────────────────
  //
  // There is room for the list of conversations or for one of them, not both
  // (see `details` in `lib/phone/phone.svelte.ts`). The app opens on a
  // conversation -- the one on screen last, else the latest, else a new one
  // (`agent.load`) -- because opening the assistant is wanting to talk to it;
  // back goes to the list, with what happened while you were away at the top
  // of it (the thing the number on the bar of apps counts), to pick another.
  // The bird is a small face in the header's row rather than a figure over
  // the thread: the thread is what the screen is for.
  //
  // Every time the app is opened, not only the first: coming back to the
  // Assistant is coming back to the conversation, wherever back had left it.
  if (phone.on) details.open('assistant')

  /** The list, rather than a conversation. */
  const listing = $derived(phone.on && !details.isOpen('assistant'))
  /**
   * One of the standing tabs (what it did, routines, memory, waiting for you)
   * is open in place of the conversation. They are tabs of Settings too; from
   * the sidebar here they open in this app, so the app and its row stay
   * selected and the way back is one press.
   */
  const pane = $derived(listing ? null : assistant.pane)
  /** In the title row: not over an empty chat, which has the bird itself. */
  const marked = $derived(bird && !listing && pane === null && agent.turns.length > 0)
  /** The strip of tabs is for when the sidebar, which lists them, is folded. */
  const strip = $derived(!phone.on && sidebar.folded('assistant'))
  /** No model to run on: the fix is under Models, not the Assistant's page. */
  const noModel = $derived(!models.usable('medium'))

  /** The tabs this vault can fill, as Settings offers them. */
  const paneTabs = $derived(
    PANES.filter(
      (p) =>
        (p !== 'proposals' || app.supportsProposals) && (p !== 'routines' || app.supportsRoutines),
    ).map((id) => ({
      id,
      label: PANE_LABELS[id],
      count:
        id === 'runs'
          ? (app.supportsRoutines ? assistant.unseen : 0) + (app.supportsJobs ? jobs.unseen : 0)
          : id === 'proposals'
            ? proposals.unseen
            : 0,
    })),
  )

  // Back at the phone's list, the tab is done with.
  $effect(() => {
    if (listing) untrack(() => (assistant.pane = null))
  })

  // A conversation chosen somewhere that is not this page -- "See what it
  // did" on a job, a file's "Ask about this", a new thread from the command
  // bar -- has to be what is on screen when this page appears, not the list
  // with that conversation highlighted in it. The first thread this page
  // finds is not news: it is whichever one was open last.
  let known: string | null = null
  $effect(() => {
    const id = agent.conversationId
    untrack(() => {
      if (phone.on && id !== null && known !== null && id !== known) details.open('assistant')
      // Another conversation put on screen (from a job, a file, the sidebar)
      // replaces the tab rather than hiding behind it.
      if (known !== null && id !== known) assistant.pane = null
      known = id
    })
  })

  // The thread's own title once the list has it, which is not until the
  // first turn has finished; until then, what was asked -- the same words the
  // title will be made of -- rather than a placeholder that changes under
  // the person a few seconds later. A routine's transcript is not in the
  // list at all (runs are left out of it), and is called after its routine.
  const title = $derived.by(() => {
    const saved = agent.current?.title.trim()
    if (saved) return saved
    const run = assistant.runs.find((r) => r.conversationId === agent.conversationId)
    if (run) return run.routineName
    const first = agent.turns.find((t) => t.role === 'user')
    const asked = first ? splitDigest(first.text).text.trim() : ''
    return asked ? asked.split(/\s+/).slice(0, 8).join(' ') : 'New chat'
  })

  /** Asked for by the title's own button, or a phone's menu. */
  let renaming = $state(false)

  // ── Chats kept at hand ──────────────────────────────────────────────

  /** The chat being pinned, or whose pin is being changed, as it was when
   *  that was asked for. */
  let pinning = $state<Pick<ConversationSummary, 'id' | 'title' | 'pin'> | null>(null)

  /** A routine's or a job's record: something was said, and it is not one of
   *  the chats, so there is nothing to pin. */
  const transcript = $derived(
    (!agent.current && agent.turns.length > 0) ||
      assistant.runs.some((r) => r.conversationId === agent.conversationId),
  )
  /** What "Pin chat" is about, a chat nothing has been said in among them. */
  const pinnable = $derived<Pick<ConversationSummary, 'id' | 'title' | 'pin'> | null>(
    agent.ready && !transcript && agent.conversationId !== null
      ? (agent.current ?? { id: agent.conversationId, title: '' })
      : null,
  )
  const pinLabel = $derived(pinnable?.pin ? 'Change pin' : 'Pin chat')

  // The side panel in the other apps shows the same chat, and what is asked
  // there belongs in an everyday one.
  onMount(() => {
    agent.left = false
    return () => {
      agent.leave()
      // What was being picked in the list is done with too.
      agent.stopSelecting()
    }
  })

  // ── Deleting ────────────────────────────────────────────────────────

  let deleting = $state<{ remove: (threads: ConversationSummary[]) => void } | null>(null)

  /** What the ⋯ over a chat holds. Pinning, New and the settings have buttons
   *  of their own beside it. */
  function chatMenu(): MenuItem[] {
    const chat = agent.current
    if (!chat) return []
    return tidyMenu([
      { label: 'Rename chat…', icon: 'pencil', run: () => (renaming = true) },
      !!chat.pin && {
        label: 'Unpin',
        icon: 'close',
        run: () => void agent.unpinThread(chat.id),
      },
      SEP,
      {
        label: chat.pin ? 'Delete chat…' : 'Delete chat',
        icon: 'trash',
        danger: true,
        disabled: !agent.canDelete(chat.id),
        run: () => deleting?.remove([chat]),
      },
    ])
  }

  // A phone's back stops the picking before it leaves the list, and opening a
  // chat ends it.
  closesOnBack(
    () => listing && agent.selecting,
    () => agent.stopSelecting(),
  )
  $effect(() => {
    if (phone.on && !listing) untrack(() => agent.stopSelecting())
  })

  /** A phone's switcher, under the chat's name: the buttons a desktop has. */
  const chatViews = (): MenuItem[] => {
    const row = (thread: ConversationSummary, label: string): MenuItem => ({
      label,
      checked: thread.id === agent.conversationId,
      disabled: (agent.busy && thread.id !== agent.conversationId) || undefined,
      run: () => void agent.openThread(thread.id),
    })
    const own = agent.own
    return [
      {
        label: 'Recent',
        checked: agent.onRegular,
        disabled: (agent.busy && !agent.onRegular) || undefined,
        run: () => void agent.openRegular(),
      },
      ...(own ? [row(own, agent.ownFresh ? 'From Jatayu, something new' : 'From Jatayu')] : []),
      ...agent.pinned.map((t) => row(t, `${t.pin?.emoji} ${t.title || 'Untitled'}`)),
    ]
  }

  // ── A phone's top bar ────────────────────────────────────────────────
  //
  // The list of conversations, one of them, or one of the standing tabs: each
  // is the bar's title, with the way back to what it is over.

  /** The standing tabs, which the title opens on a phone in place of a strip. */
  const paneViews = (): MenuItem[] =>
    paneTabs.map((t) => ({
      label: t.label,
      checked: t.id === pane,
      hint: t.count ? String(t.count) : undefined,
      run: () => (assistant.pane = t.id),
    }))

  const settings = {
    id: 'settings',
    label: 'Assistant settings',
    icon: 'settings',
    run: () => panels.openSettings('assistant'),
  } as const

  inTopBar(() => {
    if (listing) {
      if (agent.selecting) {
        return {
          title: 'Select chats',
          back: { label: 'Chats', run: () => agent.stopSelecting() },
        }
      }
      return {
        title: agent.displayName,
        actions: [
          agent.threads.length > 0 && {
            id: 'select',
            label: 'Select chats',
            icon: 'check',
            tucked: true,
            run: () => agent.startSelecting(),
          },
          settings,
        ],
      }
    }
    const back = {
      label: 'Chats',
      run: () => {
        assistant.pane = null
        details.close('assistant')
      },
    }
    if (pane) return { back, title: PANE_LABELS[pane], views: paneViews, actions: [settings] }
    return {
      back,
      title,
      mark: agent.current?.pin?.emoji ?? (marked ? face : undefined),
      views: agent.pinned.length > 0 || agent.own ? chatViews : undefined,
      actions: [
        agent.ready && {
          id: 'new',
          label: 'New chat',
          icon: 'plus',
          disabled: agent.busy || agent.turns.length === 0,
          run: () => void agent.startThread(),
        },
        agent.current && {
          id: 'rename',
          label: 'Rename chat…',
          icon: 'pencil',
          // Beside + a pencil read as a second "new", and three icons cut
          // the chat's name short.
          tucked: true,
          run: () => (renaming = true),
        },
        pinnable && {
          id: 'pin',
          label: `${pinLabel}…`,
          icon: 'pin',
          tucked: true,
          run: () => (pinning = pinnable),
        },
        !!pinnable?.pin && {
          id: 'unpin',
          label: 'Unpin',
          icon: 'close',
          tucked: true,
          run: () => void agent.unpinThread(pinnable.id),
        },
        { ...settings, tucked: true },
        agent.current && {
          id: 'delete',
          label: agent.current.pin ? 'Delete chat…' : 'Delete chat',
          icon: 'trash',
          danger: true,
          tucked: true,
          disabled: !agent.canDelete(agent.current.id),
          run: () => agent.current && deleting?.remove([agent.current]),
        },
      ],
    }
  })
</script>

{#snippet face()}<AssistantCompanion width={44} height={38} />{/snippet}

<main class="main" class:listing class:column-page={pane !== null}>
  <!-- A phone has this in its top bar: `inTopBar`, above. -->
  {#if !phone.on}
    <header class="head">
      <div class="side left">
        {#if !listing}
          <ChatPins onselect={() => (assistant.pane = null)} />
        {/if}
        {#if marked}
          <span class="mark" title={agent.displayName}>
            <AssistantCompanion width={28} height={24} />
          </span>
        {/if}
        <div class="pane-titles">
          <h1 class="pane-title" title={listing ? undefined : pane ? PANE_LABELS[pane] : title}>
            {#if listing}
              {agent.displayName}
            {:else if pane}
              {PANE_LABELS[pane]}
            {:else if agent.current}
              <button class="rename" title="Rename chat" onclick={() => (renaming = true)}>
                <span>{title}</span>
                <Icon name="pencil" size={13} />
              </button>
            {:else}
              {title}
            {/if}
          </h1>
        </div>
      </div>
      <div class="side">
        {#if pane !== null}
          <button class="btn btn-sm back" onclick={() => (assistant.pane = null)}>
            Back to chat
          </button>
        {/if}
        {#if agent.ready && !listing && pane === null}
          <IconButton
            icon="plus"
            label="New chat"
            size="large"
            shortcut="app:new"
            onclick={() => void agent.startThread()}
            disabled={agent.busy || agent.turns.length === 0}
          />
          {#if pinnable}
            <IconButton
              icon="pin"
              label={pinLabel}
              size="large"
              onclick={() => (pinning = pinnable)}
            />
          {/if}
        {/if}
        <IconButton
          icon="settings"
          label="Assistant settings"
          size="large"
          onclick={() => panels.openSettings('assistant')}
        />
        {#if agent.ready && !listing && pane === null && agent.current}
          <IconButton
            icon="more"
            label="More for this chat"
            size="large"
            menu
            onclick={(e: MouseEvent) => menu.show(e, chatMenu())}
          />
        {/if}
      </div>
    </header>
  {/if}

  {#if listing}
    <!-- The conversations, as the sidebar's drawer lists them: one list, in
         two places, so a row means the same in both. -->
    <div class="list">
      <AssistantNav page />
    </div>
  {:else if pane !== null}
    <!-- The same tabs Settings holds, drawn here beside the conversations. -->
    <div class="tab scroll">
      <div class="page-column narrow">
        {#if strip}
          <SubTabs
            tabs={paneTabs}
            bind:value={() => pane, (v: Pane) => (assistant.pane = v)}
            label="Assistant sections"
          />
        {/if}
        <AssistantPanes {pane} />
      </div>
    </div>
  {:else if agent.settings === null}
    <!-- The settings have not come back yet. Nothing rather than the "not set
         up" screen, which would flash past on every visit to a configured
         assistant. -->
    <div class="wait"></div>
  {:else if !agent.ready}
    <!-- Supported but not set up. The one thing this state must do is say
         what is missing and where to fix it, rather than presenting a box
         that fails on the first message. -->
    <div class="wait">
      <!-- No mark under a bird: the bird, asleep, is the picture. -->
      {#if bird}<AssistantCompanion width={76} height={64} />{/if}
      <EmptyState
        lead={noModel ? `Set up ${agent.displayName}` : 'Assistant is off'}
        symbol={bird ? null : 'wing'}
      >
        {#snippet note()}
          {#if noModel}
            Choose an AI provider and add its API key.
            {#if app.can('localModels')}
              Or run one on {app.vaultPlace} with Ollama or LM Studio, so no AI company sees what you
              write.
            {/if}
          {:else}
            Turn it on to ask {agent.displayName} about anything you keep here.
          {/if}
        {/snippet}
        {#snippet action()}
          <button
            class="btn btn-primary"
            onclick={() => panels.openSettings(noModel ? 'models' : 'assistant')}
          >
            {noModel ? 'Set up' : 'Open Settings'}
          </button>
        {/snippet}
      </EmptyState>
    </div>
  {:else}
    <ChatThread variant="page" />
  {/if}
</main>

{#if renaming && agent.current}
  <RenameConversation thread={agent.current} onclose={() => (renaming = false)} />
{/if}

{#if pinning}
  <PinChat thread={pinning} onclose={() => (pinning = null)} />
{/if}

<DeleteChats bind:this={deleting} />

<style>
  /* No background of its own: the raised surface every app sits on is
     App.svelte's. */
  .main {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    height: var(--header-h);
    flex: none;
    padding: 0 var(--sp-4);
  }
  /* Over one of the standing tabs, the title and the column share an edge. */
  .column-page .head {
    padding-inline: var(--page-pad);
  }
  .side {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  .side:not(.left) {
    flex: none;
  }
  .side.left {
    flex: 1;
  }
  /* The pins give way, by scrolling, before the chat's name is lost. */
  .side.left .pane-titles {
    min-width: 8rem;
  }
  .mark {
    display: flex;
    flex: none;
  }
  .rename {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    max-width: 100%;
    text-align: left;
  }
  .rename span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rename :global(svg) {
    flex: none;
    color: var(--fg-subtle);
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .rename:hover :global(svg),
  .rename:focus-visible :global(svg) {
    opacity: 1;
  }

  .tab {
    flex: 1;
    min-height: 0;
  }
  .tab .page-column {
    padding-top: var(--sp-4);
  }

  .wait {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 0;
  }
  /* Under the sleeping bird, not centred in a height of its own. */
  .wait :global(.empty.centred) {
    flex: none;
    padding-top: var(--sp-4);
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The header is in the top bar: see `inTopBar`. */
  .list {
    --side-ground: var(--surface);
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
</style>

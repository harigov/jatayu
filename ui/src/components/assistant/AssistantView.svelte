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

  import { untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { models } from '../../lib/models/models.svelte'
  import { assistant, PANE_LABELS, PANES, type Pane } from '../../lib/assistant/assistant.svelte'
  import { lookOf } from '../../lib/assistant/companion'
  import { splitDigest } from '../../lib/assistant/dream'
  import { panels } from '../../lib/ui/panels.svelte'
  import { details, phone } from '../../lib/phone/phone.svelte'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import type { MenuItem } from '../../lib/ui/menu'
  import AssistantCompanion from './AssistantCompanion.svelte'
  import AssistantNav from './AssistantNav.svelte'
  import AssistantPanes from './AssistantPanes.svelte'
  import ChatThread from './ChatThread.svelte'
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

  // The bird floats over the top of the conversation, centred on a pill with
  // its name, the way it does in the rail -- see `ChatPanel` -- with the
  // conversation's title to its left and the buttons to its right. Floating
  // while the settings load, because a bird is the default.
  const bird = $derived(agent.settings === null || lookOf(agent.settings.companion) !== null)
  /** How far down the conversation starts: below the bird and its name. */
  const STAGE_H = 116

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
  /** The bird floats over the thread; on a phone it sits in the header's row. */
  const floats = $derived(bird && !phone.on && pane === null)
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

  // ── A phone's top bar ────────────────────────────────────────────────
  //
  // The list of conversations, one of them, or one of the standing tabs: each
  // is the bar's title, with the way back to what it is over. The bird that
  // floats over the thread on a desktop is a small face before the title.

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
    if (listing) return { title: agent.displayName, actions: [settings] }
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
      mark: bird ? face : undefined,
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
          run: () => (renaming = true),
        },
        settings,
      ],
    }
  })
</script>

{#snippet face()}<AssistantCompanion width={44} height={38} />{/snippet}

{#snippet sparkle()}<Icon name="sparkle" size={34} weight={1.4} />{/snippet}

<main
  class="main"
  class:floating={floats}
  class:listing
  style="--thread-top: {floats ? STAGE_H : 0}px"
>
  <!-- A phone has this in its top bar: `inTopBar`, above. -->
  {#if !phone.on}
    <header class="head">
      <div class="side left">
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
      {#if bird && pane === null}
        <div class="stage">
          <AssistantCompanion width={104} height={88} />
          <span class="pill">{agent.displayName}</span>
        </div>
      {/if}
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
        {/if}
        <IconButton
          icon="settings"
          label="Assistant settings"
          size="large"
          onclick={() => panels.openSettings('assistant')}
        />
      </div>
    </header>
  {/if}

  {#if listing}
    <!-- The conversations, as the sidebar's drawer lists them: one list, in
         two places, so a row means the same in both. -->
    <div class="list">
      <AssistantNav />
    </div>
  {:else if pane !== null}
    <!-- The same tabs Settings holds, drawn here beside the conversations. -->
    <div class="tab scroll">
      <div class="tab-body">
        {#if !phone.on}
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
      <!-- No sparkle under a bird: the bird, asleep, is the picture. -->
      <EmptyState
        lead={noModel ? `Set up ${agent.displayName}` : 'Assistant is off'}
        icon={bird ? undefined : sparkle}
      >
        {#snippet note()}
          {#if noModel}
            Choose an AI provider and add its API key. Or run one on this computer with Ollama or LM
            Studio, so no AI company sees what you write.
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

<style>
  /* No background of its own: the raised surface every app sits on is
     App.svelte's, and the floating header's fade below is drawn in it. */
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
    padding: 0 var(--sp-3) 0 var(--sp-5);
    border-bottom: 1px solid var(--border);
  }
  .side {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
  }
  .side.left {
    flex: 1;
  }

  /* Over the conversation: solid in the page's colour, so a reply scrolled
     up goes under it without showing through, with a short fade at its foot.
     Clicks fall through to the thread; only the title, the buttons and the
     bird take them. */
  .main.floating .head {
    position: absolute;
    inset: 0 0 auto;
    z-index: 3;
    align-items: flex-start;
    height: calc(var(--thread-top) + var(--sp-4));
    border-bottom: 0;
    background: linear-gradient(var(--stage) calc(100% - 12px), transparent);
    pointer-events: none;
  }
  /* Not scoped: the buttons are `IconButton`'s, so this component's own class
     is not on them. */
  .main.floating .head > :global(*) {
    pointer-events: auto;
  }
  .main.floating .side {
    height: var(--header-h);
  }
  /* The title keeps to its half, clear of the bird. */
  .main.floating .side.left {
    flex: 0 1 auto;
    max-width: calc(50% - 90px);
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
  .stage {
    position: absolute;
    top: 2px;
    left: 50%;
    display: flex;
    flex-direction: column;
    align-items: center;
    transform: translateX(-50%);
  }
  /* The name is tucked up under the bird's feet, and behind it, so a laptop
     or a raised wing comes out in front of it. */
  .stage :global(.companion) {
    position: relative;
    z-index: 1;
  }
  .pill {
    position: relative;
    max-width: 220px;
    margin-top: -4px;
    overflow: hidden;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .tab {
    flex: 1;
    min-height: 0;
    padding: var(--sp-6) var(--sp-8) 0;
  }
  .tab-body {
    display: grid;
    align-content: start;
    gap: var(--sp-4);
    width: 100%;
    max-width: calc(var(--measure) + var(--sp-8) * 2);
    margin: 0 auto;
    padding-bottom: var(--sp-8);
  }
  :global([data-phone]) .tab {
    padding: var(--sp-2) var(--sp-4) 0;
  }
  :global([data-phone]) .tab-body {
    padding-bottom: var(--fab-clear);
  }

  .wait {
    display: flex;
    flex: 1;
    min-height: 0;
    padding-top: var(--thread-top);
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The header is in the top bar: see `inTopBar`. */
  .list {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
</style>

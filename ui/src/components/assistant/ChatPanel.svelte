<script lang="ts">
  // The assistant, down the right-hand side.
  //
  // Deliberately a rail rather than a screen. Everything it does is *to* what
  // is on the left — a task you can see, the entry you are writing — so
  // taking the window away from that to talk about it would be the wrong
  // shape. It is also why the composer sends what you are looking at along
  // with what you typed: "file this under tomorrow" means nothing without it.
  //
  // It is the same conversation the Assistant app shows across the whole
  // window, carried into whichever app somebody went to next -- so the rail
  // is the narrow view of one thread, not a second assistant with a memory of
  // its own. The conversation itself is `ChatThread`, drawn by both; what is
  // here is only what a rail has and a page does not: a width to drag, and
  // the history folded into a header button rather than a sidebar. What the
  // person is looking at -- sent with every message so "this" resolves, as
  // references the service describes -- is worked out by the thread itself,
  // from whichever app is open; see `lib/shell/onscreen.ts`.
  //
  // Three states, and the middle one matters most. The panel is not offered
  // at all on a backend with no assistant storage; it is offered but shows a
  // way into settings when it is not configured; and it talks when it is. A
  // panel that looked ready and then failed on the first message would be the
  // worst of the three.

  import { untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { models } from '../../lib/models/models.svelte'
  import { lookOf } from '../../lib/assistant/companion'
  import { panels } from '../../lib/ui/panels.svelte'
  import { pref } from '../../lib/prefs'
  import { app } from '../../lib/state.svelte'
  import type { ConversationSummary } from '../../lib/types'
  import AssistantCompanion from './AssistantCompanion.svelte'
  import ChatThread from './ChatThread.svelte'
  import DeleteChats from './DeleteChats.svelte'
  import RenameConversation from './RenameConversation.svelte'
  import EmptyState from '../ui/EmptyState.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { handedOver } from '../../lib/shell/handed-over'

  let showHistory = $state(false)
  let renaming = $state<ConversationSummary | null>(null)
  let deleting = $state<{ remove: (threads: ConversationSummary[]) => void } | null>(null)

  // The Assistant's page was left with a reply still being written in a chat
  // kept at hand, and it is over now. See `agent.leave`.
  $effect(() => {
    if (agent.left && !agent.busy && !agent.talking) untrack(() => void agent.openRegular())
  })

  /** Pinned first, as they are kept at hand; then the rest, newest first. */
  const listed = $derived([...agent.pinned, ...agent.threads.filter((t) => !t.pin)])

  // ── The bird ────────────────────────────────────────────────────────
  //
  // Not in a title bar. It floats over the top of the conversation, centred,
  // sitting on a pill with its name in it, and what was said scrolls up
  // underneath it and fades -- so it reads as somebody in the room with the
  // thread rather than an icon in its chrome. The buttons keep to the
  // corners either side. With no bird, the header is the plain row it was.
  //
  // Floating while the settings are still loading, because a bird is the
  // default: the one person who chose none sees the row settle in once,
  // rather than everybody else seeing it jump.

  const bird = $derived(agent.settings === null || lookOf(agent.settings.companion) !== null)
  /** No model to run on: the fix is under Models, not the Assistant's page. */
  const noModel = $derived(!models.usable('medium'))
  /** The bird's canvas, in CSS pixels. */
  const BIRD_W = 80
  const BIRD_H = 68
  /** How far down the conversation starts: below the bird and its name. */
  const STAGE_H = 96

  // ── How wide the rail is ─────────────────────────────────────────────
  //
  // It was 340px and nothing else. That is a reasonable width for a question
  // and a two-line answer, and the wrong one for everything else this panel
  // now draws: a table of tasks, a fenced block of configuration, a numbered
  // list of eleven things. Any of those in a 340px column is a column of
  // wrapped fragments.
  //
  // Remembered across launches, like whether the rail is open at all, and
  // for the same reason: it is a working preference rather than a mood.

  const MIN_WIDTH = 300
  const DEFAULT_WIDTH = 380
  /** Never more than this share of the window: the app is the point. */
  const MAX_SHARE = 0.62

  const widthPref = pref<number>(
    'jatayu:assistant-width',
    (raw) => Number(raw) || DEFAULT_WIDTH,
    DEFAULT_WIDTH,
  )

  /**
   * The width somebody asked for, and the width they get.
   *
   * Two values rather than one, because the preference outlives the window it
   * was set in. Storing the clamped figure meant a rail dragged wide on a
   * desktop display came back at 62% of a laptop's -- and, worse, that
   * *became* the preference, so plugging the big screen back in did not
   * restore it. `width` is the wish and is what is written down; `applied` is
   * what the rail is actually given, recomputed whenever the window changes
   * shape.
   */
  let width = $state(widthPref.get())
  let viewport = $state(window.innerWidth)
  let dragging = $state(false)

  /** Clamp to the window, so a rail dragged wide on a big display comes back. */
  function clamp(px: number, within = viewport): number {
    return Math.max(MIN_WIDTH, Math.min(px, Math.round(within * MAX_SHARE)))
  }

  const applied = $derived(clamp(width))

  function startResize(event: PointerEvent) {
    // Prevented so the drag does not paint a selection across the reply it
    // passes over -- and, because preventing a pointer press also suppresses
    // the focus that would have followed it, the handle is focused by hand.
    // Without that, a resizer you can drag is one you cannot click on to
    // then nudge with the arrow keys.
    event.preventDefault()
    dragging = true
    const startX = event.clientX
    const startWidth = applied
    // Captured on the handle, so the drag survives the pointer outrunning it
    // -- which it does immediately, because the panel is what moves.
    const handle = event.currentTarget as HTMLElement
    handle.focus()
    handle.setPointerCapture(event.pointerId)

    const move = (e: PointerEvent) => {
      // Leftwards is wider: the rail is on the right-hand edge. Measured
      // from `applied` rather than from `width`, so a drag that begins on a
      // rail the window has narrowed starts from where the edge actually is.
      width = clamp(startWidth + (startX - e.clientX))
    }
    const end = () => {
      dragging = false
      handle.releasePointerCapture(event.pointerId)
      handle.removeEventListener('pointermove', move)
      handle.removeEventListener('pointerup', end)
      handle.removeEventListener('pointercancel', end)
      widthPref.set(width)
    }
    handle.addEventListener('pointermove', move)
    handle.addEventListener('pointerup', end)
    handle.addEventListener('pointercancel', end)
  }

  /** The keyboard's version of the drag. A rail nobody can resize by hand. */
  function nudge(event: KeyboardEvent) {
    const step = event.shiftKey ? 48 : 16
    if (event.key === 'ArrowLeft') width = clamp(applied + step)
    else if (event.key === 'ArrowRight') width = clamp(applied - step)
    else return
    // Taken here, so the same arrow key does not also page the calendar
    // behind the rail: the window's shortcut handler checks this first.
    event.preventDefault()
    widthPref.set(width)
  }

  // The rail can be on screen without anyone having clicked it this session
  // -- restored at startup, or still open after a lock cleared its state --
  // so it loads its own settings rather than relying on the toggle. Without
  // this a configured assistant draws its "not set up yet" screen until the
  // panel is closed and reopened.
  $effect(() => {
    void agent.ensureLoaded()
  })
</script>

<!-- The rail is re-fitted when the window changes shape, without the stored
     preference being rewritten: see `width` and `applied`. -->
<svelte:window onresize={() => (viewport = window.innerWidth)} />

<aside
  class="panel shell-card"
  class:dragging
  class:floating={bird}
  style="--panel-w: {applied}px; --thread-top: {bird ? STAGE_H : 0}px"
  aria-label={agent.displayName}
>
  <!-- The rail's own left edge, as a control. `separator` with an
       orientation and a value is what a resizer is called in ARIA, and it
       takes the arrow keys for the same reason every other control here
       does: a panel only the pointer can size is a panel a keyboard user
       cannot read a table in. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
  <div
    class="resizer"
    role="separator"
    aria-orientation="vertical"
    aria-label="Width of the Assistant panel"
    aria-valuenow={applied}
    tabindex="0"
    onpointerdown={startResize}
    onkeydown={nudge}
    ondblclick={() => {
      width = DEFAULT_WIDTH
      widthPref.set(width)
    }}
  ></div>

  <header class="head">
    <IconButton
      icon="layers"
      label="Past chats"
      onclick={() => (showHistory = !showHistory)}
      aria-expanded={showHistory}
    />
    {#if bird}
      <div class="stage">
        <AssistantCompanion width={BIRD_W} height={BIRD_H} />
        <span class="pill">{agent.displayName}</span>
      </div>
      <span class="spacer"></span>
    {:else}
      <span class="title">{agent.displayName}</span>
    {/if}
    <IconButton
      icon="plus"
      label="New chat"
      onclick={() => void agent.startThread()}
      disabled={agent.busy}
    />
    <!-- The way from the rail to the page, for a conversation that has
         outgrown a column. The thread comes with it: they are one store. -->
    {#if app.canShow('assistant')}
      <IconButton
        icon="monitor"
        label="Open in Assistant"
        class="desktop-only"
        onclick={() => {
          const chat = agent.conversationId
          if (chat && handedOver('assistant', `chat:${chat}`)) return
          void app.goTo('assistant')
        }}
      />
    {/if}
    <IconButton
      icon="close"
      label="Close"
      shortcut="assistant:open"
      onclick={() => void agent.toggle()}
    />
  </header>

  {#if showHistory}
    <div class="history">
      {#if agent.threads.length === 0}
        <EmptyState lead="No past chats yet." centred={false} />
      {:else}
        {#each listed as thread (thread.id)}
          <div class="thread" class:on={thread.id === agent.conversationId}>
            <button
              class="threadname"
              onclick={() => {
                void agent.openThread(thread.id)
                // Dropped down over the thread, it is in the way of the
                // thread just chosen.
                if (bird) showHistory = false
              }}
            >
              {#if thread.pin}<span aria-hidden="true">{thread.pin.emoji}</span>{/if}
              <span class="threadtitle">{thread.title || 'Untitled'}</span>
              <span class="count">{thread.messages}</span>
            </button>
            <IconButton
              icon="pencil"
              label="Rename {thread.title || 'Untitled'}"
              size="small"
              onclick={() => (renaming = thread)}
            />
            <IconButton
              icon="trash"
              label="Delete {thread.title || 'Untitled'}"
              size="small"
              danger
              disabled={!agent.canDelete(thread.id)}
              onclick={() => deleting?.remove([thread])}
            />
          </div>
        {/each}
      {/if}
    </div>
  {/if}

  {#if !agent.ready}
    <!-- Supported but not set up. The one thing this state must do is say
         what is missing and where to fix it, rather than presenting a box
         that fails on the first message. -->
    <div class="unset">
      <!-- No mark under a bird: the bird, asleep, is the picture. -->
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
    <ChatThread variant="rail" />
  {/if}
</aside>

{#if renaming}
  <RenameConversation thread={renaming} onclose={() => (renaming = null)} />
{/if}

<DeleteChats bind:this={deleting} />

<style>
  .panel {
    /* As tall as the row by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    position: relative;
    display: flex;
    flex-direction: column;
    width: var(--panel-w);
    flex: none;
    min-height: 0;
    border-left: var(--shell-rule);
    background: var(--surface);
  }

  /* A phone: the whole screen, over the app it was opened on -- a rail
     beside a 400 px app is two unreadable columns. Its close button, and
     back, put it away. */
  :global([data-phone]) .panel {
    position: fixed;
    inset: 0;
    /* Under the floating bar of apps, which stays out over it: an iPhone
       has no back button, and the bar is how to get to another app -- or
       back to this one, whose tab puts the assistant away (`BottomBar`).
       The layer is over everything else the app draws, the bar (62) and a
       sheet (65) aside. The composer stands clear of the bar by itself. */
    z-index: 61;
    width: auto;
    height: auto;
    padding: var(--safe-top) var(--safe-right) 0 var(--safe-left);
    border-left: none;
    border-radius: 0;
    /* Opaque: it lies over the app, which most themes would show through. */
    background: var(--stage);
  }
  /* With the keyboard up the bar steps aside, and the composer goes down to
     the keyboard's top. */
  :global(:root[data-phone][data-keyboard]) .panel {
    padding-bottom: var(--safe-bottom);
  }
  :global([data-phone]) .resizer {
    display: none;
  }

  /* Four pixels wide and eleven to grab: a resizer you can hit is wider than
     a resizer you can see, so the target is padded outwards over the pane
     beside it rather than drawn thicker. */
  .resizer {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -4px;
    width: 9px;
    z-index: 5;
    cursor: col-resize;
    touch-action: none;
  }
  .resizer::after {
    content: '';
    position: absolute;
    inset: 0 auto 0 4px;
    width: 2px;
    background: var(--accent);
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .resizer:hover::after,
  .resizer:focus-visible::after,
  .panel.dragging .resizer::after {
    opacity: 1;
  }
  /* Text selection must not fight the drag: without this, pulling the rail
     wider highlights every reply it passes over. */
  .panel.dragging {
    user-select: none;
  }

  .head {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-3);
    border-bottom: 1px solid var(--border);
  }

  /* Over the conversation rather than above it: solid in the page's colour,
     so a reply scrolled up goes under it without showing through, with a
     short fade at its foot. Clicks fall through to the thread; only the
     buttons and the bird itself take them. */
  .panel.floating .head {
    position: absolute;
    inset: 0 0 auto;
    z-index: 3;
    align-items: flex-start;
    height: calc(var(--thread-top) + var(--sp-4));
    border-bottom: 0;
    /* Solid down to where the thread starts, then a fade as deep as the gap
       above its first line: nothing at rest is under it. */
    background: linear-gradient(var(--stage) calc(100% - var(--sp-4)), transparent);
    pointer-events: none;
  }
  /* Not scoped: the buttons are `IconButton`'s, so this component's own class
     is not on them. */
  .panel.floating .head > :global(*) {
    pointer-events: auto;
  }
  .stage {
    position: absolute;
    top: var(--sp-2);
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
    max-width: 180px;
    margin-top: -4px;
    overflow: hidden;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    font-weight: 500;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .spacer {
    flex: 1;
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: var(--text-md);
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .history {
    max-height: 200px;
    overflow-y: auto;
    padding: var(--sp-1);
    border-bottom: 1px solid var(--border);
  }
  /* Under the bird, there is no row for the list to push down, so it drops
     down over the conversation instead. */
  .panel.floating .history {
    position: absolute;
    top: calc(var(--sp-2) + 36px);
    left: var(--sp-2);
    right: var(--sp-2);
    z-index: 4;
    max-height: 260px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--float);
    box-shadow: 0 6px 24px rgb(0 0 0 / 0.12);
  }
  .thread {
    display: flex;
    align-items: center;
    border-radius: var(--radius-sm);
  }
  .thread:hover {
    background: var(--bg-hover);
  }
  .thread.on {
    background: var(--bg-selected);
  }
  .threadname {
    display: flex;
    flex: 1;
    gap: var(--sp-2);
    align-items: baseline;
    min-width: 0;
    padding: var(--sp-2);
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-size: var(--text-sm);
    text-align: left;
    cursor: pointer;
  }
  .threadtitle {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-xs);
  }

  .unset {
    display: flex;
    flex: 1;
    min-height: 0;
    padding-top: var(--thread-top);
  }

  /* ── A phone ────────────────────────────────────────────────────────
     The past conversations are things a finger presses, forty-four pixels
     each, in a list that is the height of what is clear of the keyboard
     rather than a fixed slit. */
  :global([data-phone]) .head {
    padding: var(--sp-1) var(--sp-1) var(--sp-1) var(--sp-1);
  }
  /* Laid over the panel from its very top, so they clear the status bar by
     themselves: the panel's own padding does not move them. */
  :global([data-phone]) .panel.floating .head {
    height: calc(var(--safe-top) + var(--thread-top) + var(--sp-4));
    padding: calc(var(--safe-top) + var(--sp-1)) calc(var(--safe-right) + var(--sp-1)) 0
      calc(var(--safe-left) + var(--sp-1));
  }
  :global([data-phone]) .stage {
    top: calc(var(--safe-top) + var(--sp-2));
  }
  :global([data-phone]) .panel.floating .history {
    top: calc(var(--safe-top) + var(--sp-1) + 48px);
    left: var(--sp-2);
    right: var(--sp-2);
    max-height: min(60dvh, 420px);
  }
  :global([data-phone]) .history {
    max-height: min(60dvh, 420px);
  }
  :global([data-phone]) .threadname {
    min-height: 44px;
    align-items: center;
    padding: var(--sp-2) var(--sp-3);
    font-size: var(--text-base);
  }
  :global([data-phone]) .count {
    font-size: var(--text-sm);
  }
</style>

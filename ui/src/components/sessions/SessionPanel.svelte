<script lang="ts">
  // The pane for one session outside Tasks, framed as the player's is: over the
  // right edge beside whatever is open, and a whole screen on a phone.

  import { lookOf } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { quietly } from '../../lib/ui/focus'
  import SessionBody from './SessionBody.svelte'

  /** Where the keyboard was when the pane opened, to go back to. */
  const opener = typeof document !== 'undefined' ? document.activeElement : null

  function close() {
    sessions.close()
    if (opener instanceof HTMLElement && opener.isConnected) opener.focus()
  }

  function onkeydown(e: KeyboardEvent) {
    // A dialog raised from in here answers its own Escape.
    if (e.key !== 'Escape' || (e.target as Element).closest('.sheet')) return
    e.preventDefault()
    e.stopPropagation()
    close()
  }

  /** The pane takes the keyboard, unless a field in it has asked for it: a
   *  frame later than `focusOnMount`, so that one wins. */
  function focusUnlessTaken(node: HTMLElement) {
    let id = requestAnimationFrame(() => {
      id = requestAnimationFrame(() => {
        if (!node.contains(document.activeElement)) quietly(node)
      })
    })
    return { destroy: () => cancelAnimationFrame(id) }
  }

  const front = $derived(sessions.front)
</script>

<aside
  class="panel frost"
  aria-label="Session"
  tabindex="-1"
  use:focusUnlessTaken
  {onkeydown}
  style:--app={front ? lookOf(front.look).color : undefined}
>
  <SessionBody onclose={close} />
</aside>

<style>
  .panel {
    position: fixed;
    z-index: 45;
    top: calc(var(--topbar-h) + var(--sp-2));
    right: var(--sp-3);
    bottom: var(--sp-3);
    display: flex;
    flex-direction: column;
    width: min(400px, calc(100vw - var(--sp-6)));
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
    outline: none;
    overflow: hidden;
    animation: arrive var(--med) var(--ease);
  }
  @keyframes arrive {
    from {
      opacity: 0;
    }
  }

  :global([data-phone]) .panel {
    z-index: 63;
    inset: 0;
    width: auto;
    padding: var(--safe-top) var(--safe-right) 0 var(--safe-left);
    border: none;
    border-radius: 0;
    box-shadow: none;
    background: var(--float);
    animation: rise var(--med) var(--ease);
  }
  @keyframes rise {
    from {
      opacity: 0;
      translate: 0 32px;
    }
  }
  :global([data-phone]) .panel::before {
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
</style>

<script lang="ts">
  // One session in the column on the right in Tasks, where a task is opened.

  import { phone } from '../../lib/phone/phone.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { lookOf } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import { isTyping } from '../../lib/ui/keys'
  import { menu } from '../../lib/ui/menu.svelte'
  import SessionBody from './SessionBody.svelte'

  /** Where the keyboard was when the column opened, to go back to. */
  const opener = typeof document !== 'undefined' ? document.activeElement : null
  let column = $state<HTMLElement | null>(null)

  const front = $derived(sessions.front)

  function close() {
    const held = column?.contains(document.activeElement)
    sessions.close()
    if (held && opener instanceof HTMLElement && opener.isConnected) opener.focus()
  }

  // On the window, so that Escape shuts the column from the list beside it too.
  // Something open inside it (a step's fields) has answered first and stopped it.
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented || phone.on) return
    if (menu.at || player.expanded || document.querySelector('[aria-modal="true"], .sheet')) return
    const target = e.target as Node
    // A field somewhere else lets go of its own Escape.
    if (isTyping(e.target) && !column?.contains(target)) return
    e.preventDefault()
    close()
  }
</script>

<svelte:window {onkeydown} />

<aside
  class="session"
  aria-label="Session"
  bind:this={column}
  style:--app={front ? lookOf(front.look).color : undefined}
>
  <SessionBody onclose={close} />
</aside>

<style>
  .session {
    width: var(--detail-w);
    flex: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-panel);
    border-left: 1px solid var(--border);
  }
</style>

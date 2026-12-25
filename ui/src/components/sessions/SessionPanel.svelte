<script lang="ts">
  // The pane for sessions, framed as the player's is: over the right edge
  // beside whatever is open, and a whole screen on a phone.

  import { lookOf } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { SittingId, TodayChange } from '../../lib/types'
  import { focusOnMount } from '../../lib/ui/focus'
  import SessionDone from './SessionDone.svelte'
  import SessionEdit from './SessionEdit.svelte'
  import SessionList from './SessionList.svelte'
  import SessionNow from './SessionNow.svelte'
  import SessionReady from './SessionReady.svelte'
  import SessionToday from './SessionToday.svelte'
  import type { Intent } from './intent'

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

  /** "Change today" asked for on this one under way, and not the one looked at. */
  let changing = $state<{ intent: Intent; id: SittingId } | null>(null)
  /** The one being finished early. */
  let finishing = $state<SittingId | null>(null)

  const front = $derived(sessions.front)
  const ready = $derived(sessions.ready)
  // Its own, whichever comes to the front meanwhile: steps are numbered from 1
  // in every session, so another's would be renamed.
  const target = $derived(
    changing ? sessions.open.find((s) => s.id === changing?.id) : ready?.sitting,
  )

  function change(intent: Intent) {
    if (!front) return
    changing = { intent, id: front.id }
    sessions.place = 'today'
  }

  // Finished or thrown away from somewhere else while it was being changed.
  $effect(() => {
    if (sessions.place !== 'today' || target) return
    changing = null
    sessions.place = front ? 'now' : 'list'
  })

  function back() {
    sessions.place = changing || !ready ? 'now' : 'ready'
    changing = null
  }

  function use(to: TodayChange) {
    if (!changing && ready) {
      void sessions.start(ready.from, to)
      return
    }
    sessions.press({ type: 'change', change: to }, changing?.id)
    back()
  }
</script>

<aside
  class="panel frost"
  aria-label="Sessions"
  tabindex="-1"
  use:focusOnMount
  {onkeydown}
  style:--app={front ? lookOf(front.look).color : undefined}
>
  {#if sessions.place === 'ready' && ready}
    <SessionReady
      from={ready.from}
      sitting={ready.sitting}
      onchange={() => {
        changing = null
        sessions.place = 'today'
      }}
      onclose={close}
    />
  {:else if sessions.place === 'today' && target}
    {#key target.id}
      <SessionToday
        sitting={target}
        intent={changing?.intent ?? null}
        onuse={use}
        oncancel={back}
        onclose={close}
      />
    {/key}
  {:else if sessions.place === 'edit' && sessions.editing}
    {#key sessions.editing.id}
      <SessionEdit saved={sessions.editing} onclose={close} />
    {/key}
  {:else if sessions.place === 'now' && front}
    {#key front.id}
      {#if front.look !== 'clock' && (front.current === undefined || finishing === front.id)}
        <SessionDone sitting={front} oncarryon={() => (finishing = null)} onclose={close} />
      {:else}
        <SessionNow
          sitting={front}
          onchange={change}
          onfinish={() => (finishing = front.id)}
          onclose={close}
        />
      {/if}
    {/key}
  {:else}
    <SessionList onclose={close} />
  {/if}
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

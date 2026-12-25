<!--
  What is playing, on a phone: a strip over the bar at the foot of the screen,
  where a thumb is, whatever is open. In the top bar it took the room of the
  open page's own name. Drawn by the two players a window has in its top bar;
  a reading aloud first, as starting one pauses the other.

  `data-player` on <html> is what moves everything else up by its height
  (`--strip`, app.css). Away while the player's own panel is out, while the
  keyboard is, while a mail is being written, whose tools are at the foot, and
  while what is playing is open on the screen with its own play and pause
  there: two of them stood one over the other. Not under the assistant, which
  covers the page and its buttons.

  A session under way has the strip instead, with a pause button for what is
  playing (`SessionStrip`).
-->
<script lang="ts">
  import { agent } from '../../lib/assistant/agent.svelte'
  import { listening } from '../../lib/player/listen.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import SessionStrip from '../sessions/SessionStrip.svelte'
  import ListenPlayer from './ListenPlayer.svelte'
  import { onScreen } from './on-screen.svelte'
  import PlayerBar from './PlayerBar.svelte'

  const reading = $derived(!listening.streamed && (listening.active || !!listening.error))
  const loaded = $derived(!!player.current || !!player.error)
  /** A failure is said here and nowhere else, so it is never put away. */
  const doubled = $derived(
    !player.error && !agent.open && !!onScreen.what && player.isCurrent(onScreen.what),
  )
  const shown = $derived(!player.expanded && !onScreen.tools && (reading || (loaded && !doubled)))

  const session = $derived(sessions.expanded || onScreen.tools ? null : sessions.front)

  $effect(() => {
    document.documentElement.toggleAttribute('data-player', shown || !!session)
    return () => document.documentElement.removeAttribute('data-player')
  })
</script>

{#if shown || session}
  <div class="strip">
    {#if session}
      <SessionStrip sitting={session} />
    {:else if reading}
      <ListenPlayer />
    {:else}
      <PlayerBar />
    {/if}
  </div>
{/if}

<style>
  .strip {
    position: fixed;
    z-index: 61;
    left: calc(var(--floatbar-in) + var(--safe-left));
    right: calc(var(--floatbar-in) + var(--safe-right));
    bottom: calc(var(--bottombar-h) + var(--safe-bottom) + var(--strip-gap));
    height: var(--strip-h);
    overflow: hidden;
    border: 1px solid color-mix(in oklab, var(--border) 80%, transparent);
    border-radius: var(--radius-lg);
    background: var(--float);
    box-shadow: var(--shadow-sm);
  }
  :global(:root[data-keyboard]) .strip {
    display: none;
  }
</style>

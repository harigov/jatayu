<script lang="ts">
  // A session looked at before it is started: what is in it, and why each
  // weight is what it is.

  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { SittingFrom, Sitting } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import SessionHead from './SessionHead.svelte'
  import SessionSteps from './SessionSteps.svelte'

  let {
    from,
    sitting,
    onchange,
    onclose,
  }: {
    from: SittingFrom
    sitting: Sitting
    onchange: () => void
    onclose: () => void
  } = $props()

  let starting = $state(false)
  /** Saved from here already: a second press would save a second one. */
  let kept = $state(false)

  async function start() {
    starting = true
    await sessions.start(from)
    starting = false
  }
</script>

<SessionHead title={sitting.name} onback={() => void sessions.showList()} {onclose} />

<div class="body scroll">
  <SessionSteps {sitting} why />
</div>

<footer>
  {#if from.type === 'steps' && !kept}
    <button
      class="btn"
      onclick={() => {
        kept = true
        void sessions.keep(sitting)
      }}>Save to do again</button
    >
  {/if}
  <button class="btn btn-outline" onclick={onchange}>Change today</button>
  <button class="btn btn-primary" disabled={starting} onclick={() => void start()}>
    <Icon name="play" size={13} filled />Start
  </button>
</footer>

<style>
  .body {
    flex: 1;
    min-height: 0;
  }
  footer {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-5) calc(var(--safe-bottom) + var(--sp-4));
    border-top: 1px solid var(--border);
  }
  :global([data-phone]) footer .btn {
    flex: 1;
    height: 48px;
  }
</style>

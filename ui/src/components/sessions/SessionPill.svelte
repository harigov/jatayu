<script lang="ts">
  // The session under way, in the top bar, wherever somebody has gone: what
  // is next and the button that ends it. With nothing under way, the next of
  // today's, to open and start.

  import { lookOf, pillWords } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import Icon from '../ui/Icon.svelte'
  import { PILL_LABELS, pillPress } from '../../lib/sessions/press'
  import { weightUnit } from './unit'

  const front = $derived(sessions.front)
  const words = $derived(front && pillWords(front, sessions.nowMs, weightUnit()))
  const next = $derived(sessions.overview?.today.find((r) => !r.done && !r.sitting))
  /** What is under way is what is on screen. On another screen of sessions, a
   *  press brings it back rather than closing that. */
  const showing = $derived(
    sessions.expanded &&
      (sessions.place === 'now' || (sessions.place === 'today' && !sessions.ready)),
  )
</script>

{#if front && words}
  {@const look = lookOf(front.look)}
  <div class="pill" role="group" aria-label="Session">
    <button
      class="what"
      aria-expanded={showing}
      onclick={() => (showing ? sessions.close() : void sessions.show())}
    >
      <span style:color={look.color}><Icon name={look.icon} size={14} /></span>
      <b>{words.title}</b>
      <span class="note">{words.note}</span>
    </button>
    <button
      class="act"
      aria-label={PILL_LABELS[words.action]}
      onclick={() => pillPress(words.action)}
    >
      {#if words.action === 'done'}
        <Icon name="tick" size={14} weight={2.2} />
      {:else}
        {PILL_LABELS[words.action]}
      {/if}
    </button>
  </div>
{:else if next}
  <button class="soon" title="Today’s session" onclick={() => void sessions.look(next.from)}>
    <Icon name="play" size={13} filled />
    <span>{next.name}</span>
  </button>
{/if}

<style>
  .pill {
    display: flex;
    align-items: center;
    min-width: 0;
    height: 28px;
    margin-right: var(--sp-2);
    padding: 0 3px 0 var(--sp-1);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    white-space: nowrap;
  }
  .what {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 24px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    color: inherit;
  }
  .what:hover {
    background: var(--bg-active);
  }
  b {
    color: var(--fg);
    font-weight: 600;
  }
  .note {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-variant-numeric: tabular-nums;
  }
  .act {
    flex: none;
    display: grid;
    place-items: center;
    min-width: 30px;
    height: 22px;
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--fg);
    font-weight: 600;
  }
  .soon {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    margin-right: var(--sp-1);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-sm);
    color: var(--fg-muted);
    font-size: var(--text-xs);
    font-weight: 500;
    white-space: nowrap;
  }
  .soon:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .soon span {
    max-width: 16ch;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @media (max-width: 1100px) {
    .note,
    .soon {
      display: none;
    }
  }
</style>

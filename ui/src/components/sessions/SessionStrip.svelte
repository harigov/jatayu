<script lang="ts">
  // The session under way, in the strip over a phone's app bar. Something
  // playing shares it, as a pause button.

  import { listening } from '../../lib/player/listen.svelte'
  import { player } from '../../lib/player/player.svelte'
  import { amountWords, lookOf, pillWords, stepPlace, stepTitle } from '../../lib/sessions/sessions'
  import { sessions } from '../../lib/sessions/sessions.svelte'
  import type { Sitting } from '../../lib/types'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import { PILL_LABELS, pillPress } from '../../lib/sessions/press'
  import { weightUnit } from './unit'

  let { sitting }: { sitting: Sitting } = $props()

  const look = $derived(lookOf(sitting.look))
  const words = $derived(pillWords(sitting, sessions.nowMs, weightUnit()))
  const lines = $derived.by(() => {
    const step = sitting.steps.find((s) => s.id === sitting.current)
    if (step?.kind !== 'set' || !step.amount) {
      const name = words.title === sitting.name ? '' : sitting.name
      return { title: words.title, note: [words.note, name] }
    }
    const place = stepPlace(sitting, step).toLowerCase()
    return {
      title: [stepTitle(sitting, step), place].filter(Boolean).join(' · '),
      note: [amountWords(step.amount, weightUnit()), sitting.name],
    }
  })

  const reading = $derived(listening.active && !listening.streamed)
  const audio = $derived(
    reading
      ? { playing: listening.state !== 'paused', toggle: () => listening.toggle() }
      : player.current
        ? { playing: player.playing, toggle: () => player.toggle() }
        : null,
  )
</script>

<div class="session">
  <button class="what" onclick={() => void sessions.show()}>
    <span class="tile" style:color={look.color}><Icon name={look.icon} size={20} /></span>
    <span class="words">
      <b>{lines.title}</b>
      <small>{lines.note.filter(Boolean).join(' · ')}</small>
    </span>
  </button>
  {#if audio}
    <IconButton
      icon={audio.playing ? 'pause' : 'play'}
      label={audio.playing ? 'Pause what is playing' : 'Play'}
      filled
      size="large"
      onclick={() => void audio.toggle()}
    />
  {/if}
  <button
    class="act"
    aria-label={PILL_LABELS[words.action]}
    onclick={() => pillPress(words.action)}
  >
    {#if words.action === 'done'}
      <Icon name="tick" size={21} weight={2.4} />
    {:else}
      {PILL_LABELS[words.action]}
    {/if}
  </button>
</div>

<style>
  .session {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: 100%;
    padding: 0 var(--sp-2) 0 6px;
    font-size: var(--text-base);
    line-height: var(--leading-tight);
  }
  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    height: 100%;
    text-align: left;
  }
  .tile {
    flex: none;
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 8px;
    background: var(--bg-hover);
  }
  .words {
    min-width: 0;
  }
  b,
  small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  b {
    font-weight: 600;
  }
  small {
    color: var(--fg-subtle);
    font-size: var(--text-xs);
  }
  .act {
    flex: none;
    display: grid;
    place-items: center;
    min-width: 52px;
    height: 40px;
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--fg-on-accent);
    font-weight: 600;
  }
</style>

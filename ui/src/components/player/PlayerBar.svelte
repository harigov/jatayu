<!--
  The player, in the top bar: what is playing, skip back, play and pause, skip
  forward, how far it is and how long is left, its speed, and a way to open
  the panel with the picture and Up Next, and to ask the assistant about what
  is playing. ListenPlayer's neighbour, in the same pill: it stays where it is
  while somebody moves between apps, and the sound goes on.

  While an ad plays in an episode whose ads are known (`topics`), the pill
  offers to skip it, with the time it has left, after how far it is; an ad
  stepped over by itself offers itself back the same
  way for a few seconds. On a phone it is a strip over the bar at the foot of
  the screen (`PhoneStrip`): its picture and name, which open the panel, and
  play or pause, with a hairline along its foot for how far it has got. A
  drag up on the strip opens the panel too.

  This only draws the player and passes the buttons on; the store (`player`)
  owns what is loaded, and the one media element is `PlayerHost`'s. When
  something could not be played the pill says so politely, beside what it was
  trying to play, and a press puts the message away; with nothing loaded the
  message stands alone, since there is nothing left for the pill to be a
  player of.
-->
<script lang="ts">
  import { agent } from '../../lib/assistant/agent.svelte'
  import type { IconName } from '../../lib/icons'
  import { menu } from '../../lib/ui/menu.svelte'
  import { PLAYER_SPEEDS, player } from '../../lib/player/player.svelte'
  import { formatDuration, formatRemaining } from '../../lib/player/podcast'
  import { topics } from '../../lib/player/topics.svelte'
  import { upnext } from '../../lib/feed/upnext.svelte'
  import { voice } from '../../lib/voice/voice.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { followFinger } from '../../lib/ui/finger'
  import Icon from '../ui/Icon.svelte'

  const current = $derived(player.current)
  const back = $derived(upnext.settings?.skipBackS ?? 15)
  const forward = $derived(upnext.settings?.skipForwardS ?? 30)
  /** A reading aloud moves by sentences, having no length to move in. */
  const backLabel = $derived(player.reading ? 'Back a sentence' : `Back ${back} seconds`)
  const forwardLabel = $derived(
    player.reading ? 'Forward a sentence' : `Forward ${forward} seconds`,
  )

  const glyph = $derived<IconName>(
    current?.kind === 'video' ? 'film' : current?.what.type === 'story' ? 'podcast' : 'music',
  )

  /** A picture that would not load is not tried again. */
  let broken = $state<string | null>(null)
  const artwork = $derived(current?.artwork && current.artwork !== broken ? current.artwork : null)

  const duration = $derived(player.durationMs || current?.durationMs || 0)
  const share = $derived(
    duration > 0 ? Math.min(100, Math.max(0, (player.positionMs / duration) * 100)) : 0,
  )

  /** "0:42": an ad's time left, rounded up, so it never says 0:00 while it plays. */
  const adLeft = $derived(formatDuration(Math.ceil(topics.adLeftMs / 1000) * 1000))

  /** What the speed button shows: "1×", "1.5×". */
  function speedLabel(speed: number): string {
    return `${speed}×`
  }

  /** The speeds as a menu under the button: seven numbers are a list to pick
   *  from, not a button to press through. */
  function speedMenu(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(
      box.left,
      box.bottom + 4,
      PLAYER_SPEEDS.map((s) => ({
        label: speedLabel(s),
        checked: player.speed === s,
        run: () => player.setSpeed(s),
      })),
    )
  }

  function toggleExpanded() {
    player.expanded = !player.expanded
  }

  /** How far up, from where the drag is known, or how fast, opens the panel. */
  const PULL_UP = 24
  const FLICK_UP = 0.35

  /** A phone's strip dragged up: the same as pressing its name. */
  function pullUp(node: HTMLElement) {
    const destroy = followFinger(node, {
      begins: () => phone.on,
      wants: (x, y) => y < 0 && -y > Math.abs(x) * 1.2,
      move: () => {},
      end: (_x, y, speed) => {
        if (y <= -PULL_UP || (y < 0 && speed.y <= -FLICK_UP)) player.expanded = true
      },
      cancel: () => {},
      early: true,
    })
    return { destroy }
  }

  /** Talking to the assistant about this is on offer where it can be done at
   *  all, and not while it is already being done. */
  const askable = $derived(voice.available && agent.supported)
</script>

{#if current}
  <div
    class="player"
    class:problem={!!player.error}
    class:ad={!!topics.ad || !!topics.skipped}
    class:resting={!player.playing && !player.buffering}
    role="group"
    aria-label="Player"
    use:pullUp
  >
    <button
      class="what"
      aria-expanded={player.expanded}
      aria-label="{player.expanded ? 'Close' : 'Open'} the player: {current.title}"
      title="{current.title}{current.source ? ` · ${current.source}` : ''}"
      onclick={toggleExpanded}
    >
      <span class="glyph" aria-hidden="true">
        {#if artwork}
          <img src={artwork} alt="" onerror={() => (broken = artwork)} />
        {:else}
          <Icon name={glyph} size={14} />
        {/if}
      </span>
      <span class="words">
        <span class="title">{current.title}</span>
        <!-- A phone's strip has the room for a second line. -->
        <span class="by">{player.error ?? current.source ?? ''}</span>
      </span>
    </button>
    {#if player.error}
      <!-- Why it would not play, while the pill stays to say what it was.
           A press puts it away. -->
      <button
        class="note"
        aria-live="polite"
        title={player.error}
        aria-label="{player.error} (dismiss)"
        onclick={() => (player.error = null)}
      >
        {player.error}
      </button>
    {/if}

    <button class="ctl" aria-label={backLabel} onclick={() => player.skip(-back)}>
      <Icon name="skip-back" size={15} weight={1.6} />
    </button>
    <button
      class="ctl main"
      class:busy={player.buffering}
      aria-label={player.playing ? 'Pause' : 'Play'}
      onclick={() => player.toggle()}
    >
      <Icon name={player.playing ? 'pause' : 'play'} size={14} weight={1.6} filled />
    </button>
    <button class="ctl" aria-label={forwardLabel} onclick={() => player.skip(forward)}>
      <Icon name="skip-forward" size={15} weight={1.6} />
    </button>

    {#if duration > 0}
      <span class="progress">
        <span
          class="track"
          role="progressbar"
          aria-label="Played"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={Math.round(share)}
        >
          <span class="fill" style:width="{share}%"></span>
        </span>
        <span class="left">{formatRemaining(player.positionMs, duration)}</span>
      </span>
    {/if}

    {#if topics.ad}
      <button
        class="skip-ad"
        aria-label="Skip the ad, {adLeft} left"
        onclick={() => topics.skipAd()}
      >
        Skip ad · <span class="tabular">{adLeft}</span>
      </button>
    {:else if topics.skipped}
      <!-- Stepped over by itself a moment ago: the way back to it. -->
      <button
        class="skip-ad undo"
        title="Play the ad that was skipped"
        aria-label="Ad skipped: play it"
        onclick={() => topics.undoSkip()}
      >
        Ad skipped · Play it
      </button>
    {/if}

    <button
      class="speed"
      title="Speed: {speedLabel(player.speed)}"
      aria-label="Speed {speedLabel(player.speed)}, change"
      aria-haspopup="menu"
      onclick={speedMenu}
    >
      {speedLabel(player.speed)}
    </button>
    {#if askable}
      <button
        class="ctl"
        disabled={voice.active}
        title={voice.active ? 'You’re talking to Jatayu' : 'Ask about this'}
        aria-label="Ask about this"
        onclick={() => void voice.askAboutPlaying()}
      >
        <Icon name="mic" size={15} weight={1.6} />
      </button>
    {/if}
    <button
      class="ctl"
      class:on={player.expanded}
      aria-label="Up Next and the picture"
      aria-pressed={player.expanded}
      onclick={toggleExpanded}
    >
      <Icon name="list" size={15} weight={1.6} />
    </button>
    <button class="ctl stop" aria-label="Stop" onclick={() => player.stop()}>
      <Icon name="close" size={14} weight={1.6} />
    </button>
    <!-- How far, along a phone's pill, which has no room for the words. -->
    {#if duration > 0}
      <span class="line" aria-hidden="true"><span style:width="{share}%"></span></span>
    {/if}
  </div>
{:else if player.error}
  <div class="player trouble" role="alert">
    <span class="title" title={player.error}>{player.error}</span>
    <button class="ctl" aria-label="Dismiss the message" onclick={() => (player.error = null)}>
      <Icon name="close" size={14} weight={1.6} />
    </button>
  </div>
{/if}

<style>
  .player {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    height: 28px;
    margin-right: var(--sp-2);
    padding: 0 4px 0 var(--sp-1);
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--fg);
    font-size: var(--text-xs);
  }
  .player.trouble {
    padding-left: var(--sp-3);
    background: color-mix(in oklab, var(--danger) 12%, transparent);
    color: var(--danger);
  }

  /* The picture and the name, which open the panel: the pill's one wide
     target, since the controls beside it are small. */
  .what {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 24px;
    padding: 0 6px 0 2px;
    border-radius: var(--radius-pill);
    color: inherit;
    transition: background var(--fast) var(--ease);
  }
  .what:hover {
    background: var(--bg-active);
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    overflow: hidden;
    border-radius: 5px;
  }
  .glyph img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .words {
    min-width: 0;
  }
  .by {
    display: none;
  }
  .title {
    display: block;
    min-width: 0;
    max-width: 150px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }
  .trouble .title {
    max-width: 260px;
  }
  .note {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 200px;
    overflow: hidden;
    margin: 0 var(--sp-1);
    padding: 0;
    border: 0;
    background: none;
    color: var(--danger);
    font: inherit;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .ctl {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-pill);
    color: inherit;
    transition: background var(--fast) var(--ease);
  }
  .ctl:hover {
    background: var(--bg-active);
  }
  .ctl:disabled {
    opacity: 0.45;
    pointer-events: none;
  }
  .trouble .ctl:hover {
    background: color-mix(in oklab, var(--danger) 18%, transparent);
  }
  .ctl.main,
  .ctl.on {
    background: var(--bg-active);
  }
  .ctl.busy {
    animation: breathe 1s ease-in-out infinite;
  }
  @keyframes breathe {
    50% {
      opacity: 0.55;
    }
  }

  /* How far, as a hairline, and what is left in words. */
  .progress {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 4px;
  }
  .track {
    display: block;
    width: 44px;
    height: 4px;
    border-radius: 2px;
    background: var(--border-strong);
    overflow: hidden;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--app-feed);
  }
  .left {
    color: var(--fg-subtle);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .speed {
    flex: none;
    height: 24px;
    min-width: 38px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    color: inherit;
    font-size: var(--text-xs);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    transition: background var(--fast) var(--ease);
  }
  .speed:hover {
    background: var(--bg-active);
  }

  /* Skip ad: a chip a step darker than the pill, since it is what to press
     now. */
  .skip-ad {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 22px;
    margin: 0 2px;
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--fg);
    font-size: var(--text-xs);
    font-weight: 500;
    white-space: nowrap;
    transition: background var(--fast) var(--ease);
  }
  .skip-ad:hover {
    background: color-mix(in oklab, var(--fg) 14%, transparent);
  }
  .tabular {
    font-variant-numeric: tabular-nums;
  }
  /* A phone's; the desktop says how far in `.progress`. */
  .line {
    display: none;
  }

  /* Narrower windows drop the hairline first, then the words, keeping the
     picture and the controls, so the bar in the middle is never squeezed for
     them. */
  @media (max-width: 1200px) {
    .track {
      display: none;
    }
  }
  @media (max-width: 1000px) {
    .title,
    .left {
      display: none;
    }
    .trouble .title {
      display: block;
      max-width: 140px;
    }
    .what {
      padding: 0 2px;
    }
  }

  /* ── On a phone ──────────────────────────────────────────────────────── */

  /* A strip the width of the screen: the picture and the name, which open the
     player, and play or pause. Everything else (skip, speed, asking about it,
     Up Next) is in the panel, one press away and with room for a finger.
     Paused, which may be for days, it can also be put away from here. */
  :global([data-phone]) .player {
    position: relative;
    gap: 0;
    height: 100%;
    margin: 0;
    padding: 0 var(--sp-1) 0 6px;
    border-radius: 0;
    background: none;
    font-size: var(--text-sm);
    /* Nothing here scrolls: a drag up is the player's. */
    touch-action: none;
  }
  :global([data-phone])
    .player:not(.trouble)
    > :not(.what):not(.ctl.main):not(.skip-ad):not(.line):not(.stop),
  :global([data-phone]) .player:not(.resting):not(.trouble) > .stop {
    display: none;
  }
  :global([data-phone]) .what {
    flex: 1;
    gap: var(--sp-3);
    height: 100%;
    padding: 0 var(--sp-2) 0 0;
    border-radius: 0;
    text-align: left;
  }
  :global([data-phone]) .what:hover {
    background: none;
  }
  :global([data-phone]) .glyph {
    width: 38px;
    height: 38px;
    border-radius: 8px;
    background: var(--bg-hover);
  }
  :global([data-phone]) .player .title {
    display: block;
    max-width: none;
  }
  :global([data-phone]) .by {
    display: block;
    overflow: hidden;
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global([data-phone]) .problem .by {
    color: var(--danger);
  }
  :global([data-phone]) .ctl {
    width: 44px;
    height: 44px;
    background: none;
  }
  /* While an ad plays, Skip ad before play: the one thing worth a press just
     then. */
  :global([data-phone]) .skip-ad {
    order: 1;
    height: 34px;
    margin: 0;
    padding: 0 var(--sp-3);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .ctl.main {
    order: 2;
  }
  :global([data-phone]) .ctl.stop {
    order: 3;
    color: var(--fg-subtle);
  }
  /* How far, as a hairline along the foot of the strip. */
  :global([data-phone]) .line {
    position: absolute;
    inset: auto 0 0;
    display: block;
    height: 2px;
    background: var(--border);
    overflow: hidden;
    pointer-events: none;
  }
  :global([data-phone]) .line span {
    display: block;
    height: 100%;
    background: var(--app-feed);
  }
  /* Said alone, with nothing loaded: a short line and a way to put it away. */
  :global([data-phone]) .player.trouble {
    justify-content: space-between;
    padding-left: var(--sp-4);
    background: color-mix(in oklab, var(--danger) 12%, transparent);
  }
</style>

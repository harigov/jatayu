<script lang="ts" module>
  import type { SymbolName } from '../../lib/symbols'

  /** The one filled button of a screen. */
  export interface Next {
    label: string
    run: () => unknown
    disabled?: boolean
    /** Working on it: the button says `label` and takes no press. */
    busy?: boolean
  }
  /** The quiet way past, beside it. */
  export interface Later {
    label: string
    run: () => unknown
  }
  export type Mark = { app: SymbolName; tint: string } | 'bird' | 'wing'
</script>

<script lang="ts">
  // One screen of the first run: a mark, a title, a line, one thing to decide,
  // and one bar at the foot with the way on.
  //
  // Every screen is this, on a computer and on a phone, so what is learned on
  // the first holds to the last: the answer is in the middle, the way on is
  // bottom right, Back is bottom left. The bar never moves as the middle
  // changes, and on a phone it stays above the keyboard.
  //
  // The first screen of all (`sky`) stands on a dawn, with the way on under its
  // words: there is nothing to decide on it, so there is no bar to look for.
  //
  // Enter goes on, as in any form. See docs/plans/onboarding.md.

  import type { Snippet } from 'svelte'
  import { back as backs, phone } from '../../lib/phone/phone.svelte'
  import { windowSky } from '../../lib/shell/window-sky.svelte'
  import Logo from '../ui/Logo.svelte'
  import Symbol from '../ui/Symbol.svelte'

  let {
    mark,
    title,
    line = null,
    wide = false,
    sky = false,
    next = null,
    later = null,
    onback = null,
    at = null,
    of = null,
    error = null,
    children,
    under,
  }: {
    mark: Mark
    title: string
    line?: string | null
    /** For a grid of choices, which needs the room. */
    wide?: boolean
    /** The hello: on a dawn, `next` under the words. */
    sky?: boolean
    next?: Next | null
    later?: Later | null
    onback?: (() => unknown) | null
    /** Which screen this is, of how many: the dots. */
    at?: number | null
    of?: number | null
    error?: string | null
    children?: Snippet
    /** Quiet words under the choice. */
    under?: Snippet
  } = $props()

  let heading = $state<HTMLElement>()

  // Each screen starts at its title, for a screen reader and the keyboard --
  // unless it has a field, which takes the focus itself.
  $effect(() => {
    void title
    if (!heading?.closest('form')?.querySelector('[data-first]')) heading?.focus()
  })

  $effect(() => {
    if (sky) return windowSky.raise('dawn')
  })

  // Android's back button is this Back.
  $effect(() => {
    if (!phone.on || !onback) return
    const go = onback
    return backs.open(() => void go())
  })

  function submit(e: Event) {
    e.preventDefault()
    if (next && !next.disabled && !next.busy) void next.run()
  }
</script>

<form
  class="stage"
  class:sky
  data-scene={sky ? 'sky' : undefined}
  data-sky={sky ? 'dawn' : undefined}
  onsubmit={submit}
  novalidate
>
  <div class="scroll middle">
    <div class="column" class:wide class:alone={mark === 'bird'}>
      <div class="mark" aria-hidden="true">
        {#if mark === 'bird' || mark === 'wing'}
          <Logo size={sky ? 84 : mark === 'bird' ? 64 : 48} tile />
        {:else}
          <span class="tile" style:--tint={mark.tint}><Symbol name={mark.app} size={28} /></span>
        {/if}
      </div>
      <h1 tabindex="-1" bind:this={heading}>{title}</h1>
      {#if line}<p class="line">{line}</p>{/if}
      {#if sky && next}
        <button type="submit" class="btn btn-primary hello" disabled={next.disabled || next.busy}>
          {next.label}
        </button>
      {/if}
      <div class="choice">{@render children?.()}</div>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if under}<div class="under">{@render under()}</div>{/if}
    </div>
  </div>

  {#if !sky && (next || later || onback)}
    <footer>
      <div class="side">
        {#if onback}<button type="button" class="btn" onclick={() => void onback?.()}>Back</button
          >{/if}
      </div>
      {#if at !== null && of !== null}
        <div
          class="dots"
          role="progressbar"
          aria-label="Setup"
          aria-valuemin="1"
          aria-valuemax={of}
          aria-valuenow={at + 1}
        >
          {#each { length: of } as _, i (i)}<i class:on={i === at} class:past={i < at}></i>{/each}
        </div>
      {/if}
      <div class="side end">
        {#if later}
          <button type="button" class="btn" onclick={() => void later.run()}>{later.label}</button>
        {/if}
        {#if next}
          <button type="submit" class="btn btn-primary" disabled={next.disabled || next.busy}>
            {next.label}
          </button>
        {/if}
      </div>
    </footer>
  {/if}
</form>

<style>
  .stage {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg);
  }
  .middle {
    display: flex;
    flex: 1;
    min-height: 0;
    padding: calc(var(--topbar-h) + var(--sp-4)) var(--sp-6) var(--sp-8);
  }
  /* The mark and title stand in one place from screen to screen, whatever is
     under them; only a screen of nothing else (`alone`) is centred. */
  .column {
    width: min(440px, 100%);
    margin: clamp(0px, 9vh, 96px) auto auto;
  }
  .column.alone {
    margin: auto;
  }
  .column.wide {
    width: min(760px, 100%);
  }

  .mark {
    display: flex;
    justify-content: center;
  }
  .tile {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: var(--radius-xl);
    background: color-mix(in srgb, var(--tint) 14%, transparent);
    color: var(--tint);
  }
  h1 {
    margin: var(--sp-5) 0 0;
    font-size: var(--text-2xl);
    font-weight: 600;
    letter-spacing: var(--track-title);
    line-height: var(--leading-tight);
    text-align: center;
    text-wrap: balance;
    outline: none;
  }
  .line {
    max-width: 46ch;
    margin: var(--sp-3) auto 0;
    color: var(--fg-muted);
    font-size: var(--text-md);
    line-height: var(--leading-snug);
    text-align: center;
    text-wrap: balance;
  }
  .choice {
    margin-top: var(--sp-8);
  }
  .choice:empty {
    display: none;
  }
  .error {
    margin: var(--sp-4) 0 0;
    text-align: center;
  }
  .under {
    margin-top: var(--sp-5);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    text-align: center;
  }

  .stage.sky {
    background: var(--scene);
  }
  .sky .column.alone {
    width: min(520px, 100%);
  }
  .sky h1 {
    margin-top: var(--sp-6);
    font-size: var(--text-3xl);
    letter-spacing: -0.025em;
  }
  .sky .line {
    max-width: 40ch;
    font-size: var(--text-prose);
    line-height: 1.5;
  }
  .hello {
    display: flex;
    margin: var(--sp-8) auto 0;
    height: 44px;
    padding: 0 var(--sp-6);
    border-radius: var(--radius-lg);
    font-size: var(--text-md);
    font-weight: 600;
  }
  .hello ~ .choice {
    margin-top: var(--sp-4);
  }
  /* The one entrance in the app that is more than a fade: each line a little
     after the one above it, once. */
  @media (prefers-reduced-motion: no-preference) {
    .sky .column > :global(*) {
      animation: arrive 520ms var(--ease) backwards;
    }
    .sky .column > :global(:nth-child(2)) {
      animation-delay: 90ms;
    }
    .sky .column > :global(:nth-child(3)) {
      animation-delay: 160ms;
    }
    .sky .column > :global(:nth-child(n + 4)) {
      animation-delay: 230ms;
    }
  }
  @keyframes arrive {
    from {
      opacity: 0;
      translate: 0 10px;
    }
  }

  footer {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--sp-4);
    padding: var(--sp-4) var(--sp-6);
    border-top: 1px solid var(--border);
  }
  .side {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--sp-2);
  }
  .end {
    justify-content: flex-end;
  }
  footer .btn {
    min-width: 88px;
    justify-content: center;
  }
  .dots {
    display: flex;
    gap: 6px;
  }
  .dots i {
    width: 6px;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--border-strong, var(--border));
    transition:
      width var(--fast) var(--ease),
      background var(--fast) var(--ease);
  }
  .dots .past {
    background: var(--fg-faint);
  }
  .dots .on {
    width: 18px;
    background: var(--accent);
  }

  /* A phone: the frame is the screen, the bar is above the thumb and above
     the keyboard, and the filled button has the width of what Back leaves. */
  :global([data-phone]) .middle {
    padding: calc(var(--safe-top) + var(--topbar-h) + var(--sp-2))
      calc(var(--safe-right) + var(--sp-5)) var(--sp-6) calc(var(--safe-left) + var(--sp-5));
  }
  :global([data-phone]) h1 {
    font-size: var(--text-xl);
  }
  :global([data-phone]) .sky h1 {
    font-size: var(--text-2xl);
  }
  :global([data-phone]) .hello {
    width: 100%;
    height: 50px;
    justify-content: center;
  }
  :global([data-phone]) .choice {
    margin-top: var(--sp-6);
  }
  :global([data-phone]) footer {
    flex-wrap: wrap;
    gap: var(--sp-3);
    padding: var(--sp-3) calc(var(--safe-right) + var(--sp-4))
      calc(var(--safe-bottom) + var(--sp-3)) calc(var(--safe-left) + var(--sp-4));
  }
  :global([data-phone]) .dots {
    order: -1;
    flex: 1 0 100%;
    justify-content: center;
  }
  :global([data-phone]) .side:not(.end) {
    flex: none;
  }
  :global([data-phone]) footer .btn {
    min-height: 44px;
  }
  :global([data-phone]) footer .btn-primary {
    flex: 1;
  }
</style>

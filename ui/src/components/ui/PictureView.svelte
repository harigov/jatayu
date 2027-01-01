<script lang="ts">
  // A picture over the whole screen: see `lib/ui/pictures.svelte.ts`, which
  // is how to show one. Two fingers or two taps look closer, a drag moves
  // about in it, a swipe goes to the next, a drag down or the cross puts it
  // away, and one tap takes the bars off it.

  import { closesOnBack } from '../../lib/phone/phone.svelte'
  import { trapFocus } from '../../lib/ui/focus'
  import { pictures } from '../../lib/ui/pictures.svelte'
  import { pictureGestures } from '../../lib/ui/zoom'
  import IconButton from './IconButton.svelte'

  let picture = $state<HTMLImageElement | null>(null)
  let backdrop = $state<HTMLElement | null>(null)
  /** The bars are out of the way. */
  let bare = $state(false)

  const many = $derived(pictures.list.length > 1)
  const first = $derived(pictures.at === 0)
  const last = $derived(pictures.at === pictures.list.length - 1)

  closesOnBack(
    () => pictures.open,
    () => pictures.close(),
  )
  $effect(() => {
    if (!pictures.open) bare = false
  })

  function key(e: KeyboardEvent) {
    if (!pictures.open || e.defaultPrevented) return
    if (e.key === 'Escape') pictures.close()
    else if (e.key === 'ArrowRight') pictures.go(1)
    else if (e.key === 'ArrowLeft') pictures.go(-1)
    else return
    // Nor whatever it stands over: a sheet's Escape, a page's arrows.
    e.preventDefault()
    e.stopPropagation()
  }
</script>

<svelte:window onkeydowncapture={key} />

{#if pictures.shown}
  <div bind:this={backdrop} class="backdrop"></div>
  <div
    class="view"
    class:bare
    role="dialog"
    aria-modal="true"
    aria-label={pictures.shown.alt || 'Picture'}
    use:trapFocus
  >
    <div
      class="stage"
      use:pictureGestures={{
        picture: () => picture,
        key: pictures.at,
        next: last ? null : () => pictures.go(1),
        prev: first ? null : () => pictures.go(-1),
        close: () => pictures.close(),
        tap: () => (bare = !bare),
        behind: () => backdrop,
      }}
    >
      <img
        bind:this={picture}
        src={pictures.shown.src}
        alt={pictures.shown.alt ?? ''}
        draggable="false"
      />
    </div>
    <div class="bar">
      <IconButton icon="close" label="Close" onclick={() => pictures.close()} />
      {#if many}
        <span class="count">{pictures.at + 1} of {pictures.list.length}</span>
        <IconButton
          icon="chevron"
          class="back"
          label="Previous picture"
          disabled={first}
          onclick={() => pictures.go(-1)}
        />
        <IconButton
          icon="chevron"
          label="Next picture"
          disabled={last}
          onclick={() => pictures.go(1)}
        />
      {/if}
    </div>
  </div>
{/if}

<style>
  /* Dark whatever the theme, as every viewer here is: a picture is judged
     against it. The file viewer's own literals. Over a sheet's questions, and
     under what is said about the application itself. */
  .backdrop,
  .view {
    position: fixed;
    inset: 0;
    z-index: 75;
  }
  .backdrop {
    background: rgb(14 13 16);
    animation: ky-fade-in var(--fast) var(--ease);
  }
  .view {
    color: #f2f1ee;
    outline: none;
  }
  .stage {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }
  img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    /* A transparent picture is drawn on what it was most likely made for. */
    background: #ffffff;
    user-select: none;
    -webkit-user-drag: none;
  }
  .bar {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    padding: calc(var(--safe-top) + 4px) calc(var(--safe-right) + 8px) 12px
      calc(var(--safe-left) + 8px);
    background: linear-gradient(rgb(14 13 16 / 0.72), rgb(14 13 16 / 0));
    transition: opacity var(--fast) var(--ease);
  }
  .bare .bar {
    opacity: 0;
    pointer-events: none;
  }
  .count {
    flex: 1;
    text-align: center;
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  .bar :global(.icon-button) {
    color: inherit;
  }
  .bar :global(.icon-button:hover:not(:disabled)) {
    background: rgb(255 255 255 / 0.12);
    color: inherit;
  }
  .bar :global(.back .icon) {
    transform: scaleX(-1);
  }
</style>

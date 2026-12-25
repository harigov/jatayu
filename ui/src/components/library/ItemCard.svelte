<script lang="ts">
  import { isContactShelf, lateness } from '../../lib/library/keepintouch'
  import { library } from '../../lib/library/library.svelte'
  import { ratingLabel, ratingTitle } from '../../lib/ui/rating'
  import type { Item, KindInfo } from '../../lib/types'
  import Avatar from '../ui/Avatar.svelte'
  import Cover from './Cover.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'

  let {
    item,
    kind,
    ratio,
    drawn,
    cell,
    selected = false,
    onopen,
    onmenu,
  }: {
    item: Item
    /** The shelf it is on: its colour, its emoji and its verbs. */
    kind: KindInfo | null
    /**
     * The frame every card in this grid is drawn in.
     *
     * Passed in rather than derived per card, deliberately: see
     * `coverRatio`. One grid, one ratio, so the titles share a baseline.
     */
    ratio: string
    /** The cover's longer side on screen, in CSS pixels, so a scaled-down
     *  copy can be drawn: see `Cover`'s own `drawn`. */
    drawn?: number
    /** The card's width, which a person's round picture is sized by. */
    cell: number
    selected?: boolean
    onopen: () => void
    /**
     * A right-click anywhere on the card. Built by the view rather than
     * here, because the menu's last item raises a confirmation dialog and
     * that belongs to whatever is drawing the grid.
     */
    onmenu?: (event: MouseEvent) => void
  } = $props()

  const color = $derived(kind?.color ?? 'var(--accent)')
  const person = $derived(isContactShelf(kind))

  const due = $derived.by(() => {
    const p = library.dueOf(item.id)
    return p && p.daysOver >= -7 ? p : null
  })

  const progress = $derived(
    item.progress && item.progress.total
      ? Math.min(Math.max(item.progress.position / item.progress.total, 0), 1)
      : null,
  )
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="card"
  class:selected
  class:person
  style="--tint: {color}; --ratio: {ratio}"
  oncontextmenu={onmenu}
>
  <button class="hit" data-row={item.id} onclick={onopen} aria-label={item.title}>
    <div class="art">
      {#if person}
        <span class="face">
          {#if item.cover}
            <span class="photo">
              <Cover blob={item.cover} title={item.title} {color} ratio="1 / 1" {drawn} />
            </span>
          {:else}
            <Avatar name={item.title} size={Math.round(cell * 0.72)} />
          {/if}
        </span>
      {:else}
        <Cover blob={item.cover} title={item.title} symbol={kind?.icon} {color} {ratio} {drawn} />
      {/if}

      {#if item.status === 'active' && !person}
        <!-- Only what is under way says so on its cover: on a shelf of forty
             the question is "which of these am I in the middle of", and that
             has to be answerable without reading. -->
        <span class="chip">
          {library.label(kind, item.status)}
        </span>
      {/if}

      {#if item.files.length > 0}
        <!-- It holds a file to read, which is what the progress bar below is
             measuring: the same corner on every shelf. -->
        <span class="filed" role="img" aria-label="Has a file to read">
          <Icon name="file" size={11} weight={2} />
        </span>
      {/if}

      {#if progress !== null}
        <div class="bar" aria-hidden="true"><span style="width: {progress * 100}%"></span></div>
      {/if}
    </div>

    <div class="text">
      <span class="title">{item.title}</span>
      {#if due}
        <!-- Only on a shelf of people with a frequency, and only once it is
             near: "due in 40 days" on every card is noise. -->
        <span class="due" class:late={due.daysOver > 0}>{lateness(due)}</span>
      {:else if item.creator || item.year}
        <span class="byline">
          {item.creator}{#if item.creator && item.year}&nbsp;·&nbsp;{/if}{item.year ?? ''}
        </span>
      {/if}
    </div>
  </button>

  <div class="foot">
    {#if person}
      <!-- A person is not rated; any stars left on the card stay stored. -->
    {:else if item.rating !== null && item.rating !== undefined}
      <!-- Out of five, and no star beside it: on a card the star is a
           favorite. -->
      <span class="score" role="img" aria-label={ratingTitle(item.rating)}
        >{ratingLabel(item.rating)}<span class="of"> / 5</span></span
      >
    {:else if item.external.length > 0}
      <!-- Somebody else's score, drawn faintly, so an unrated card is not a
           blank row -- and so the two are never mistaken for each other. -->
      <span class="score external" title="Rating from {item.external[0]!.source}"
        >{ratingLabel(item.external[0]!.score)}<span class="of"> / 5</span></span
      >
    {/if}
    <span class="spacer"></span>
    <IconButton
      icon="star"
      label={item.favourite ? 'Remove from favorites' : 'Add to favorites'}
      size="small"
      class="fave"
      on={item.favourite}
      filled={item.favourite}
      onclick={() => void library.toggleFavourite(item.id)}
    />
  </div>
</div>

<style>
  /* Every card in a grid is one height, so that the grid can be drawn a
     window at a time (`library-grid.ts`): the cover, two lines of title, a
     byline and the stars. An unseen sizer holds that height, and what a card
     does not have is left empty under it rather than between its lines. */
  .card {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto auto 1fr;
    min-width: 0;
    --byline-line: 16px;
  }
  .card::after {
    content: '';
    grid-area: 1 / 1 / -1 / 2;
    /* The frame's height is its width over its ratio, and a padding's
       percentage is of the width. */
    padding-top: calc(100% / (var(--ratio)) + var(--sp-2) + 40px + 1px + var(--byline-line) + 22px);
    pointer-events: none;
  }
  .hit {
    grid-area: 1 / 1;
  }
  .foot {
    grid-area: 2 / 1;
  }

  .hit {
    display: block;
    width: 100%;
    text-align: left;
    border-radius: var(--radius-sm);
    padding: 0;
  }
  .hit:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }

  .art {
    position: relative;
    /* The lift on hover is the whole of the grid's interaction feedback, so
       it is worth a real shadow rather than a border change.

       No shadow at rest, though. WebKitGTK redraws a blurred shadow for
       every card in view on every frame of a scroll: with five hundred
       books it held scrolling at ~35 ms a frame in the dark theme and ~51 ms
       in the light one (which stacks two), against ~16 ms without. Only the
       hovered and selected cards carry one, and the cover's own inset edge
       (see `Cover.svelte`) still gives a pale jacket its boundary. */
    transition:
      transform var(--med) var(--ease),
      box-shadow var(--med) var(--ease);
    border-radius: var(--radius-sm);
  }
  .card:not(.person):hover .art {
    transform: translateY(-3px);
    box-shadow: var(--shadow);
  }
  .person:hover .art {
    background: var(--bg-hover);
  }
  .selected .art {
    box-shadow:
      0 0 0 2px var(--fg-muted),
      var(--shadow);
  }

  .chip,
  .filed {
    position: absolute;
    top: var(--sp-2);
    color: var(--fg);
    background: var(--float);
  }
  .chip {
    left: var(--sp-2);
    max-width: calc(100% - var(--sp-4));
    padding: 2px 6px;
    border-radius: var(--radius-xs);
    font-size: var(--text-2xs);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .filed {
    right: var(--sp-2);
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
  }

  .bar {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: rgb(0 0 0 / 0.28);
    border-radius: 0 0 var(--radius-sm) var(--radius-sm);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--tint);
    transition: width var(--med) var(--ease);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: var(--sp-2) 2px 0;
    min-width: 0;
  }
  .title {
    font-size: var(--text-base);
    font-weight: 500;
    line-height: 20px;
    color: var(--fg);
    /* Two lines, then ellipsis. One is too few for a real book title and
       three lets a long one push its neighbours' baselines out of line. */
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .due,
  .byline {
    font-size: var(--text-xs);
    line-height: var(--byline-line);
    color: var(--fg-subtle);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .due.late {
    color: var(--danger);
    font-weight: 500;
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    height: 22px;
    padding: 0 2px;
  }
  .spacer {
    flex: 1;
  }
  .score {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: var(--text-xs);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    color: var(--fg-muted);
  }
  .external,
  .of {
    color: var(--fg-subtle);
    font-weight: 400;
  }

  /* A person: a round picture in the middle of the card's frame. */
  .face {
    display: grid;
    place-items: center;
    aspect-ratio: var(--ratio);
  }
  .photo {
    display: block;
    width: 72%;
    overflow: hidden;
    border-radius: 50%;
  }
  .person .text {
    text-align: center;
  }
  .person .foot {
    justify-content: center;
  }
  .person .foot .spacer {
    display: none;
  }

  /* The margins keep the card's foot the height of its stars: the grid's
     lines are measured, and a button must not stretch them. */
  .card :global(.fave) {
    margin: -3px -4px -3px 0;
    color: var(--fg-subtle);
    /* Hidden until wanted: a grid with forty grey stars in it reads as forty
       things you have already rated. */
    opacity: 0;
    transition: opacity var(--fast) var(--ease);
  }
  .card:hover :global(.fave),
  .card :global(.fave:focus-visible),
  .card :global(.fave.on) {
    opacity: 1;
  }
  .card :global(.fave.on),
  .card :global(.fave:hover) {
    color: var(--star);
  }

  /* A phone has no hover, and a hollow star on every card would be forty
     things to read: only a favorite has one, and the rest are starred from
     the item's page or its long-press menu. The lift on hover would stick to
     whichever card was pressed last. */
  :global([data-phone]) .card :global(.fave) {
    margin: -5px -5px -5px 0;
  }
  :global([data-phone]) .card :global(.fave:not(.on)) {
    display: none;
  }
  :global([data-phone]) .card {
    --byline-line: 18px;
  }
  :global([data-phone]) .due,
  :global([data-phone]) .byline,
  :global([data-phone]) .chip {
    font-size: var(--text-sm);
  }
  :global([data-phone]) .card:hover .art {
    transform: none;
  }

  /* A person's ring goes round them, not round the square they stand in. */
  .person.selected .art {
    box-shadow: none;
  }
  .person.selected .face > :global(*) {
    border-radius: 50%;
    outline: 2px solid var(--fg-muted);
    outline-offset: 3px;
  }

  /* And no ring left on the card last opened. */
  :global([data-phone]) .selected .art {
    box-shadow: none;
  }
  :global([data-phone]) .person.selected .face > :global(*) {
    outline: 0;
  }
</style>

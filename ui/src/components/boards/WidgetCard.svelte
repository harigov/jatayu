<script lang="ts">
  // The frame every widget is drawn in: a heading, and the handles for
  // moving, sizing and removing it.
  //
  // The handles appear only while the page is being arranged. A dashboard is
  // read far more often than it is edited, and a permanent row of grips and
  // crosses on every card turns a page you glance at into a form you have to
  // pick your way through. Everything the handles do is also on the card's
  // right-click menu, which is available whether or not the page is in edit
  // mode -- the same arrangement every list in this application uses, and the
  // reason none of this is mouse-only.
  //
  // Dragging is native HTML drag-and-drop rather than pointer maths. It is
  // the shape the platform already knows -- a drag image, a drop cursor, an
  // escape that cancels -- and the keyboard path does not depend on it: the
  // menu's "Move earlier" and "Move later" do the same thing, which is what
  // makes this reachable without a pointer at all.

  import { APPS } from '../../lib/apps'
  import { KIND_INFO } from '../../lib/brief/brief'
  import { briefs } from '../../lib/brief/brief.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import type { Board } from '../../lib/boards/board.svelte'
  import { cardName, customCards } from '../../lib/boards/custom-cards.svelte'
  import { sceneNow, skyOf } from '../../lib/boards/sky.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { app } from '../../lib/state.svelte'
  import { SIZE_LABELS, specOf, WIDGET_SIZES, type Widget } from '../../lib/boards/dashboard'
  import { colorFor, titleOf } from '../../lib/money/stocks'
  import { stocks } from '../../lib/money/stocks.svelte'
  import { tracking } from '../../lib/trackers/tracking.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import SceneArt from './SceneArt.svelte'

  interface Props {
    widget: Widget
    /** The page it is on: every layout change goes through it. */
    board: Board
    /** Its place on the page, for "is this the first one". */
    index: number
    count: number
    /** The card whose edge the pointer is over, while something is dragged. */
    dragOver?: boolean
    /** Move earlier (-1) or later (1) among the cards drawn: the page's own
     *  `move` unless the grid hides some of its cards. */
    move?: (id: string, by: number) => void
    /** Open the editor for the custom card this one shows. */
    onedit?: () => void
    /** A finger can pick it up by a grip, while the page is being arranged. */
    grip?: boolean
    children: import('svelte').Snippet
    /** Drawn in the header, to the left of the handles. A picker, a count. */
    tools?: import('svelte').Snippet
  }

  const {
    widget,
    board,
    index,
    count,
    dragOver = false,
    move = (id: string, by: number) => board.move(id, by),
    onedit,
    grip = false,
    children,
    tools,
  }: Props = $props()

  const spec = $derived(specOf(widget.type))
  /** The brief is called what it is: this morning's, or the week's. */
  const brief = $derived(widget.type === 'brief' ? briefs.latest?.brief : null)
  const name = $derived(brief ? KIND_INFO[brief.kind].name : cardName(widget))

  // A card of somebody's own: it runs to the edges, under a heading only when
  // it was given one. While the page is being arranged it has one all the same,
  // for the handles.
  const custom = $derived(widget.type === 'custom')
  $effect(() => {
    if (custom) void customCards.ensure()
  })
  const own = $derived(custom ? customCards.get(widget.subject) : null)
  /** What it showed was deleted, here or on a device that has since said so. */
  const gone = $derived(custom && customCards.gone(widget.subject))
  $effect(() => {
    // Missing, and not yet known to be gone: it may be newer than the list.
    if (custom && customCards.ready && !own && !gone && widget.subject)
      void customCards.look(widget.subject)
  })
  const headed = $derived(!custom || board.editing || (own ? own.card.heading : gone))

  /** What the card is painted as, for the few that are. */
  const scene = $derived(sceneNow(widget.type))
  const sky = $derived(scene === 'sky' ? skyOf(widget.type) : null)

  /**
   * The app a card's title opens, or null where there is nowhere better to
   * go than the page already on screen: the cards about the Overview's own
   * things, a card on its own app's page, and the brief, which has its Read button.
   */
  const opens = $derived(
    spec.app === 'overview' || spec.app === 'assistant' || spec.app === board.section
      ? null
      : spec.app,
  )

  /**
   * The tracker a tracker card is about: the one chosen, or -- as the card
   * itself draws it -- the first, when none has been. Named in the header
   * because a heatmap with no name on it is a heatmap of nothing in
   * particular, and the choice was only ever in the context menu.
   */
  const tracker = $derived(
    spec.subject === 'tracker'
      ? ((widget.subject ? tracking.tracker(widget.subject) : null) ?? tracking.live[0] ?? null)
      : null,
  )

  /** The tracker choices, for the card menu and the chip in the header alike. */
  function trackerItems(): MenuItem[] {
    return tracking.live.map((t) => ({
      label: t.name,
      dot: t.color,
      checked: tracker?.id === t.id,
      run: () => board.retarget(widget.id, t.id),
    }))
  }

  function pickTracker(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(box.left, box.bottom + 4, trackerItems())
  }

  /** The stock a one-stock card is about, chosen or first, as for a tracker. */
  const stockRows = $derived(stocks.portfolio?.stocks ?? [])
  const stock = $derived(
    spec.subject === 'stock'
      ? (stocks.row(widget.subject) ?? stockRows[0] ?? null)?.stock
      : undefined,
  )

  function stockItems(): MenuItem[] {
    return stockRows.map((r) => ({
      label: titleOf(r.stock),
      dot: colorFor(r.stock.id, stockRows),
      checked: stock?.id === r.stock.id,
      run: () => board.retarget(widget.id, r.stock.id),
    }))
  }

  function pickStock(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(box.left, box.bottom + 4, stockItems())
  }

  function windowLabel(days: number): string {
    return days >= 365 ? 'A year' : `${days} days`
  }

  /** The window choices, for the card menu and the chip in the header alike. */
  function windowItems(): MenuItem[] {
    return (spec.windows ?? []).map((days) => ({
      label: windowLabel(days),
      checked: widget.days === days,
      run: () => board.rewindow(widget.id, days),
    }))
  }

  /** Open the window choices under the chip, rather than at the pointer. */
  function pickWindow(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(box.left, box.bottom + 4, windowItems())
  }

  function widthItems(): MenuItem[] {
    return WIDGET_SIZES.filter((s) => spec.sizes.includes(s)).map((size) => ({
      label: SIZE_LABELS[size],
      checked: widget.size === size,
      run: () => board.resize(widget.id, size),
    }))
  }

  function pickWidth(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
    menu.showAt(box.left, box.bottom + 4, widthItems())
  }

  function cardMenu(): MenuItem[] {
    return tidyMenu([
      {
        label: 'Move earlier',
        icon: 'chevron',
        disabled: index === 0,
        run: () => move(widget.id, -1),
      },
      {
        label: 'Move later',
        icon: 'chevron',
        disabled: index === count - 1,
        run: () => move(widget.id, 1),
      },
      SEP,
      !phone.on &&
        spec.sizes.length > 1 && {
          label: 'Width',
          icon: 'grid',
          items: widthItems(),
        },
      spec.subject === 'tracker' && {
        label: 'Which tracker',
        icon: 'chart',
        items: trackerItems(),
      },
      spec.subject === 'stock' && {
        label: 'Which stock',
        icon: 'chart',
        items: stockItems(),
      },
      own &&
        onedit && {
          label: 'Edit card…',
          icon: 'pencil',
          run: onedit,
        },
      spec.windows && {
        label: 'Time range',
        icon: 'calendar',
        items: windowItems(),
      },
      SEP,
      {
        label: board.editing ? 'Done arranging' : 'Arrange this page',
        icon: 'grip',
        run: () => (board.editing = !board.editing),
      },
      {
        label: 'Remove from this page',
        icon: 'close',
        danger: true,
        run: () => board.remove(widget.id),
      },
    ])
  }

  /** A right click, or a long press. A finger held on a row or on a chart
   *  means that row or that reading, not the card. */
  function askMenu(e: MouseEvent) {
    const own = '.body li, .body .plot, .body .scrubs, .body [data-sideways]'
    if (phone.on && (e.target as Element).closest(own)) {
      e.preventDefault()
      e.stopPropagation()
      return
    }
    menu.show(e, cardMenu())
  }
</script>

<section
  class="card"
  class:editing={board.editing}
  class:over={dragOver}
  class:custom
  class:headed
  data-widget={widget.id}
  data-app={spec.app}
  data-scene={scene}
  data-sky={sky}
  aria-label={name}
  style="--tint: var(--app-{spec.app}); --app: var(--app-{spec.app})"
  oncontextmenu={askMenu}
>
  {#if scene}<SceneArt {scene} {sky} />{/if}
  {#if headed}
    <header>
      {#if board.editing}
        <!-- The grip is the drag handle and says so. `draggable` is set on the
           card itself by the grid, because a drag started from a button
           inside a text field would otherwise select text instead. -->
        <span class="grip desktop-only" title="Drag to move"><Icon name="grip" size={14} /></span>
        {#if grip}
          <!-- A finger's: the grid lifts the card by it (`reorder.ts`). -->
          <span class="grip" data-grip aria-hidden="true"><Icon name="grip" size={18} /></span>
        {/if}
      {/if}
      <!-- The card's own mark, in the colour of the app it draws from -- the
         app bar's colour for that app, so a glance at the page says which
         card is mail and which is the calendar before a word is read. -->
      <span class="mark" aria-hidden="true"><Icon name={spec.icon} size={15} weight={1.8} /></span>
      <h2>
        {#if opens && !board.editing}
          <!-- The title is the way into the app the card is about. Inert while
             arranging, where a press on the card is the start of a drag. -->
          <button
            class="title-link"
            title="Open {APPS[opens].label}"
            onclick={() => void app.goTo(opens)}
          >
            {name}
          </button>
        {:else}
          {name}
        {/if}
      </h2>
      <span class="spacer"></span>
      {#if tools}<div class="tools">{@render tools()}</div>{/if}
      {#if tracker}
        <!-- Which tracker, said in the header and changeable from it: the same
           choices as the card menu's "Which tracker". -->
        <button
          class="window which"
          title="Change the tracker"
          aria-haspopup="menu"
          onclick={pickTracker}
        >
          <span class="swatch" style="background: {tracker.color}"></span>
          <span class="which-name">{tracker.name}</span>
          <span class="down"><Icon name="chevron" size={10} /></span>
        </button>
      {/if}
      {#if stock}
        <button
          class="window which"
          title="Change the stock"
          aria-haspopup="menu"
          onclick={pickStock}
        >
          <span class="swatch" style="background: {colorFor(stock.id, stockRows)}"></span>
          <span class="which-name">{stock.symbol}</span>
          <span class="down"><Icon name="chevron" size={10} /></span>
        </button>
      {/if}
      {#if spec.windows && widget.days !== null}
        <!-- The window on show, always: "who sends you the most" means
           nothing without "over what". The same choices as the card menu. -->
        <button class="window" title="Change time range" aria-haspopup="menu" onclick={pickWindow}>
          {windowLabel(widget.days)}
          <span class="down"><Icon name="chevron" size={10} /></span>
        </button>
      {/if}
      {#if board.editing}
        <div class="handles">
          <IconButton
            class="back"
            size="small"
            icon="chevron"
            label="Move earlier"
            disabled={index === 0}
            onclick={() => move(widget.id, -1)}
          />
          <IconButton
            class="fwd"
            size="small"
            icon="chevron"
            label="Move later"
            disabled={index === count - 1}
            onclick={() => move(widget.id, 1)}
          />
          {#if spec.sizes.length > 1 && widget.size === 'small'}
            <!-- A narrow card has no room for three words beside its name. -->
            <button
              class="handle on desktop-only"
              title="Width"
              aria-haspopup="menu"
              onclick={pickWidth}>{SIZE_LABELS[widget.size]}</button
            >
          {:else if spec.sizes.length > 1}
            <div class="sizes desktop-only" role="group" aria-label="Width">
              {#each WIDGET_SIZES.filter((s) => spec.sizes.includes(s)) as size (size)}
                <button
                  class="handle"
                  class:on={widget.size === size}
                  aria-pressed={widget.size === size}
                  onclick={() => board.resize(widget.id, size)}
                >
                  {SIZE_LABELS[size]}
                </button>
              {/each}
            </div>
          {/if}
          {#if own && onedit}
            <IconButton size="small" icon="pencil" label="Edit {name}" onclick={onedit} />
          {/if}
          <IconButton
            size="small"
            icon="close"
            label="Remove {name} from this page"
            danger
            onclick={() => board.remove(widget.id)}
          />
        </div>
      {/if}
    </header>
  {/if}

  <div class="body">
    {#if gone}
      <p class="lost">
        This card was deleted.
        <button class="btn btn-sm btn-outline" onclick={() => board.remove(widget.id)}>
          Remove it from this page
        </button>
      </p>
    {:else if custom && customCards.failed}
      <p class="lost">
        Can’t load this card.
        <button class="btn btn-sm btn-outline" onclick={() => void customCards.reload()}>
          Try again
        </button>
      </p>
    {:else}
      {@render children()}
    {/if}
  </div>
</section>

<style>
  .card {
    /* How far what is in the card stands from its edges: a chart that runs
       out to them (`.viz-bleed`) asks. */
    --card-x: var(--sp-5);
    --card-b: var(--sp-5);
    /* From the heading to what is under it. */
    --card-gap: var(--sp-4);
    /* Never a layer of its own (`isolation`, a `z-index`, a transform): the
       dialogs and lists opened from a card are drawn in it, and would be
       under the cards that come after. */
    position: relative;
    display: flex;
    flex-direction: column;
    /* Fills its grid slot, so every card in a row is as tall as the tallest
       one in it -- see `.slot` in `OverviewView`. */
    flex: 1;
    min-width: 0;
    padding: var(--sp-4) var(--card-x) var(--card-b);
    border: 1px solid var(--card-line);
    border-radius: var(--radius-lg);
    /* Raised off the page and nothing more, but for the few cards that are
       painted: `--scene` is theirs (`scenes.css`). Every card once wore a wash
       of its own colour across its top; a row of them was a row of coloured
       boxes, and the colour, which only says which app a card is from, was
       read before the figure on it. The mark beside the name says it now. */
    background: var(--scene, var(--bg-raised));
    /* A picture is measured from the border's outer edge, or its far side
       shows again as a thin line along the near one. */
    background-origin: border-box;
    /* The glass rim the frame's own panels wear, and nothing in a flat
       theme. Inset and unblurred on purpose: a blurred shadow on each of a
       page of cards is redrawn for every frame of a scroll in WebKitGTK
       (see `ItemCard`'s covers). */
    box-shadow: var(--card-edge);
  }

  .card[data-scene] {
    border-color: transparent;
  }
  /* Over the picture, which comes first in the card. */
  .card[data-scene] > :is(header, .body) {
    position: relative;
  }

  /* A card of somebody's own draws to the edges, so the padding is the
     heading's. Rounded on the frame itself, where nothing is over it. */
  .card.custom {
    --card-x: 0px;
    --card-b: 0px;
    padding: 0;
  }
  .card.custom header {
    margin-bottom: var(--sp-3);
    padding: var(--sp-4) var(--sp-5) 0;
  }
  .card.custom .body > :global([data-fill]) {
    border-radius: calc(var(--radius-lg) - 1px);
  }
  .card.custom.headed .body > :global([data-fill]) {
    border-top-left-radius: 0;
    border-top-right-radius: 0;
  }
  .lost {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-3);
    margin: 0;
    padding: var(--sp-2) var(--sp-5) var(--sp-5);
    color: var(--fg-muted);
    font-size: var(--text-sm);
  }

  .card.editing {
    /* A firmer outline while arranging, so the cards read as things that can
       be picked up rather than as the finished page. */
    border-color: var(--border-strong);
  }
  /* The handles take a line of their own before the name is cut for them:
     the line breaks by the name's whole length. */
  .card.editing header {
    flex-wrap: wrap;
  }
  .card.editing h2 {
    flex: 1 1 auto;
    max-width: 100%;
  }
  .card.editing .handles {
    margin-left: auto;
  }
  .card.editing .spacer {
    display: none;
  }

  /* Where a dragged card would land. A ring rather than a shifted layout:
     re-flowing the whole grid under the pointer makes the target move. */
  .card.over {
    box-shadow:
      inset 0 0 0 2px var(--accent),
      var(--card-edge);
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-height: 28px;
    margin-bottom: var(--card-gap);
  }

  /* The card's mark: its icon in its app's colour, bare. */
  .mark {
    display: grid;
    flex: none;
    place-items: center;
    width: 18px;
    height: 18px;
    color: var(--tint);
  }

  /* A heading that reads as one: the card's name at body size in the text
     colour. It was the faint small capitals the sidebar's section labels
     use, which on a page of nothing but cards left every card's name the
     quietest thing on it. */
  h2 {
    margin: 0;
    color: var(--fg);
    font-size: var(--text-base);
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .spacer {
    flex: 1;
  }

  .grip {
    display: grid;
    place-items: center;
    color: var(--fg-faint);
    cursor: grab;
  }

  .window {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 3px;
    height: var(--ctl-sm);
    margin-right: calc(var(--sp-1) * -1);
    padding: 0 var(--sp-2);
    border-radius: var(--radius-pill);
    color: var(--fg-subtle);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
  /* The tracker's chip: its colour as a dot, and a name that gives way
     before the card's own title does. */
  .which {
    min-width: 0;
    max-width: 11rem;
    gap: var(--sp-1);
  }
  .which-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .swatch {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .title-link {
    padding: 0;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .title-link:hover {
    text-decoration: underline;
    text-decoration-color: var(--fg-faint);
    text-underline-offset: 3px;
  }
  .window:hover {
    background: var(--bg-hover);
    color: var(--fg-muted);
  }
  /* The icon set's one chevron points right; a menu opens downwards. */
  .down {
    display: grid;
    place-items: center;
    rotate: 90deg;
  }

  .tools,
  .handles {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  /* A width, said in a word; the arrows and the cross are `IconButton`s. */
  .handle {
    height: 26px;
    padding: 0 var(--sp-2);
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    font-size: var(--text-xs);
    font-weight: 500;
    white-space: nowrap;
  }
  .handle:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .handle.on {
    background: var(--bg-active);
    color: var(--fg);
  }

  .sizes {
    display: flex;
    gap: 2px;
    margin: 0 var(--sp-2);
  }

  /* A chevron pointing back. The icon set has one direction and this is the
     same trick the entry list's week arrows use. */
  .handles :global(.back > svg) {
    rotate: 180deg;
  }

  .body {
    flex: 1;
    min-width: 0;
  }
  /* A card whose chart runs along its foot fills the height its row gives it,
     so the chart is at the foot however tall the card beside it is. */
  .body:has(> :global([data-fill])) {
    display: flex;
    flex-direction: column;
  }
  .body > :global([data-fill]) {
    flex: 1;
  }
  /* A card that is one figure -- due today, on now -- holds it halfway down
     rather than at the top: stretched to the height of a long list beside
     it, it read as a line over an empty card -- and larger. `StatTile` marks itself a
     figure for this, rather than this knowing its class name. */
  .body:has(> :global([data-figure]:only-child)) {
    --figure-size: var(--text-3xl);
    display: flex;
    flex-direction: column;
    justify-content: center;
  }

  /* A phone: a column of cards, each a little less padded so the figures in
     it have the room, and no drag handle or width choice -- one card is the
     whole width -- but the arrows and the cross, which move and remove a
     card by tap, a size a fingertip can hit. */
  :global([data-phone]) .card {
    --card-x: var(--sp-4);
    --card-b: var(--sp-4);
    --card-gap: var(--sp-3);
    padding-top: var(--sp-4);
  }
  :global([data-phone]) .window {
    height: 32px;
    padding: 0 var(--sp-3);
    font-size: var(--text-sm);
  }
  :global([data-phone]) .handles {
    gap: var(--sp-1);
  }
  /* A finger's width, without making the header any taller. */
  :global([data-phone]) .grip {
    margin: -10px 0 -10px -12px;
  }
  /* One column: earlier is up and later is down. */
  :global([data-phone]) .handles :global(.back > svg) {
    rotate: -90deg;
  }
  :global([data-phone]) .handles :global(.fwd > svg) {
    rotate: 90deg;
  }
</style>

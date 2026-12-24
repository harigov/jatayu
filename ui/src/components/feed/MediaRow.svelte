<script lang="ts">
  // One thing to read, hear or watch, as a row of the Feed's queues: a mark
  // for what it is, its title over a few facts, and its buttons.
  //
  // Use it for Up Next, In progress, History and anything like them. Not for
  // a story in a list to be read through (`StoryList`) or a recommendation,
  // which says why it was picked. What is under the title and what the
  // buttons are is each screen's own, with its styles; a screen that changes
  // the row's own parts reaches them through `:global` from its list.

  import type { Snippet } from 'svelte'
  import type { HTMLLiAttributes } from 'svelte/elements'
  import type { IconName } from '../../lib/icons'
  import Icon from '../ui/Icon.svelte'

  let {
    icon,
    kind,
    title,
    tip,
    titleClass,
    onopen,
    ontitlekey,
    class: state,
    lead,
    under,
    controls,
    ...rest
  }: {
    icon: IconName
    /** What the mark means, for a screen reader and the tooltip. */
    kind: string
    title: string
    /** The title's tooltip. */
    tip: string
    titleClass?: string | false
    onopen: () => unknown
    ontitlekey?: (e: KeyboardEvent) => void
    /** Classes of the row beside `entry list-row`. */
    class?: (string | false)[]
    /** Before the mark: a handle to drag by. */
    lead?: Snippet
    /** Under the title: the facts, and how far along. */
    under: Snippet
    controls: Snippet
  } & Omit<HTMLLiAttributes, 'class' | 'title'> = $props()
</script>

<li class={['entry', 'list-row', state]} {...rest}>
  {@render lead?.()}
  <span class="mode" role="img" aria-label={kind}>
    <Icon name={icon} size={18} />
  </span>

  <div class="text">
    <button class={['title', titleClass]} title={tip} onclick={onopen} onkeydown={ontitlekey}>
      {title}
    </button>
    {@render under()}
  </div>

  <div class="controls">
    {@render controls()}
  </div>
</li>

<style>
  /* The shared `.list-row` card; what is here is the row's own layout. */
  .entry {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3);
    cursor: default;
  }
  .mode {
    flex: none;
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: var(--radius);
    background: var(--bg-sunken);
    color: var(--fg-muted);
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    width: fit-content;
    max-width: 100%;
    text-align: left;
    font-size: var(--text-base);
    font-weight: 600;
    line-height: 1.3;
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .title:hover {
    color: var(--accent);
  }

  .controls {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
  }
  /* The row's small controls: quiet until the row is under the pointer or
     holds focus, and never out of the tab order. */
  .controls :global(.icon-button:not(:disabled)) {
    opacity: 0.55;
  }
  .entry:hover .controls :global(.icon-button:not(:disabled)),
  .entry:focus-within .controls :global(.icon-button:not(:disabled)) {
    opacity: 1;
  }

  /* A phone: the controls are always at full strength, there being no pointer
     to bring them up. */
  :global([data-phone]) .title {
    padding: 7px 0;
  }
  :global([data-phone]) .controls :global(.icon-button:not(:disabled)) {
    opacity: 1;
  }
</style>

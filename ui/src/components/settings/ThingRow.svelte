<script lang="ts">
  // One of a list of things that were made -- a template, a skill -- as a row
  // of a card: its name, one quiet line, a word or a switch, and its ⋯.
  // Pressing the words opens it; everything else that can be done to it is in
  // the menu, which a right-click raises too. Goes in a `ul.set-list`.

  import type { Snippet } from 'svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import type { MenuItem } from '../../lib/ui/menu'
  import IconButton from '../ui/IconButton.svelte'

  let {
    name,
    hint,
    meta,
    off = false,
    onopen,
    items,
    control,
    children,
  }: {
    name: string
    hint?: string | null
    /** A few words at the right: where it is used. */
    meta?: string | null
    /** Not in use: its words are quieter. */
    off?: boolean
    onopen?: () => unknown
    items?: () => MenuItem[]
    /** A switch, before the ⋯. */
    control?: Snippet
    /** What is shown under the row when asked for. */
    children?: Snippet
  } = $props()

  const show = (e: MouseEvent) => items && menu.show(e, items())
</script>

<li class="thing" class:off oncontextmenu={items ? show : undefined}>
  <div class="line">
    <svelte:element
      this={onopen ? 'button' : 'div'}
      type={onopen ? 'button' : undefined}
      class="words"
      role={onopen ? 'button' : undefined}
      onclick={onopen}
    >
      <span class="name">{name}</span>
      {#if hint}<span class="hint">{hint}</span>{/if}
    </svelte:element>
    {#if meta}<span class="meta">{meta}</span>{/if}
    {@render control?.()}
    {#if items}
      <IconButton icon="more" label="More, for {name}" size="small" menu onclick={show} />
    {:else}
      <span class="nothing" aria-hidden="true"></span>
    {/if}
  </div>
  {@render children?.()}
</li>

<style>
  li.thing {
    display: block;
    padding: var(--sp-2) var(--set-inset, var(--sp-4));
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    min-height: 40px;
  }
  .words {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    min-width: 0;
    align-self: stretch;
    text-align: left;
  }
  button.words {
    cursor: pointer;
  }
  /* The fill hangs outside the words, which keep the card's own edge. */
  button.words:hover {
    border-radius: var(--radius-sm);
    background: var(--bg-hover);
    box-shadow: 0 0 0 6px var(--bg-hover);
  }
  .name {
    font-size: var(--text-base);
    font-weight: 500;
    line-height: var(--leading-snug);
    color: var(--fg);
    overflow-wrap: anywhere;
  }
  .off .name {
    color: var(--fg-muted);
  }
  .hint {
    overflow: hidden;
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    color: var(--fg-subtle);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    flex: none;
    max-width: 40%;
    font-size: var(--text-sm);
    color: var(--fg-subtle);
    text-align: right;
  }
  /* A phone is narrow enough that one line would cut most of them. */
  :global([data-phone]) .hint {
    white-space: normal;
  }
  .nothing {
    flex: none;
    width: 28px;
  }
  :global([data-phone]) li :global(.icon-button) {
    width: 44px;
    height: 44px;
  }
  :global([data-phone]) .nothing {
    width: 44px;
  }
</style>

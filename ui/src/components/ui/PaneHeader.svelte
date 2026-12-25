<script lang="ts">
  // The line over a page or a pane beside a pointer: its name, a few words
  // under it, and sometimes a button.
  //
  // `heading` says it is the pane's own heading (an `h1` in a `header`, hidden
  // on a phone, level with a list beside it); without it, it is a list's
  // label in the Feed's manner, which the screen draws only off a phone. Not
  // for a header that is edited in place, carries menus, or wraps to a second
  // line: those write their own with `.pane-titles`, `.pane-title` and
  // `.pane-sub` from `app.css`.

  import type { Snippet } from 'svelte'
  import type { IconName } from '../../lib/icons'
  import Icon from './Icon.svelte'

  let {
    title,
    sub,
    icon,
    heading = false,
    children,
  }: {
    title: string
    sub?: string
    /** A mark before the title. */
    icon?: IconName
    heading?: boolean
    /** What sits at the right. */
    children?: Snippet
  } = $props()
</script>

{#if heading}
  <header class="top desktop-only">
    <div class="pane-titles">
      <h1 class="pane-title">
        {#if icon}<Icon name={icon} size={15} />{/if}{icon ? ' ' : ''}{title}
      </h1>
      {#if sub}<span class="pane-sub">{sub}</span>{/if}
    </div>
    {@render children?.()}
  </header>
{:else}
  <div class="top">
    <div class="pane-titles">
      <span class="pane-title">{title}</span>
      {#if sub}<span class="pane-sub">{sub}</span>{/if}
    </div>
    {@render children?.()}
  </div>
{/if}

<style>
  .pane-title :global(.icon) {
    display: inline-block;
    margin-right: 2px;
    vertical-align: -2px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    flex: none;
  }
  header.top {
    justify-content: space-between;
    height: var(--header-h);
    padding: 0 var(--page-end, var(--page-pad)) 0 var(--page-pad);
  }
  div.top {
    min-height: var(--header-h);
    padding: var(--sp-2) var(--page-end, var(--page-pad)) var(--sp-1) var(--page-pad);
  }
</style>

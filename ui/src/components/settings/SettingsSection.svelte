<script lang="ts">
  // One section of a settings page: a title, and a card of rows under it with
  // a line between each. The rows are the components beside this one; anything
  // else goes in a `.set-pad`. See docs/plans/settings.md.

  import type { Snippet } from 'svelte'
  import InfoTip from '../ui/InfoTip.svelte'

  let {
    title,
    note,
    info,
    aside,
    plain = false,
    children,
  }: {
    title: string
    /** One line under the title. Most sections need none. */
    note?: string
    /** The (i): what the section is about, in a few sentences. */
    info?: string
    /** At the right of the title: "Add account", a count. */
    aside?: Snippet
    /** Without the card, for what draws its own: a grid of themes, a list of cards. */
    plain?: boolean
    children: Snippet
  } = $props()

  const id = $props.id()
</script>

<section class="set-section" aria-labelledby={id} data-section={title}>
  <header class="set-head">
    <h3 {id}>{title}</h3>
    {#if info}<InfoTip text={info} label={title} />{/if}
    {#if aside}<span class="set-aside">{@render aside()}</span>{/if}
  </header>
  {#if note}<p class="set-note">{note}</p>{/if}
  {#if plain}{@render children()}{:else}<div class="set-card">{@render children()}</div>{/if}
</section>

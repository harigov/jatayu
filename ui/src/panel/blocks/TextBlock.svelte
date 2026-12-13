<script lang="ts">
  // A paragraph, perhaps headed: a description, an agenda, a summary, the
  // message the assistant asked. Written as markdown, as a reply is.
  // `context` is what the assistant wrote around its question: a thought to
  // a line, so each line is drawn as a paragraph, quieter than the question
  // that is the card's title.
  import Markdown from '../Markdown.svelte'
  import { contextMarkup } from '../cards'
  import type { PanelBlock } from '../panel'

  let {
    block,
    context = false,
  }: { block: Extract<PanelBlock, { type: 'text' }>; context?: boolean } = $props()

  const text = $derived(context ? contextMarkup(block.text) : block.text)
</script>

<section class="text" class:context>
  {#if block.heading}<h3 class="pc-label">{block.heading}</h3>{/if}
  <Markdown {text} />
</section>

<style>
  .text :global(.md) {
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
    color: var(--fg);
  }

  .context :global(.md) {
    line-height: 1.45;
    color: var(--fg-muted);
  }

  .context :global(.md > * + *) {
    margin-top: 0.55em;
  }

  /* A label over a short list (a day's plan): the label reads as one. */
  .context :global(.md strong) {
    color: var(--fg);
  }

  .context :global(.md ul),
  .context :global(.md ol) {
    padding-left: 1.1em;
  }
</style>

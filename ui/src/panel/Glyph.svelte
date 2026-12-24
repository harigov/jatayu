<script lang="ts">
  // A line mark: one of the app's own icons (`lib/icons.ts`), or one of the
  // few the panel needs that the app has no drawing of -- open elsewhere,
  // join a call, send. Drawn to the same rules as `Icon.svelte` (24-unit
  // grid, round caps, a stroke that keeps its weight at any size), so the
  // three sit beside the rest as one family.
  import Icon from '../components/ui/Icon.svelte'
  import type { IconName } from '../lib/icons'
  import type { GlyphName } from './cards'

  let {
    name,
    size = 16,
    weight = 1.75,
  }: {
    name: GlyphName
    size?: number
    weight?: number
  } = $props()

  const OWN: Partial<Record<GlyphName, string>> = {
    // An arrow leaving a box: open this in the main window.
    open:
      '<path d="M14 4h6v6"/><path d="M20 4 11 13"/>' +
      '<path d="M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"/>',
    // A camera: join the call.
    join:
      '<rect x="2.5" y="6" width="13" height="12" rx="2.5"/>' +
      '<path d="m15.5 10.5 6-3.5v10l-6-3.5Z"/>',
    // A paper plane: send.
    send: '<path d="M21 3 10.5 13.5"/><path d="M21 3 14.5 21l-4-7.5L3 9.5Z"/>',
    // A page with a plus: begin a new note.
    'note-new':
      '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/>' +
      '<path d="M14 2v6h6"/><path d="M12 11v6"/><path d="M9 14h6"/>',
    // A page cut across: keep what follows as a note of its own.
    'note-split':
      '<path d="M5 9V4a2 2 0 0 1 2-2h7l5 5v2"/><path d="M5 15v5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-5"/>' +
      '<path d="M2 12h3"/><path d="M9 12h6"/><path d="M19 12h3"/>',
  }

  const own = $derived(OWN[name])
  const strokeWidth = $derived((weight * 24) / size)
</script>

{#if own}
  <svg
    class="glyph"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width={strokeWidth}
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    focusable="false"
  >
    <!-- eslint-disable-next-line svelte/no-at-html-tags -- compile-time constants above -->
    {@html own}
  </svg>
{:else}
  <Icon name={name as IconName} {size} {weight} />
{/if}

<style>
  .glyph {
    display: block;
    flex: none;
    overflow: visible;
  }
</style>

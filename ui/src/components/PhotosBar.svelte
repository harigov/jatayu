<script lang="ts">
  // The slim row between the Files toolbar and the pictures: what that toolbar
  // has no place for. The size of the tiles, the button that shows or hides
  // the facets, and the facet the timeline is narrowed to (with the way out of
  // it). What can be done to the selected pictures is the Files toolbar's
  // action pane, above.

  import { files, type PhotoFacet } from '../lib/files.svelte'
  import { ZOOMS, type Zoom } from '../lib/photos'
  import Icon from './Icon.svelte'

  let {
    zoom,
    onzoom,
    facetsOpen = false,
    ontoggleFacets,
  }: {
    zoom: Zoom
    onzoom: (zoom: Zoom) => void
    /** The facet column is showing. */
    facetsOpen?: boolean
    /** Show or hide it; without this there is no such button (an album has no facets). */
    ontoggleFacets?: () => void
  } = $props()

  const FACET_KIND: Record<PhotoFacet['kind'], string> = {
    year: 'Year',
    person: 'Person',
    place: 'Place',
    tag: 'Tag',
    camera: 'Camera',
  }
</script>

<!-- A phone has these in its top bar: `PhotosView`, `AlbumsView` and `FilesToolbar`. -->
<div class="strip desktop-only">
  {#if ontoggleFacets}
    <button
      class="btn btn-sm"
      class:on={facetsOpen}
      aria-pressed={facetsOpen}
      title={facetsOpen ? 'Hide the list of years and places' : 'Browse by year, person or place'}
      onclick={ontoggleFacets}
    >
      <Icon name="filter" size={14} />
      <span>Browse by</span>
    </button>
  {/if}
  {#if files.facet}
    {@const facet = files.facet}
    <button class="narrowed" title="Show every photo again" onclick={() => files.setFacet(null)}>
      <span class="kind">{FACET_KIND[facet.kind]}</span>
      {facet.name}
      <Icon name="close" size={12} />
    </button>
  {/if}

  <span class="grow"></span>

  <div class="filters" role="group" aria-label="Size of the pictures">
    {#each ZOOMS as z (z.id)}
      <button
        class="filter"
        class:on={zoom === z.id}
        aria-pressed={zoom === z.id}
        onclick={() => onzoom(z.id)}
      >
        {z.label}
      </button>
    {/each}
  </div>
</div>

<style>
  .strip {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex: none;
    padding: var(--sp-2) var(--sp-4);
    /* A narrow pane drops the words from the buttons (below), not the buttons. */
    container-type: inline-size;
  }
  .grow {
    flex: 1;
  }
  .btn.on {
    background: var(--bg-selected);
    color: var(--accent);
  }

  /* The facet the timeline is narrowed to, as a chip with a cross. */
  .narrowed {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
    height: 28px;
    padding: 0 var(--sp-3);
    border-radius: var(--radius-pill);
    background: var(--bg-selected);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
  }
  .narrowed:hover {
    background: color-mix(in oklab, var(--accent) 22%, transparent);
  }
  .kind {
    font-weight: 500;
    opacity: 0.7;
  }

  @container (max-width: 760px) {
    .btn span {
      display: none;
    }
  }
</style>

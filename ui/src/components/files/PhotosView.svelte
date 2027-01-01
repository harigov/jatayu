<script lang="ts">
  // The Photos pane: every picture and film, in the order they were taken,
  // under month and day headings; the years, people, places, tags and cameras
  // to narrow it to, as menus over the grid.
  //
  // The Files toolbar above it supplies the action pane of a selection. This
  // is what is under it: the list bar (`PhotosBar`, which is also a phone's top
  // bar here), the facets (`PhotosFacets`) and the timeline (`PhotosTimeline`).
  //
  // The store lists Photos itself -- images and films only, a stack's top
  // alone, newest first -- and pages it; this asks for the next page as the
  // end of what is loaded comes into view.

  import { files } from '../../lib/files/files.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { remembered, type Zoom } from '../../lib/files/photos'
  import EmptyState from '../ui/EmptyState.svelte'
  import Loading from '../ui/Loading.svelte'
  import PhotosBar from './PhotosBar.svelte'
  import PhotosFacets from './PhotosFacets.svelte'
  import PhotosTimeline from './PhotosTimeline.svelte'
  import Sheet from '../ui/Sheet.svelte'

  let zoom = $state(remembered.zoom)

  function setZoom(next: Zoom) {
    zoom = next
    remembered.zoom = next
  }

  // A phone has no room for the menus: the years, people and places are a
  // sheet, shut until asked for, that back puts away and a choice closes.
  let sheet = $state(false)
  $effect(() => {
    void files.facet
    sheet = false
  })

  const narrowed = $derived(!!files.facet || !!files.search.trim())
  /** A change of any of these is a different list: back to the top. */
  const resetKey = $derived(
    [files.facet?.kind, files.facet?.name, files.search.trim(), files.showHidden].join('\u0000'),
  )
</script>

<div class="photos" style="--tint: {files.accent}">
  <div class="main">
    <PhotosBar {zoom} onzoom={setZoom} facetsOpen={sheet} ontoggleFacets={() => (sheet = !sheet)} />

    {#if !phone.on}<PhotosFacets />{/if}

    <PhotosTimeline
      items={files.visibleFiles}
      hasMore={files.hasMore}
      onend={() => void files.loadMore()}
      {zoom}
      onzoom={setZoom}
      {resetKey}
    >
      {#snippet empty()}
        {#if files.page === null}
          <Loading label="Loading the photos…" centred />
        {:else if narrowed}
          <EmptyState lead="No pictures match.">
            {#snippet note()}
              {#if files.facet}
                Nothing matches that filter.
              {:else}
                Nothing was found for “{files.search.trim()}”.
              {/if}
              To see hidden pictures, turn on Show hidden files in the ⋯ menu.
            {/snippet}
            {#snippet action()}
              <button
                class="btn"
                onclick={() => {
                  files.setFacet(null)
                  files.setSearch('')
                }}
              >
                Show every photo
              </button>
            {/snippet}
          </EmptyState>
        {:else}
          <EmptyState lead="No photos yet.">
            {#snippet note()}
              Photos and videos in your files folder appear here by date.
            {/snippet}
            {#snippet action()}
              <button class="btn btn-primary" onclick={() => files.create()}>Add photos</button>
            {/snippet}
          </EmptyState>
        {/if}
      {/snippet}
    </PhotosTimeline>
  </div>
</div>

{#if sheet && phone.on}
  <Sheet title="Browse by" onclose={() => (sheet = false)}>
    <PhotosFacets />
  </Sheet>
{/if}

<style>
  /* No background of its own: it stands on the raised surface the shell lays
     under every app. A row, so the timeline gets a definite height from it. */
  .photos {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
</style>

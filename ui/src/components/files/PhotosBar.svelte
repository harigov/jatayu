<script module lang="ts">
  // The list bar over the pictures: what the Files toolbar has no place for.
  // The size of the tiles, a phone's way to the facets, and the facet
  // the timeline is narrowed to (with the way out of it). What can be done to
  // the selected pictures is the Files toolbar's action pane. Photos also say
  // their own title, because the Files toolbar draws nothing over them.

  import { files, type PhotoFacet } from '../../lib/files/files.svelte'
  import type { ListBarSpec } from '../../lib/ui/list-bar'
  import { phone } from '../../lib/phone/phone.svelte'
  import { tidyMenu } from '../../lib/ui/menu'
  import { plural } from '../../lib/format'
  import { ZOOMS, type Zoom } from '../../lib/files/photos'

  const FACET_KIND: Record<PhotoFacet['kind'], string> = {
    year: 'Year',
    person: 'Person',
    place: 'Place',
    tag: 'Tag',
    camera: 'Camera',
  }

  /** The bar over the pictures. A phone says the same as its top bar. */
  function photosSpec(o: {
    zoom: Zoom
    onzoom: (zoom: Zoom) => void
    facetsOpen: boolean
    ontoggleFacets: () => void
  }): ListBarSpec {
    const facet = files.facet
    const total = files.page?.total
    const layout = {
      id: 'size',
      label: 'Size of the pictures',
      icon: 'grid' as const,
      menu: () =>
        ZOOMS.map((z) => ({
          label: z.label,
          checked: o.zoom === z.id,
          run: () => o.onzoom(z.id),
        })),
    }
    return {
      title: 'Photos',
      detail: total === undefined ? undefined : plural(total, 'photo'),
      active: facet
        ? [
            {
              id: 'facet',
              label: `${FACET_KIND[facet.kind]}: ${facet.name}`,
              clear: () => files.setFacet(null),
            },
          ]
        : [],
      main: {
        id: 'add',
        label: 'Add photos',
        icon: 'plus',
        shortcut: 'app:new',
        run: () => files.create(),
      },
      // Beside a pointer the facets are on the page.
      actions: [
        phone.on && {
          id: 'browse',
          label: 'Browse by',
          icon: 'filter',
          on: o.facetsOpen,
          run: o.ontoggleFacets,
        },
      ],
      layout,
      more: () =>
        tidyMenu([
          { label: 'Select all', icon: 'check', run: () => files.selectAll() },
          facet && { label: 'Show every photo', icon: 'close', run: () => files.setFacet(null) },
          {
            label: 'Show hidden files',
            icon: files.showHidden ? 'eye' : 'hidden',
            checked: files.showHidden,
            run: () => files.setShowHidden(!files.showHidden),
          },
        ]),
    }
  }
</script>

<script lang="ts">
  import { toTopBar } from '../../lib/ui/list-bar'
  import { inTopBar } from '../../lib/ui/topbar.svelte'
  import ListBar from '../ui/ListBar.svelte'

  let {
    zoom,
    onzoom,
    facetsOpen = false,
    ontoggleFacets,
  }: {
    zoom: Zoom
    onzoom: (zoom: Zoom) => void
    /** The facets' sheet is out. */
    facetsOpen?: boolean
    ontoggleFacets: () => void
  } = $props()

  const spec = $derived(photosSpec({ zoom, onzoom, facetsOpen, ontoggleFacets }))

  // A phone has the same spec as its top bar, while no pictures are selected
  // (the Files toolbar's bar is the one shown then).
  inTopBar(() => (files.selection.length === 0 ? toTopBar(spec) : null))

  /** The selection has a row of its own, over this one: see `picked` in
   *  `FilesToolbar`. */
  const covered = $derived(
    !phone.on &&
      files.selection.length > 0 &&
      (files.selection.length > 1 || files.focused !== files.selection[0]),
  )
</script>

<!-- A phone has these in its top bar: `PhotosView` and `FilesToolbar`. -->
<!-- Under the selection's row nothing is to be pressed or tabbed to. -->
<div class="bar" inert={covered || undefined}>
  <ListBar {spec} />
</div>

<style>
  .bar {
    flex: none;
  }
</style>

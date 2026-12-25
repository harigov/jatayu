/**
 * Draw what is in `node` over the window rather than where it was asked for:
 * a dialog opened from inside something with colours of its own (a painted
 * card), or that `position: fixed` would be measured against.
 */
export function portal(node: HTMLElement) {
  document.body.append(node)
  return {
    destroy() {
      node.remove()
    },
  }
}

/**
 * The same, for something that stands in a sidebar: a sidebar slides (a
 * phone's drawer, a folded one on a desktop), so what is `fixed` in it is
 * placed by the sidebar and goes away with it.
 */
export function outOfSidebar(node: HTMLElement) {
  if (node.closest('[data-sidebar]')) return portal(node)
}

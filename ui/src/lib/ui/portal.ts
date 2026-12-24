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

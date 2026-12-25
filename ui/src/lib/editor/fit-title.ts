/**
 * A title or a note that wraps: a line is too short for many of them, and an
 * input cannot show the rest. Sized to its text, and again when the column is
 * resized and the words wrap differently.
 */
export function fitTitle(node: HTMLTextAreaElement, _text: string) {
  const size = () => {
    node.style.height = 'auto'
    node.style.height = `${node.scrollHeight}px`
  }
  size()
  node.addEventListener('input', size)
  let width = node.clientWidth
  const resized = new ResizeObserver(() => {
    if (node.clientWidth === width) return
    width = node.clientWidth
    size()
  })
  resized.observe(node)
  return {
    update: size,
    destroy: () => {
      resized.disconnect()
      node.removeEventListener('input', size)
    },
  }
}

import { dismissable, ownedBy } from './dismiss'

/** The room left between a panel and what it hangs from, and the window's edge. */
const GAP = 6
const EDGE = 8

/**
 * Hang a field's own panel (a date's month, a time's list) from the field.
 *
 * It is drawn in the page's body: a dialog's scrolling would cut it off, and a
 * sheet is moved into place, which makes it what `position: fixed` measures
 * against. It opens under the field, or over it where there is more room above.
 *
 * What is pressed in it still counts as inside whatever the field stands in
 * (`ownedBy`), so a popover holding the field does not close under its panel.
 *
 * Not for a menu, which places itself (`MenuPanel`), nor for a panel that
 * belongs to a button on the page (`Popover`).
 */
export function floating(
  node: HTMLElement,
  { trigger, onaway }: { trigger: HTMLElement; onaway: () => void },
) {
  document.body.append(node)
  const release = ownedBy(node, trigger)
  const place = () => {
    const at = trigger.getBoundingClientRect()
    const { offsetWidth: wide, offsetHeight: tall } = node
    const under = at.bottom + GAP
    const over = at.top - GAP - tall
    const top = under + tall <= window.innerHeight - EDGE || over < EDGE ? under : over
    const keep = (want: number, room: number) => Math.max(EDGE, Math.min(want, room - EDGE))
    node.style.left = `${keep(at.left, window.innerWidth - wide)}px`
    node.style.top = `${keep(top, window.innerHeight - tall)}px`
  }
  place()
  const size = new ResizeObserver(place)
  size.observe(node)
  // The page scrolls under it, and the field with the page.
  window.addEventListener('scroll', place, { capture: true, passive: true })
  window.addEventListener('resize', place)
  const away = dismissable(node, { onaway, within: trigger })
  return {
    destroy() {
      away.destroy()
      size.disconnect()
      window.removeEventListener('scroll', place, { capture: true })
      window.removeEventListener('resize', place)
      release()
      node.remove()
    },
  }
}

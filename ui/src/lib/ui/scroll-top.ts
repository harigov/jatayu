// Back to the top of what is being read, as a phone's own apps do for a second
// press on the tab that is open.

import { reducedMotion } from './back-swipe'

/** The boxes on the page that are scrolled down, the largest first. */
function scrolled(root: ParentNode): HTMLElement[] {
  const found: { el: HTMLElement; area: number }[] = []
  for (const el of root.querySelectorAll<HTMLElement>('*')) {
    if (el.scrollTop <= 0) continue
    const style = getComputedStyle(el)
    if (!/(auto|scroll)/.test(style.overflowY) || style.visibility === 'hidden') continue
    found.push({ el, area: el.clientWidth * el.clientHeight })
  }
  return found.sort((a, b) => b.area - a.area).map((one) => one.el)
}

/** Scroll what fills the open app's page to its top. False when it was there
 *  already. */
export function scrollToTop(
  root: ParentNode | null = document.querySelector('.shell-stage'),
): boolean {
  const box = root && scrolled(root)[0]
  if (!box) return false
  box.scrollTo({ top: 0, behavior: reducedMotion() ? 'auto' : 'smooth' })
  return true
}

/**
 * How much of a page's width a scrollbar takes here, said once to the
 * stylesheets as `--scrollbar-w`: about ten pixels where bars have a place of
 * their own, nothing where they lie over the page (a Mac with a trackpad, any
 * phone). `.page-column` keeps the bar inside its margin with it, so the cards
 * end under the last button of the title row on every platform.
 */
export function measureScrollbar(root: HTMLElement = document.documentElement) {
  const box = document.createElement('div')
  box.className = 'scroll'
  box.style.cssText =
    'position:absolute;top:-200px;width:100px;height:100px;overflow-y:scroll;scrollbar-gutter:stable'
  document.body.append(box)
  root.style.setProperty('--scrollbar-w', `${box.offsetWidth - box.clientWidth}px`)
  box.remove()
}

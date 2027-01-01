// `:hover`, on a screen with nothing to hover with.
//
// A browser gives the last thing a finger tapped its `:hover` look and leaves
// it on until something else is tapped: a row is still lit when you come back
// from it, a button just turned off still looks half on. There are hundreds of
// such rules, one beside every row and button in the application, so they are
// answered here, once, as the styles are built: on a touched screen
// (`data-touch` on <html>, `src/lib/ui/touch.ts`) each means "while it is being
// pressed", which is what a phone's own rows and buttons do. A pointer's are as
// they were written, to the letter and to the same specificity.

const TOUCHED = ':where(:root[data-touch] *)'
const POINTED = ':where(:root:not([data-touch]) *)'
const BOTH = `:is(:hover${POINTED}, :active${TOUCHED})`

/** One selector, with each `:hover` in it for both kinds of screen. What comes
 *  after a pseudo-element -- a scrollbar's thumb under the pointer -- may only
 *  be a plain pseudo-class, and no finger is ever on one.
 *  @param {string} selector
 *  @returns {string} */
export function touchable(selector) {
  return selector.replace(
    /(::[a-z-]+(?:\([^)]*\))?)?:hover(?![\w-])/gi,
    (/** @type {string} */ all, /** @type {string | undefined} */ element) =>
      element ? all : BOTH,
  )
}

/** The PostCSS plugin, for `css.postcss` in `vite.config.ts`.
 *  @returns {import('postcss').Plugin} */
export function touchHover() {
  return {
    postcssPlugin: 'touch-hover',
    Rule(rule) {
      // Once: changing a rule has PostCSS come round to it again.
      if (!rule.selector.includes(':hover') || rule.selector.includes(POINTED)) return
      // Under `@media (hover: ...)` the rule has asked for itself.
      /** @type {import('postcss').Node | undefined} */
      let at = rule.parent
      for (; at; at = at.parent) {
        if (at.type !== 'atrule') continue
        const { params } = /** @type {import('postcss').AtRule} */ (at)
        if (/\bhover\b/.test(params)) return
      }
      rule.selector = touchable(rule.selector)
    },
  }
}

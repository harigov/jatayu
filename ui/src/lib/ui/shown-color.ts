/**
 * A colour somebody stored -- a category's, an area's, a tracker's -- as a
 * chart draws it.
 *
 * Most were picked against white: deep enough to be read there, and close to
 * lost on a dark card. A deep one is lifted towards white by the theme's own
 * `--color-lift`, which is nothing in a light theme. One that is bright
 * already, or a token that has a value in each theme, is left as it is.
 */

/** Relative luminance under which a colour sinks into a dark card. */
const DEEP = 0.2

function luminance(hex: string): number | null {
  const digits = /^#([0-9a-f]{6})$/i.exec(hex.trim())?.[1]
  if (!digits) return null
  const [r, g, b] = [0, 2, 4].map((i) => {
    const c = parseInt(digits.slice(i, i + 2), 16) / 255
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  }) as [number, number, number]
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

export function shownColor(color: string): string {
  const light = luminance(color)
  if (light === null || light >= DEEP) return color
  return `color-mix(in oklab, ${color}, #fff var(--color-lift))`
}

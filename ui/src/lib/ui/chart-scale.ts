// The value axis of a chart: how far apart its ticks are, and how a value is
// written beside it and in its tip. Each chart keeps its own geometry.

import { locale } from '../time'

/** A step of 1, 2, 2.5, 5 or 10 times a power of ten that gives about `count`
 *  ticks over `range`. */
export function niceStep(range: number, count: number): number {
  if (!(range > 0)) return 1
  const raw = range / count
  const mag = 10 ** Math.floor(Math.log10(raw))
  const norm = raw / mag
  const step = norm <= 1 ? 1 : norm <= 2 ? 2 : norm <= 2.5 ? 2.5 : norm <= 5 ? 5 : 10
  return step * mag
}

// Making a formatter costs far more than using one, and a chart asks for the
// same two on every frame of a pointer moving over it.
const formats = new Map<string, Intl.NumberFormat>()
function numberFormat(options: Intl.NumberFormatOptions): Intl.NumberFormat {
  const key = `${locale()}\u0000${JSON.stringify(options)}`
  let made = formats.get(key)
  if (!made) {
    made = new Intl.NumberFormat(locale(), options)
    formats.set(key, made)
  }
  return made
}

/** A value as written in the tip: no more digits than it means. */
export function fmt(v: number): string {
  // A tick a hair below zero rounds to "-0"; zero is zero.
  if (Math.abs(v) < 1e-9) v = 0
  const a = Math.abs(v)
  return numberFormat({ maximumFractionDigits: a >= 100 ? 0 : a >= 10 ? 1 : 2 }).format(v)
}

/** A value as written on the axis: 12.5k, not 12,500. */
export function tick(v: number): string {
  return Math.abs(v) >= 10_000
    ? numberFormat({ notation: 'compact', maximumFractionDigits: 1 }).format(v)
    : fmt(v)
}

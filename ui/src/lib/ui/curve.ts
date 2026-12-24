/**
 * The line through a chart's points, as an SVG path.
 *
 * A smooth curve that never lies about the points: a monotone cubic (Fritsch
 * and Carlson's), which passes through every one of them and has no peak or
 * dip between two of them that the readings do not have. An ordinary spline
 * swings past a high day and draws a value nobody measured.
 */

export interface At {
  x: number
  y: number
}

const n = (v: number) => (Math.round(v * 10) / 10).toString()

/** The slope at each point: flat at a peak or a dip, and nowhere so steep
 *  that the curve would leave the box its two points make. */
function slopes(points: At[]): number[] {
  const last = points.length - 1
  const rise: number[] = []
  for (let i = 0; i < last; i++) {
    const dx = points[i + 1]!.x - points[i]!.x
    rise.push(dx > 0 ? (points[i + 1]!.y - points[i]!.y) / dx : 0)
  }
  return points.map((_, i) => {
    if (i === 0) return rise[0]!
    if (i === last) return rise[last - 1]!
    const before = rise[i - 1]!
    const after = rise[i]!
    return before * after <= 0 ? 0 : (2 * before * after) / (before + after)
  })
}

/** The curve through `points`, which are in order from left to right. */
export function curve(points: At[]): string {
  const first = points[0]
  if (!first) return ''
  const start = `M${n(first.x)},${n(first.y)}`
  if (points.length === 1) return start
  if (points.length === 2) return `${start}L${n(points[1]!.x)},${n(points[1]!.y)}`
  const m = slopes(points)
  let out = start
  for (let i = 0; i < points.length - 1; i++) {
    const a = points[i]!
    const b = points[i + 1]!
    const third = (b.x - a.x) / 3
    out += `C${n(a.x + third)},${n(a.y + m[i]! * third)} ${n(b.x - third)},${n(b.y - m[i + 1]! * third)} ${n(b.x)},${n(b.y)}`
  }
  return out
}

/** The same curve closed down to `floor`: the wash under a line. */
export function underCurve(points: At[], floor: number): string {
  if (points.length < 2) return ''
  const last = points[points.length - 1]!
  return `${curve(points)}L${n(last.x)},${n(floor)}L${n(points[0]!.x)},${n(floor)}Z`
}

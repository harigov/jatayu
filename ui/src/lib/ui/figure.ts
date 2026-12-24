// A formatted figure, taken apart so its units can be drawn small.
//
// "6 h 06 min" is two numbers each with a unit, "122/78 mmHg" one number
// with one, "15 breaths/min" a number and a unit that is a word. What the
// reader looks for is the digits, so the figure is drawn with them large and
// the units beside them small -- and a unit is never split, because a word
// broken in the middle ("breaths/mi n") reads as a fault.

/** One number and what it is a number of; `unit` is empty for a bare figure. */
export interface FigureRun {
  num: string
  unit: string
}

// A figure's digits: "62", "8,432", "81.4", "-3", "122/78", "−0.4".
const NUMERIC = /^[-+−]?[\d.,]+(\/[\d.,]+)?$/

/** `text` as runs of number and unit. Text with no number in it ("—", "None")
 *  is one run with no unit, as it came. */
export function figureRuns(text: string): FigureRun[] {
  const words = text.trim().split(/\s+/).filter(Boolean)
  const runs: FigureRun[] = []
  for (const word of words) {
    if (NUMERIC.test(word)) {
      runs.push({ num: word, unit: '' })
    } else if (runs.at(-1)?.num) {
      const last = runs[runs.length - 1]!
      last.unit = last.unit ? `${last.unit} ${word}` : word
    } else {
      // Words before any number are not a unit: a figure that begins with
      // them is not one this knows how to take apart.
      return [{ num: text.trim(), unit: '' }]
    }
  }
  return runs.length > 0 ? runs : [{ num: '', unit: '' }]
}

/** How a reading moved since the one before it, said in words: "steady" when
 *  the two read the same as drawn, else "↓ down from 33": the unit is beside
 *  the figure above it, and is left out where it is the same. Rounding is the
 *  reader's, so `now` and `before` are the figures as shown, and a change too
 *  small to show is not drawn as one. Empty when there is no earlier reading. */
export function changeNote(
  now: number,
  before: number | null | undefined,
  nowText: string,
  beforeText: string,
): string {
  if (before === null || before === undefined) return ''
  // Half a percent is a scale or a cuff disagreeing with itself.
  if (nowText === beforeText || Math.abs(now - before) <= Math.abs(before) * 0.005) return 'steady'
  const [was, ...more] = figureRuns(beforeText)
  const bare = was && more.length === 0 && was.unit === figureRuns(nowText)[0]?.unit
  return `${now > before ? '↑ up' : '↓ down'} from ${bare ? was.num : beforeText}`
}

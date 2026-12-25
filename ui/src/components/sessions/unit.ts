import { health } from '../../lib/health/health.svelte'
import { amountWords } from '../../lib/sessions/sessions'

/** The unit weights are shown in: the person's own, as Health has it. */
export const weightUnit = () => health.displayUnit('weight') || 'kg'

/** What one press of a weight's button adds: the smallest usual pair of plates. */
export const weightStep = () => (weightUnit().startsWith('lb') ? 5 : 2.5)

/** How long something is for: "3 min", "45 s", "1:30". */
export const durationWords = (seconds: number) =>
  seconds >= 60 && seconds % 60 === 0
    ? `${seconds / 60} min`
    : amountWords({ seconds }, weightUnit())

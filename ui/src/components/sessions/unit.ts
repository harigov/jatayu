import { health } from '../../lib/health/health.svelte'
import { amountWords } from '../../lib/sessions/sessions'
import { sessions } from '../../lib/sessions/sessions.svelte'

/** The unit lifted weights are shown in: the person's own, as Health has it. */
export const weightUnit = () => health.liftingUnit

/** What one press of a weight's button adds: the smallest usual pair of plates. */
export const weightStep = () => (weightUnit() === 'lb' ? 5 : 2.5)

/** Kilograms to pounds or back, everywhere lifting is shown. A session under
 *  way then has other plates to warm up with. */
export function switchUnit() {
  const other = weightUnit() === 'lb' ? 'kg' : 'lb'
  health.setLiftingUnit(other)
  sessions.platesChanged(other === 'lb')
}

/** How long something is for: "3 min", "45 s", "1:30". */
export const durationWords = (seconds: number) =>
  seconds >= 60 && seconds % 60 === 0
    ? `${seconds / 60} min`
    : amountWords({ seconds }, weightUnit())

// A tracker with something asked of it: a Keeping-up goal that holds the
// target.
//
// Targets live on goals, not trackers (`Goal.targets`). So a preset or an
// interview answer that used to put a target on a tracker now makes the
// tracker and a goal with no date and the attention dial on Quiet, which
// counts and never nags. The tracker is saved first, because the core refuses
// a target whose metric does not exist, and filed under the goal after, so
// the goal's measures follow it.

import { api } from '../api'
import type { Goal, GoalTarget, Target, Tracker } from '../types'

/** The name of the area a vault with none gets for its first goal. */
const FALLBACK_AREA = 'Everyday'

/** Where a goal with no better home goes: the first live area, or a new one. */
async function firstArea(): Promise<string> {
  const areas = await api.areas()
  const live = areas.filter((a) => !a.archived)
  const first = live.sort((a, b) => a.sortOrder - b.sortOrder)[0]
  if (first) return first.id
  const made = await api.newArea(FALLBACK_AREA)
  await api.saveArea(made)
  return made.id
}

/**
 * Save `tracker`, and a Keeping-up goal named after it that holds `targets`.
 * With no targets it is just the tracker, and no goal is made. Returns the
 * goal, or `null` when none was needed.
 */
export async function keepUp(
  tracker: Tracker,
  targets: Target[],
  karma?: number | null,
  areaId?: string | null,
): Promise<Goal | null> {
  const bounds = targets.filter((t) => t.min != null || t.max != null)
  await api.saveTracker(tracker)
  if (bounds.length === 0) return null
  const goal = await api.newGoal(areaId ?? (await firstArea()), tracker.name)
  const held: GoalTarget[] = bounds.map((target, i) => ({
    metric: tracker.id,
    target,
    ...(i === 0 && karma != null ? { karma } : {}),
  }))
  const saved: Goal = { ...goal, horizon: null, attention: 'quiet', targets: held }
  await api.saveGoal(saved)
  // Filed under the goal, so its measures and its time follow it.
  if (!tracker.purpose)
    await api.saveTracker({ ...tracker, purpose: { type: 'goal', id: goal.id } })
  return saved
}

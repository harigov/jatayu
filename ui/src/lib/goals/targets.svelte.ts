// How each goal is doing against its targets.
//
// A goal says what counts as on track: "Learn piano" has a target of between
// one and two hours a week on a derived tracker counting the minutes filed
// under it; "Read more" has twelve books a year on another. The targets are
// the goal's own (`Goal.targets`, each naming a tracker as its metric).
// Nothing here is stored. It is the current period of each of those targets,
// worked out from `tracker_days` by the same rules the habits view uses
// (`habits.ts`), for the two places that draw it: the goal's row in the todo
// sidebar and the Targets section of its detail rail.
//
// One fetch for every goal at once, reaching back to the start of the
// longest current period any of them asks about -- the first of January, if
// anything is counted by the year. A dozen trackers over nine months is a
// few hundred rows from an indexed `GROUP BY`, and cheaper than a fetch per
// goal as the sidebar draws.

import { api } from '../api'
import { measuredProgress, periodStart, progress, type TargetProgress } from '../trackers/habits'
import { isMeasured, isUnknownSource } from '../trackers/measures'
import { purpose } from './purpose.svelte'
import { app, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { localeWeekStart, todayIso } from '../time'
import { tracking } from '../trackers/tracking.svelte'
import type { GoalId, GoalTarget, MeasuredTarget, Target, Tracker, TrackerDay } from '../types'

/** One target of one goal, measured over its current period. */
export interface Measure {
  /** The tracker the target is on: the goal's metric. */
  tracker: Tracker
  target: Target
  /** The goal target it came from, karma included. */
  goalTarget: GoalTarget
  progress: TargetProgress
}

class TargetsState {
  days = $state<TrackerDay[]>([])
  /** Where the targets on measured trackers stand: the core's sums, since
   *  those cannot be made from days. */
  measured = $state<MeasuredTarget[]>([])
  #generation = latest()
  #weekStart = localeWeekStart()

  constructor() {
    app.onLock(() => {
      this.#generation.next()
      this.days = []
      this.measured = []
    })
  }

  /** The targets a goal holds, in the order it lists them. */
  targetsOf(goal: GoalId): GoalTarget[] {
    return purpose.goal(goal)?.targets ?? []
  }

  /** Every live tracker filed under this goal, targets or not. */
  trackersOf(goal: GoalId): Tracker[] {
    return tracking.live.filter((t) => t.purpose?.type === 'goal' && t.purpose.id === goal)
  }

  /**
   * Every target of this goal, measured, in order. A target whose tracker is
   * gone or retired is left out: there is nothing to count it on. So is one on
   * a tracker from a newer version, which is not missed for being unreadable.
   */
  measuresOf(goal: GoalId): Measure[] {
    const today = todayIso()
    return this.targetsOf(goal).flatMap((goalTarget) => {
      const tracker = tracking.tracker(goalTarget.metric)
      if (!tracker || tracker.archived || isUnknownSource(tracker)) return []
      return [
        {
          tracker,
          target: goalTarget.target,
          goalTarget,
          progress: isMeasured(tracker)
            ? measuredProgress(this.#measuredFor(goal, goalTarget), goalTarget.target, today)
            : progress(
                this.days.filter((d) => d.trackerId === tracker.id),
                tracker,
                goalTarget.target,
                today,
                this.#weekStart,
              ),
        },
      ]
    })
  }

  /** The core's answer for one target: the same tracker, period and bounds. */
  #measuredFor(goal: GoalId, { metric, target }: GoalTarget): MeasuredTarget | undefined {
    return this.measured.find(
      (m) =>
        m.goalId === goal &&
        m.trackerId === metric &&
        m.target.per === target.per &&
        m.target.tally === target.tally &&
        (m.target.min ?? null) === (target.min ?? null) &&
        (m.target.max ?? null) === (target.max ?? null),
    )
  }

  /** The one measure a goal's sidebar row has room for: its first target. */
  headline(goal: GoalId): Measure | null {
    return this.measuresOf(goal)[0] ?? null
  }

  /** Fetch what every goal's current periods need. */
  async refresh() {
    if (!tracking.enabled) return
    // Minted before anything is awaited, and on every path: a refresh that
    // finds nothing left to measure is still the newest answer, and must
    // retire a fetch from before the last target went, or that fetch lands
    // afterwards and puts the old days back.
    const mine = this.#generation.next()
    await Promise.all([tracking.load(), purpose.load()])
    const today = todayIso()
    const all = purpose.goals.flatMap((g) => g.targets ?? [])
    const metrics = [...new Set(all.map((t) => t.metric))].filter((id) => tracking.tracker(id))
    if (metrics.length === 0) {
      if (this.#generation.isCurrent(mine)) {
        this.days = []
        this.measured = []
      }
      return
    }
    // A measured tracker's progress never comes from its days.
    const measured = metrics.filter((id) => isMeasured(tracking.tracker(id)!))
    const counted = metrics.filter((id) => !measured.includes(id))
    let from = today
    for (const t of all) {
      if (!counted.includes(t.metric)) continue
      const start = periodStart(today, t.target.per, this.#weekStart)
      if (start < from) from = start
    }
    try {
      const [days, found] = await Promise.all([
        // No ids is every tracker, so nothing to count is not asked.
        counted.length > 0 ? api.trackerDays({ trackerIds: counted, from, to: today }) : [],
        measured.length > 0 ? api.measuredTargets() : [],
      ])
      if (!this.#generation.isCurrent(mine)) return
      this.days = days
      this.measured = found
    } catch (e) {
      await quietly(e)
    }
  }
}

export const targets = new TargetsState()

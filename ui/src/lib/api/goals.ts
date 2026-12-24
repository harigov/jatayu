import { call } from './transport'
import type { AreaId, GoalId, GoalQuery, PlanEdit } from '../types'

/**
 * The zone this window reckons days in, for a command that buckets instants
 * into them. Undefined where the runtime cannot name it, which leaves the
 * service to use the machine's -- the same machine, for the desktop app.
 */
function localZone(): string | undefined {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || undefined
}

export const goalsApi = {
  // ── Areas and goals ────────────────────────────────────────────────
  //
  // Available only when `status.capabilities.purpose` is true. The two records
  // are small; the interesting call is `balance`, which is the whole reason
  // the purpose pointer exists.

  areas: () => call('listAreas', {}),

  /** Mints an unsaved area; fill it in and pass it to `saveArea`. */
  newArea: (name: string) => call('newArea', { name }),

  /**
   * Delete an area. Refused, with a message naming the count, while goals
   * still point at it — unlike a project, which takes its tasks with it.
   */
  deleteArea: (id: AreaId) => call('deleteArea', { id }),

  /**
   * Offer a starting set of areas, and answer 0 if there are any already.
   *
   * Never called on unlock, unlike the library's shelves: a list of what a
   * life is made of is a claim, and writing one unasked would be this
   * application telling somebody who they are.
   */
  seedAreas: () => call('seedAreas', {}),

  goals: (query: GoalQuery = {}) => call('listGoals', { query }),
  goal: (id: GoalId) => call('getGoal', { id }),

  /**
   * Minutes per purpose over a window, and the meetings somebody else
   * booked, in one call — the Overview draws them together, and two round
   * trips would let one arrive without the other.
   */
  balance: (from: string, to: string) => call('timeByPurpose', { from, to }),

  /**
   * The owner's edit to a goal's plan: its prose and guardrails, with the
   * reason, which the core keeps as a version. Facts, sessions and reviews
   * are the assistant's.
   */
  saveGoalPlan: (id: GoalId, edit: PlanEdit) =>
    call('saveGoalPlan', {
      id,
      ...(edit.prose !== undefined ? { prose: edit.prose } : {}),
      ...(edit.guardrails !== undefined ? { guardrails: edit.guardrails } : {}),
      reason: edit.reason,
    }),
  /** Every experiment of every goal, newest first. */
  experiments: () => call('listExperiments', {}),

  /**
   * A window of mail and of meetings, counted, for the Overview. Each is a
   * decrypt of every record in the window, so a window is a quarter at most
   * from the interface. `tz` is ours, so a day here is the day on screen.
   */
  mailActivity: (from: string, to: string) => call('mailActivity', { from, to, tz: localZone() }),
  meetingActivity: (from: string, to: string) =>
    call('meetingActivity', { from, to, tz: localZone() }),
}

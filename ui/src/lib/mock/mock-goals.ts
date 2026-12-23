// Areas and goals. The records other parts of the mock read too are in
// `mock-db.ts`.

import type {
  AreaSuggestion,
  FilingRef,
  BalanceReport,
  Goal,
  GoalTarget,
  GoalActivity,
  GoalQuery,
  Purpose,
  PurposeMinutes,
  Area,
  AreaEventMinutes,
} from '../types'
import { VaultError, goalIsOpen } from '../types'
import { HABIT_LIMIT } from '../trackers/karma'
import {
  str,
  iso,
  items,
  trackers,
  entries,
  projects,
  tasks,
  blocks,
  calendars,
  events,
  goals,
  goal,
  purposeOfBlock,
  samePurpose,
  takeId,
} from './mock-db'

// ── Areas and goals ──────────────────────────────────────────────────────
//
// Five areas and six goals, deliberately uneven: one area with three goals,
// one with none, one goal finished and one paused. A balance view drawn
// against a tidy set of five equal rows looks finished when it is not, and
// the interesting cases here are the empty area and the goal nothing has
// touched since March.

const areas: Area[] = [
  area('r-work', 'Work', '#0369a1', '\u{1f4bc}', 0),
  area('r-parent', 'Parent', '#c2410c', '\u{1f3e1}', 1),
  area('r-health', 'Health', '#15803d', '\u{1f331}', 2),
  area('r-friends', 'Friends', '#a21caf', '\u{1f465}', 3),
  area('r-self', 'Myself', '#4338ca', '\u{1f9ed}', 4),
]

function area(id: string, name: string, color: string, icon: string, sortOrder: number): Area {
  return {
    id,
    name,
    color,
    icon,
    notes: '',
    archived: false,
    sortOrder,
    createdAt: iso(200),
    updatedAt: iso(30),
  }
}

function balanceReport(from: string, to: string): BalanceReport {
  const within = (d: string) => d >= from && d <= to
  const purposes: PurposeMinutes[] = []
  for (const b of blocks) {
    if (!within(b.localDate)) continue
    const purpose = purposeOfBlock(b)
    let row = purposes.find((r) => samePurpose(r.purpose ?? null, purpose))
    if (!row) {
      row = { purpose, actualMinutes: 0, plannedMinutes: 0, blocks: 0 }
      purposes.push(row)
    }
    const minutes = Math.max(
      0,
      Math.round((new Date(b.end).getTime() - new Date(b.start).getTime()) / 60_000),
    )
    if (b.kind === 'actual') row.actualMinutes += minutes
    else row.plannedMinutes += minutes
    row.blocks += 1
  }

  const byArea = new Map<string | null, AreaEventMinutes>()
  for (const e of events) {
    if (e.endDate < from || e.localDate > to) continue
    const cal = calendars.find((c) => c.id === e.calendarId)
    const areaId = cal?.areaId ?? null
    const row = byArea.get(areaId) ?? { areaId, minutes: 0, events: 0 }
    row.minutes += Math.max(
      0,
      Math.round((new Date(e.end).getTime() - new Date(e.start).getTime()) / 60_000),
    )
    row.events += 1
    byArea.set(areaId, row)
  }
  return { purposes, events: [...byArea.values()] }
}

function goalActivity(id: string): GoalActivity {
  const points = (p: Purpose | null | undefined) => p?.type === 'goal' && p.id === id
  const out: GoalActivity = {
    openTasks: 0,
    doneTasks: 0,
    projects: projects.filter((p) => points(p.purpose)).length,
    actualMinutes: 0,
    entries: entries.filter((e) => points(e.purpose)).length,
    readings: 0,
    items: items.filter((i) => points(i.purpose)).length,
    lastTouched: null,
  }
  const touch = (at: string | null | undefined) => {
    if (at && (!out.lastTouched || at > out.lastTouched)) out.lastTouched = at
  }
  for (const t of tasks) {
    const project = t.projectId ? projects.find((p) => p.id === t.projectId) : undefined
    if (!points(t.purpose ?? project?.purpose)) continue
    if (t.status === 'done' || t.status === 'cancelled') out.doneTasks += 1
    else out.openTasks += 1
    touch(t.updatedAt)
  }
  for (const b of blocks) {
    if (b.kind !== 'actual' || !points(purposeOfBlock(b))) continue
    out.actualMinutes += Math.max(
      0,
      Math.round((new Date(b.end).getTime() - new Date(b.start).getTime()) / 60_000),
    )
    touch(b.start)
  }
  return out
}

/**
 * A goal's targets as the core saves them: a target on a tracker that does not
 * exist is refused; a check's tally is days, a derived tracker's is the value;
 * a target with no bound is dropped; karma is held to the limit.
 */
function normalisedTargets(incoming: GoalTarget[]): GoalTarget[] {
  const out: GoalTarget[] = []
  for (const g of incoming) {
    const tracker = trackers.find((t) => t.id === g.metric)
    if (!tracker) throw new VaultError('notFound', 'A target names a tracker that is gone.')
    if (g.target.min == null && g.target.max == null) continue
    const derived = !!tracker.source && tracker.source.type !== 'manual'
    out.push({
      metric: g.metric,
      target: {
        ...g.target,
        tally: tracker.kind === 'check' ? 'days' : derived ? 'value' : g.target.tally,
      },
      ...(g.karma != null
        ? { karma: Math.max(-HABIT_LIMIT, Math.min(HABIT_LIMIT, Math.trunc(g.karma))) }
        : {}),
    })
  }
  return out
}

/** `suggest_goal_area`: the area whose name or goals share a word with the
 *  title, or a new area named after the title's first word. */
function mockSuggestGoalArea(title: string): AreaSuggestion {
  const words = new Set(
    title
      .toLowerCase()
      .split(/[^a-z0-9]+/)
      .filter((w) => w.length > 2),
  )
  if (words.size === 0) return { type: 'unsure', why: 'Nothing to go on yet.' }
  const live = areas.filter((a) => !a.archived)
  const score = (a: Area) => {
    const text = [a.name, a.notes, ...goals.filter((g) => g.areaId === a.id).map((g) => g.title)]
      .join(' ')
      .toLowerCase()
    return [...words].filter((w) => text.includes(w)).length
  }
  const best = live.map((a) => ({ a, n: score(a) })).sort((x, y) => y.n - x.n)[0]
  if (best && best.n > 0) return { type: 'area', areaId: best.a.id, confidence: 0.8 }
  const first = [...words][0]!
  return { type: 'newArea', name: first.charAt(0).toUpperCase() + first.slice(1) }
}

/** `answer_filing`: yes makes the new goal (or area) and files the record; no declines. */
function mockAnswerFiling(record: FilingRef, accept: boolean) {
  const target =
    record.kind === 'task'
      ? tasks.find((t) => t.id === record.id)
      : projects.find((p) => p.id === record.id)
  if (!target) throw new VaultError('not_found', 'That is no longer there.')
  const mark = target.filed
  if (!mark || mark.outcome.type !== 'ask') {
    throw new VaultError('invalid', 'Nothing is waiting on an answer there.')
  }
  const now = new Date().toISOString()
  if (!accept) {
    target.filed = { at: now, outcome: { type: 'declined' } }
    target.updatedAt = now
    return
  }
  const asked = mark.outcome.new
  let purpose: Purpose
  if (asked.kind === 'goal') {
    const made = goal(`g-${takeId()}`, asked.areaId, asked.title, 'active', null, goals.length)
    goals.push(made)
    purpose = { type: 'goal', id: made.id }
    target.filed = { at: now, outcome: { type: 'filed', into: { kind: 'goal', id: made.id } } }
  } else if (asked.kind === 'goalInNewArea') {
    const home = area(`r-${takeId()}`, asked.areaName, '#0d9488', '\u{1f9ed}', areas.length)
    areas.push(home)
    const made = goal(`g-${takeId()}`, home.id, asked.title, 'active', null, goals.length)
    goals.push(made)
    purpose = { type: 'goal', id: made.id }
    target.filed = { at: now, outcome: { type: 'filed', into: { kind: 'goal', id: made.id } } }
  } else {
    const made = area(`r-${takeId()}`, asked.name, '#0d9488', '\u{1f9ed}', areas.length)
    areas.push(made)
    purpose = { type: 'area', id: made.id }
    target.filed = { at: now, outcome: { type: 'filed', into: { kind: 'area', id: made.id } } }
  }
  target.purpose = purpose
  target.updatedAt = now
}

export const MOCK_GOAL_COMMANDS: ReadonlySet<string> = new Set([
  'suggest_goal_area',
  'answer_filing',
  'list_areas',
  'new_area',
  'save_area',
  'delete_area',
  'seed_areas',
  'list_goals',
  'get_goal',
  'new_goal',
  'save_goal',
  'save_goals',
  'delete_goal',
  'time_by_purpose',
  'goal_activity',
])

/** Answers the commands above, as the service would. */
export function mockGoals(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'suggest_goal_area':
      return mockSuggestGoalArea(str(args.title))

    case 'answer_filing':
      mockAnswerFiling(args.record as FilingRef, args.accept === true)
      return undefined

    // ── Areas and goals ──────────────────────────────────────────────

    case 'list_areas': {
      return areas.map((r) => ({
        ...r,
        goals: goals.filter((g) => g.areaId === r.id).length,
        open: goals.filter((g) => g.areaId === r.id && goalIsOpen(g.status)).length,
      }))
    }

    case 'new_area': {
      const now = new Date().toISOString()
      return {
        id: `r-${takeId()}`,
        name: str(args.name, 'Area').trim(),
        color: '#c2410c',
        icon: '\u{1f9ed}',
        notes: '',
        archived: false,
        sortOrder: areas.length,
        createdAt: now,
        updatedAt: now,
      }
    }

    case 'save_area': {
      const area = args.area as Area
      const at = areas.findIndex((r) => r.id === area.id)
      if (at >= 0) areas[at] = area
      else areas.push(area)
      return undefined
    }

    case 'delete_area': {
      const id = str(args.id)
      // Refused while goals point at it, as the real store refuses — so the
      // interface's message for this case can actually be seen.
      const held = goals.filter((g) => g.areaId === id).length
      if (held > 0) {
        throw new VaultError(
          'invalid',
          `this area still has ${held} goal${held === 1 ? '' : 's'} under it. ` +
            'Move them to another area, or archive this one to keep its history.',
        )
      }
      const at = areas.findIndex((r) => r.id === id)
      if (at >= 0) areas.splice(at, 1)
      return undefined
    }

    case 'seed_areas':
      // The mock ships with areas, so this always answers zero — which is
      // the branch the Overview takes on a vault that already has some.
      return 0

    case 'list_goals': {
      const query = (args.query ?? {}) as GoalQuery
      let out = goals.slice()
      if (query.areaId) out = out.filter((g) => g.areaId === query.areaId)
      if (query.statuses?.length) out = out.filter((g) => query.statuses!.includes(g.status))
      if (query.horizonTo) out = out.filter((g) => !!g.horizon && g.horizon <= query.horizonTo!)
      out.sort(
        (a, b) =>
          a.sortOrder - b.sortOrder || a.title.toLowerCase().localeCompare(b.title.toLowerCase()),
      )
      if (query.limit) out = out.slice(0, query.limit)
      return structuredClone(out)
    }

    case 'get_goal': {
      const goal = goals.find((g) => g.id === str(args.id))
      if (!goal) throw new VaultError('notFound', 'no such goal')
      return structuredClone(goal)
    }

    case 'new_goal': {
      const now = new Date().toISOString()
      return {
        id: `g-${takeId()}`,
        areaId: str(args.areaId),
        title: str(args.title).trim(),
        notes: '',
        status: 'active',
        horizon: null,
        sortOrder: goals.length,
        createdAt: now,
        updatedAt: now,
        completedAt: null,
        // A goal made now starts at Nudge; a migrated one is Quiet.
        attention: 'nudge',
      }
    }

    case 'save_goal':
    case 'save_goals': {
      const incoming = (cmd === 'save_goal' ? [args.goal] : (args.goals ?? [])) as Goal[]
      for (const goal of incoming) {
        if (!areas.some((r) => r.id === goal.areaId)) {
          throw new VaultError('notFound', 'no such area')
        }
        const at = goals.findIndex((g) => g.id === goal.id)
        // The plan, the experiments and the reviews are the assistant's and
        // the plan screens': the stored ones are kept, as the real save does.
        const kept = at >= 0 ? goals[at]! : null
        const written: Goal = {
          ...structuredClone(goal),
          targets: normalisedTargets(goal.targets ?? []),
          plan: kept?.plan ?? null,
          experiments: kept?.experiments ?? [],
          reviews: kept?.reviews ?? [],
          drive: null,
        }
        if (at >= 0) goals[at] = written
        else goals.push(written)
      }
      return undefined
    }

    case 'delete_goal': {
      const at = goals.findIndex((g) => g.id === str(args.id))
      if (at >= 0) goals.splice(at, 1)
      return undefined
    }

    case 'time_by_purpose':
      return balanceReport(str(args.from), str(args.to))

    case 'goal_activity':
      return goalActivity(str(args.id))
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

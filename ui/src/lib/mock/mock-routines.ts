// Routines, their runs and the starting points offered for a new one. The
// records other parts of the mock read too are in `mock-db.ts`.

import type {
  BriefBook,
  BriefKind,
  BriefTap,
  HouseRules,
  Routine,
  RoutineInfo,
  RoutineRun,
  RunQuery,
  RoutineTemplate,
  Trigger,
  Weekday,
} from '../types'
import { VaultError } from '../types'
import { ordinal } from '../assistant/dream'
import { mockBrief, mockBriefRoutine, mockBriefRun } from './mock-brief'
import { routines, runs, takeId } from './mock-db'

/** The trigger in words. The real one derives this in Rust; see `Trigger`. */
function describeTrigger(t: Trigger): string {
  if (t.type === 'manual') return 'Only when you ask'
  if (t.type === 'taskDue')
    return t.leadDays === 1 ? 'The day before a task is due' : 'When a task falls due'
  if (t.type === 'beforeEvent') return `${t.leadMinutes} minutes before a meeting`
  // The monthly dream's own shape: a day of the month rather than of the
  // week. See `monthlySchedule` in `dream.ts`, which the interface also
  // computes for itself so this is not the only place it can come from.
  if (t.dayOfMonth != null) return `Monthly on the ${ordinal(t.dayOfMonth)} at ${t.at}`
  const days = t.days
  if (days.length === 0 || days.length === 7) return `Every day at ${t.at}`
  const weekdays = ['mon', 'tue', 'wed', 'thu', 'fri']
  if (days.length === 5 && weekdays.every((d) => days.includes(d as Weekday))) {
    return `Weekdays at ${t.at}`
  }
  if (days.length === 2 && days.includes('sat') && days.includes('sun')) {
    return `Weekends at ${t.at}`
  }
  const named = days.join(', ')
  return `${named.charAt(0).toUpperCase()}${named.slice(1)} at ${t.at}`
}

/** Roughly when a schedule next fires. Good enough for a demo build. */
function nextSlot(t: Extract<Trigger, { type: 'schedule' }>): string {
  const [hour, minute] = t.at.split(':').map(Number)
  const next = new Date()
  next.setHours(hour ?? 7, minute ?? 0, 0, 0)
  if (next.getTime() <= Date.now()) next.setDate(next.getDate() + 1)
  return next.toISOString()
}

// No morning brief here: the briefs are the application's own, in Settings →
// Briefs, as in `domains::routines::templates`.
const TEMPLATES: RoutineTemplate[] = [
  {
    name: 'Weekly review',
    instructions:
      'Look back over the last seven days: where the time went by area, which goals were touched and which were not, how each goal and habit stood against its targets, and what is still open. Write it up as a note. Be honest about the areas that got nothing.',
    trigger: { type: 'schedule', at: '17:00', days: ['fri'] },
    note: 'An honest account of the week, written down.',
    available: true,
  },
  {
    name: 'Weekend planner',
    instructions:
      'Look at the weekend: what is on the calendar, what is due, which parts of my life have had no time this week, and which goals are still short of a weekly time target. Suggest a shape for Saturday and Sunday and block out time for two or three things worth doing, filed under the goal they are for. Leave plenty unbooked.',
    trigger: { type: 'schedule', at: '18:00', days: ['thu'] },
    note: 'Something planned for the weekend, before it arrives.',
    available: true,
  },
  {
    name: 'Something to read',
    instructions:
      'Look at what is on my shelves and what I have finished lately. Pick two or three things from what is already there that fit what I seem interested in, and write me a note saying why each one.',
    trigger: { type: 'schedule', at: '20:00', days: ['sun'] },
    note: 'A nudge towards what is already on the shelf.',
    available: true,
  },
  {
    name: 'Meeting prep',
    instructions:
      'Before this meeting, look through my journal, my tasks and my notes for anything about the people in it or the subject, and write me a short note: who they are, what we last said, and what is outstanding.',
    trigger: { type: 'beforeEvent', leadMinutes: 60, areaId: null },
    note: 'Who is coming, and what you last said to them.',
    available: true,
  },
]

/** What `brief_book` answers: nothing tapped, and weekends off. */
const book: BriefBook = {
  rules: { daysOff: ['sat', 'sun'], festivals: [], first: [], evenings: [], connections: false },
  inHand: [],
  notThem: [],
  quiet: [],
}

function tap(t: BriefTap) {
  const set = <T>(list: T[], value: T, same: (a: T) => boolean) => {
    const rest = list.filter((a) => !same(a))
    return t.on ? [...rest, value] : rest
  }
  if (t.what === 'inHand') {
    const mark = { key: t.key, on: new Date().toISOString().slice(0, 10) }
    book.inHand = set(book.inHand, mark, (m) => m.key === t.key)
  } else if (t.what === 'notThem') {
    book.notThem = set(book.notThem, t.itemId, (id) => id === t.itemId)
  } else {
    book.quiet = set(book.quiet, t.day, (d) => d === t.day)
  }
}

export const MOCK_ROUTINE_COMMANDS: ReadonlySet<string> = new Set([
  'list_routines',
  'new_routine',
  'save_routine',
  'delete_routine',
  'set_brief',
  'briefs',
  'brief_book',
  'save_house_rules',
  'tap_brief',
  'run_routine',
  'list_runs',
  'get_run',
  'delete_run',
  'mark_runs_seen',
  'unseen_runs',
  'routine_templates',
])

/** Answers the commands above, as the service would. */
export function mockRoutines(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_routines':
      return routines.map((r) => ({
        ...r,
        when: describeTrigger(r.trigger),
        nextDue: r.enabled && r.trigger.type === 'schedule' ? nextSlot(r.trigger) : undefined,
      })) satisfies RoutineInfo[]

    case 'new_routine':
      return {
        id: `ro-${takeId()}`,
        name: '',
        instructions: '',
        trigger: { type: 'schedule', at: '07:00', days: [] },
        graceMinutes: 60,
        enabled: true,
        delivery: { ask: false },
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
      } satisfies Routine

    case 'save_routine': {
      const next = { ...(args.routine as Routine), updatedAt: new Date().toISOString() }
      const at = routines.findIndex((r) => r.id === next.id)
      if (at < 0) routines.push(next)
      else routines[at] = next
      return next
    }

    case 'delete_routine': {
      if (routines.find((r) => r.id === args.id)?.kind?.type === 'dream') {
        throw new VaultError(
          'invalid',
          'a dream belongs to the application; turn dreaming off in Settings instead',
        )
      }
      if (routines.find((r) => r.id === args.id)?.kind?.type === 'brief') {
        throw new VaultError(
          'invalid',
          'a brief belongs to the application; switch it on or off in Settings → Briefs instead',
        )
      }
      const at = routines.findIndex((r) => r.id === args.id)
      if (at >= 0) routines.splice(at, 1)
      for (let i = runs.length - 1; i >= 0; i -= 1) {
        if (runs[i]!.routineId === args.id) runs.splice(i, 1)
      }
      return undefined
    }

    case 'set_brief': {
      const kind = args.kind as BriefKind
      let routine = routines.find((r) => r.kind?.type === 'brief' && r.kind.brief === kind)
      if (!routine) {
        routine = mockBriefRoutine(`ro-${takeId()}`, kind)
        routines.push(routine)
      }
      routine.enabled = args.on === true
      routine.updatedAt = new Date().toISOString()
      return { ...routine }
    }

    case 'brief_book':
      return structuredClone(book)

    case 'save_house_rules':
      book.rules = structuredClone(args.rules as HouseRules)
      return structuredClone(book)

    case 'tap_brief':
      tap(args.tap as BriefTap)
      return structuredClone(book)

    case 'briefs': {
      const kind = (args.kind ?? null) as BriefKind | null
      const limit = typeof args.limit === 'number' ? args.limit : 14
      return runs
        .filter((r) => r.brief && (kind === null || r.brief.kind === kind))
        .sort((a, b) => b.startedAt.localeCompare(a.startedAt))
        .slice(0, limit)
    }

    case 'run_routine': {
      const routine = routines.find((r) => r.id === args.id)
      if (!routine) throw new VaultError('not_found', 'no such routine')
      // A brief writes a brief: the demo's own day, made now.
      if (routine.kind?.type === 'brief') {
        const made = mockBriefRun(
          `run-${takeId()}`,
          routine.id,
          mockBrief(routine.kind.brief),
          new Date(),
        )
        made.brief!.digest.sections = routine.kind.sections
        made.brief!.parts = made.brief!.parts.filter(
          (p) =>
            !p.section ||
            // "Worth doing" is chosen, not a section switched on.
            p.section === 'occasions' ||
            routine.kind?.type !== 'brief' ||
            routine.kind.sections.includes(p.section),
        )
        runs.unshift(made)
        return made
      }
      // The real one queues and lets the scheduler do it. There is no
      // scheduler here, so this finishes at once and says something plausible
      // -- the demo build has no model to ask.
      const run: RoutineRun = {
        id: `run-${takeId()}`,
        routineId: routine.id,
        routineName: routine.name,
        startedAt: new Date().toISOString(),
        finishedAt: new Date().toISOString(),
        outcome: 'done',
        reason: '',
        summary: 'There is no model configured in the demo build, so this is a stand-in.',
        seen: false,
        steps: 0,
      }
      runs.unshift(run)
      return run
    }

    case 'list_runs': {
      const q = (args.query ?? {}) as RunQuery
      let rows = [...runs]
      if (q.routineId) rows = rows.filter((r) => r.routineId === q.routineId)
      if (q.unseen != null) rows = rows.filter((r) => r.seen === !q.unseen)
      if (q.outcomes?.length) rows = rows.filter((r) => q.outcomes!.includes(r.outcome))
      rows.sort((a, b) => b.startedAt.localeCompare(a.startedAt))
      rows = rows.slice(0, q.limit ?? rows.length)
      // `slim`: the runs pane never reads a brief, so the server leaves it out.
      return args.slim ? rows.map((r) => ({ ...r, brief: null })) : rows
    }

    case 'get_run': {
      const found = runs.find((r) => r.id === args.id)
      if (!found) throw new VaultError('not_found', 'no such run')
      return found
    }

    case 'delete_run': {
      const at = runs.findIndex((r) => r.id === args.id)
      if (at >= 0) runs.splice(at, 1)
      return undefined
    }

    case 'mark_runs_seen': {
      const ids = (args.ids ?? []) as string[]
      for (const run of runs) {
        if (ids.length === 0 || ids.includes(run.id)) run.seen = true
      }
      return undefined
    }

    case 'unseen_runs':
      return runs.filter((r) => !r.seen).length

    case 'routine_templates':
      return TEMPLATES
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

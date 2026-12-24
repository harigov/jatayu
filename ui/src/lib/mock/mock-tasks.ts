// Projects, tasks and the blocks of time on them, as the mock keeps them. The
// records other parts of the mock read too are in `mock-db.ts`.

import type {
  Workout,
  BlockKind,
  BlockQuery,
  BlockSubject,
  Recurrence,
  Project,
  Task,
  TaskQuery,
  TaskStats,
  TaskStatus,
  TimeBlock,
} from '../types'
import { VaultError, isOpen, priorityRank } from '../types'
import { DEFAULT_COLORS } from '../colors'
import { addDays, blockKindFor, minutesBetween } from '../time'
import { expandDays } from '../calendar/recurrence'
import { mockHealth } from './mock-health'
import { str, day, projects, tasks, blocks, MOCK_SERIES_DAYS, localDayOf, takeId } from './mock-db'

/**
 * A string argument off the command bridge.
 *
 * Arguments arrive as `unknown`, because this file stands in for a process
 * that receives JSON. `String(x)` on an object does not fail -- it yields
 * "[object Object]" -- which in a fake backend is a silent wrong answer
 * rather than a loud one. Narrow, and fall back when the shape is not what
 * was expected.
 */
/** A copy of `b` with its kind set by the clock, as the vault does on save. */
function settled(b: TimeBlock): TimeBlock {
  const copy = structuredClone(b)
  copy.kind = blockKindFor(copy.start, minutesBetween(copy.start, copy.end))
  return copy
}

/** Open tasks grouped by project; `null` is the inbox. Mirrors the SQL. */
function openPerProject(): Map<string | null, number> {
  const out = new Map<string | null, number>()
  for (const t of tasks) {
    if (!isOpen(t.status)) continue
    const key = t.projectId ?? null
    out.set(key, (out.get(key) ?? 0) + 1)
  }
  return out
}

function putTask(t: Task) {
  const i = tasks.findIndex((x) => x.id === t.id)
  if (i >= 0) tasks[i] = structuredClone(t)
  else tasks.push(structuredClone(t))
}

/**
 * `Vault::save_task_by_owner`: what the owner's save does beyond writing.
 *
 * The core keeps `origin` and a session's `workoutId`, `unlinked` and
 * `placeholder`; sets the time pin when the day or hour changed and the
 * content pin when a session's items did; takes the incoming pins when they
 * are the only difference (an unpin); and, when a repeating task goes Done,
 * writes the next one.
 */
function saveTaskByOwner(incoming: Task) {
  const next = structuredClone(incoming)
  const old = tasks.find((x) => x.id === next.id)
  if (old) {
    next.origin = old.origin
    if (next.session && old.session) {
      next.session.workoutId = old.session.workoutId ?? null
      next.session.unlinked = old.session.unlinked ?? false
      next.session.placeholder = old.session.placeholder ?? false
    }
    const bare = (t: Task) => ({ ...t, pins: undefined, updatedAt: undefined })
    if (JSON.stringify(bare(old)) !== JSON.stringify(bare(next))) {
      const time =
        (old.dueDate ?? null) !== (next.dueDate ?? null) ||
        (old.dueTime ?? null) !== (next.dueTime ?? null) ||
        (old.startDate ?? null) !== (next.startDate ?? null)
      const content =
        JSON.stringify(old.session?.items ?? []) !== JSON.stringify(next.session?.items ?? []) ||
        !!old.session?.test !== !!next.session?.test
      next.pins = {
        time: !!next.pins?.time || time,
        content: !!next.pins?.content || content,
      }
    }
  }
  putTask(next)
  if (!(old && old.status !== 'done' && next.status === 'done' && next.repeat)) return
  // The completed one drops its repeat, so saving it again writes no second copy.
  const done = tasks.find((x) => x.id === next.id)!
  const repeat = next.repeat
  done.repeat = null
  const completed = day(0)
  const finished = next.completedAt ? localDayOf(next.completedAt) : completed
  const from = old.dueDate ?? finished
  const after = from > finished ? from : finished
  let due: string | undefined
  if (repeat.every.kind === 'sinceLastDone') {
    due = addDays(finished, repeat.every.days)
  } else {
    due = expandDays(repeat.every.rule, from, addDays(after, 800), 800).find((d) => d > after)
  }
  if (!due) return
  const now = new Date().toISOString()
  tasks.push({
    ...structuredClone({ ...next, repeat }),
    id: `t-${takeId()}`,
    status: 'todo',
    completedAt: null,
    dueDate: due,
    ...(repeat.time ? { dueTime: repeat.time } : {}),
    origin: 'repeat',
    pins: {},
    deferrals: 0,
    deferredFrom: [],
    createdAt: now,
    updatedAt: now,
  })
}

/** `roots` plus every task nested under them, at any depth. */
function subtreeOf(roots: string[]): Set<string> {
  const out = new Set(roots)
  let grew = true
  while (grew) {
    grew = false
    for (const t of tasks) {
      if (t.parentId && out.has(t.parentId) && !out.has(t.id)) {
        out.add(t.id)
        grew = true
      }
    }
  }
  return out
}

function dropTasks(doomed: Set<string>) {
  for (let i = tasks.length - 1; i >= 0; i--) {
    if (doomed.has(tasks[i]!.id)) tasks.splice(i, 1)
  }
  for (let i = blocks.length - 1; i >= 0; i--) {
    const s = blocks[i]!.subject
    if (s.type === 'task' && doomed.has(s.id)) blocks.splice(i, 1)
  }
}

/**
 * The JavaScript twin of `TaskQuery::matches` and `apply` in the core.
 *
 * It has to agree with the Rust, or the interface would be designed against
 * behaviour the real backend does not have -- which is the one way a mock
 * this thorough can still mislead.
 */
function applyTaskQuery(q: TaskQuery): Task[] {
  let rows = tasks.filter((t) => {
    const project = q.project ?? { scope: 'any' }
    if (project.scope === 'inbox' && t.projectId) return false
    if (project.scope === 'project' && t.projectId !== project.id) return false

    const parent = q.parent ?? { scope: 'any' }
    if (parent.scope === 'topLevel' && t.parentId) return false
    if (parent.scope === 'of' && t.parentId !== parent.id) return false

    if (q.statuses?.length && !q.statuses.includes(t.status)) return false
    // Sessions: any, none, or only them -- and only one goal's.
    if (q.sessions != null && !!t.session !== q.sessions) return false
    if (q.sessionGoal && t.session?.goalId !== q.sessionGoal) return false
    if (q.priorityAtLeast && priorityRank(t.priority) < priorityRank(q.priorityAtLeast)) {
      return false
    }
    if (q.hasDue != null && !!t.dueDate !== q.hasDue) return false
    // An undated task is outside every date window, not inside all of them.
    if (q.dueFrom || q.dueTo) {
      if (!t.dueDate) return false
      if (q.dueFrom && t.dueDate < q.dueFrom) return false
      if (q.dueTo && t.dueDate > q.dueTo) return false
    }
    if (q.text?.trim()) {
      const hay = `${t.title}\n${t.notes}\n${t.tags.join(' ')}`.toLowerCase()
      if (!hay.includes(q.text.trim().toLowerCase())) return false
    }
    return (q.tags ?? []).every((want) =>
      t.tags.some((have) => have.toLowerCase() === want.toLowerCase()),
    )
  })

  const byOrder = (a: Task, b: Task) =>
    a.sortOrder - b.sortOrder || a.createdAt.localeCompare(b.createdAt)
  rows = [...rows].sort((a, b) => {
    switch (q.sort ?? 'manual') {
      case 'dueAsc':
        if (!a.dueDate && !b.dueDate) return byOrder(a, b)
        if (!a.dueDate) return 1
        if (!b.dueDate) return -1
        return a.dueDate.localeCompare(b.dueDate) || byOrder(a, b)
      case 'priorityDesc':
        return priorityRank(b.priority) - priorityRank(a.priority) || byOrder(a, b)
      case 'createdDesc':
        return b.createdAt.localeCompare(a.createdAt)
      case 'updatedDesc':
        return b.updatedAt.localeCompare(a.updatedAt)
      case 'completedDesc':
        return (b.completedAt ?? '').localeCompare(a.completedAt ?? '')
      case 'titleAsc':
        return a.title.localeCompare(b.title)
      default:
        return byOrder(a, b)
    }
  })

  const from = q.offset ?? 0
  return rows.slice(from, q.limit ? from + q.limit : undefined).map((t) => structuredClone(t))
}

export const MOCK_TASK_COMMANDS: ReadonlySet<string> = new Set([
  'list_projects',
  'new_project',
  'save_project',
  'delete_project',
  'list_tasks',
  'get_task',
  'new_task',
  'save_task',
  'save_tasks',
  'record_session',
  'unlink_session',
  'delete_task',
  'list_blocks',
  'new_block',
  'save_block',
  'delete_block',
  'save_block_series',
  'delete_block_series',
  'task_tags',
  'task_stats',
])

/** Answers the commands above, as the service would. */
export function mockTasks(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    // ── The task domain ──────────────────────────────────────────────

    case 'list_projects':
      return [...projects].sort((a, b) => a.sortOrder - b.sortOrder)

    case 'new_project': {
      const now = new Date().toISOString()
      return {
        id: `p-${takeId()}`,
        name: args.name as string,
        notes: '',
        color: DEFAULT_COLORS[projects.length % DEFAULT_COLORS.length]!,
        icon: '\u{1f5c2}\u{fe0f}',
        status: 'active',
        priority: 'none',
        tags: [],
        sortOrder: projects.length,
        createdAt: now,
        updatedAt: now,
      } satisfies Project
    }

    case 'save_project': {
      const p = args.project as Project
      const i = projects.findIndex((x) => x.id === p.id)
      if (i >= 0) projects[i] = structuredClone(p)
      else projects.push(structuredClone(p))
      return undefined
    }

    case 'delete_project': {
      const id = args.id as string
      const doomed = subtreeOf(tasks.filter((t) => t.projectId === id).map((t) => t.id))
      dropTasks(doomed)
      for (let i = blocks.length - 1; i >= 0; i--) {
        const subject = blocks[i]!.subject
        if (subject.type === 'project' && subject.id === id) blocks.splice(i, 1)
      }
      projects.splice(
        projects.findIndex((p) => p.id === id),
        1,
      )
      return undefined
    }

    case 'list_tasks': {
      return applyTaskQuery(args.query ?? {})
    }

    case 'get_task': {
      const t = tasks.find((x) => x.id === args.id)
      if (!t) throw new VaultError('not_found', 'task not found')
      return structuredClone(t)
    }

    case 'new_task': {
      const now = new Date().toISOString()
      return {
        id: `t-${takeId()}`,
        projectId: (args.projectId as string | null) ?? null,
        parentId: (args.parentId as string | null) ?? null,
        title: '',
        notes: '',
        status: (args.status as TaskStatus | null) ?? 'todo',
        priority: 'none',
        tags: [],
        sortOrder: 0,
        createdAt: now,
        updatedAt: now,
      } satisfies Task
    }

    case 'save_task':
      saveTaskByOwner(args.task as Task)
      return undefined

    case 'save_tasks':
      for (const t of args.tasks as Task[]) saveTaskByOwner(t)
      return undefined

    // `Vault::record_session`: how it went, on the session and on the
    // workout it is linked to.
    case 'record_session': {
      const task = tasks.find((t) => t.id === args.id)
      if (!task?.session) throw new VaultError('not_found', 'That is not a session.')
      const effort = (args.effort as number | null | undefined) ?? null
      if (effort != null && (!Number.isInteger(effort) || effort < 1 || effort > 10)) {
        throw new VaultError('invalid', 'Effort is a whole number from 1 to 10.')
      }
      task.session.effort = effort
      task.session.felt = typeof args.felt === 'string' ? args.felt.trim() : ''
      task.updatedAt = new Date().toISOString()
      const workoutId = task.session.workoutId
      if (workoutId && effort != null) {
        const detail = mockHealth('get_workout', { id: workoutId }) as { workout: Workout }
        mockHealth('save_workout', { workout: { ...detail.workout, effort } })
      }
      return structuredClone(task)
    }

    // `Vault::unlink_session`: the matched workout was not this session.
    case 'unlink_session': {
      const task = tasks.find((t) => t.id === args.id)
      if (!task?.session) throw new VaultError('not_found', 'That is not a session.')
      task.session.unlinked = true
      task.session.workoutId = null
      task.status = 'todo'
      task.completedAt = null
      task.updatedAt = new Date().toISOString()
      return structuredClone(task)
    }

    case 'delete_task':
      dropTasks(subtreeOf([args.id as string]))
      return undefined

    case 'list_blocks': {
      const q = (args.query ?? {}) as BlockQuery
      return blocks
        .filter((b) => {
          if (q.from && b.localDate < q.from) return false
          if (q.to && b.localDate > q.to) return false
          if (q.kind && b.kind !== q.kind) return false
          if (q.taskId && !(b.subject.type === 'task' && b.subject.id === q.taskId)) return false
          if (q.projectId && !(b.subject.type === 'project' && b.subject.id === q.projectId)) {
            return false
          }
          return true
        })
        .sort((a, b) => a.start.localeCompare(b.start))
        .map((b) => structuredClone(b))
    }

    case 'new_block': {
      const start = new Date(args.start as string)
      const minutes = args.minutes as number
      const now = new Date().toISOString()
      const p = (n: number) => String(n).padStart(2, '0')
      return {
        id: `b-${takeId()}`,
        subject: args.subject as BlockSubject,
        title: '',
        start: start.toISOString(),
        end: new Date(start.getTime() + minutes * 60_000).toISOString(),
        localDate: `${start.getFullYear()}-${p(start.getMonth() + 1)}-${p(start.getDate())}`,
        tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
        allDay: false,
        kind: (args.kind as BlockKind | null) ?? 'planned',
        notes: '',
        tags: [],
        createdAt: now,
        updatedAt: now,
      } satisfies TimeBlock
    }

    case 'save_block': {
      // The vault decides plan or time spent by the clock; this mirrors the
      // rule without `Vault::settle_blocks`' overlap exception.
      const b = settled(args.block as TimeBlock)
      const i = blocks.findIndex((x) => x.id === b.id)
      if (i >= 0) blocks[i] = b
      else blocks.push(b)
      return undefined
    }

    case 'delete_block':
      blocks.splice(
        blocks.findIndex((b) => b.id === args.id),
        1,
      )
      return undefined

    // Mirrors `Vault::save_block_series`: the block becomes the head of a
    // series, every later block of the series it was already in is
    // replaced, and the copies are written out -- twelve weeks of them here,
    // where the real one writes two years.
    case 'save_block_series': {
      const block = structuredClone(args.block as TimeBlock)
      const rule = (args.recurrence as Recurrence | null | undefined) ?? null
      const stored = blocks.find((b) => b.id === block.id)
      const old = stored?.series ?? block.series ?? null
      const from = stored && stored.start < block.start ? stored.start : block.start
      if (old) {
        for (let i = blocks.length - 1; i >= 0; i--) {
          const b = blocks[i]!
          if (b.id !== block.id && b.series?.id === old.id && b.start >= from) blocks.splice(i, 1)
        }
      }
      const now = new Date().toISOString()
      const head: TimeBlock = {
        ...block,
        updatedAt: now,
        series: rule ? { id: block.id, rule: structuredClone(rule) } : null,
      }
      const written: TimeBlock[] = [settled(head)]
      if (rule) {
        const first = new Date(head.start)
        const length = Date.parse(head.end) - first.getTime()
        const through = addDays(head.localDate, MOCK_SERIES_DAYS)
        for (const d of expandDays(rule, head.localDate, through, 200).slice(1)) {
          const [y = 1970, m = 1, dd = 1] = d.split('-').map(Number)
          const start = new Date(first)
          start.setFullYear(y, m - 1, dd)
          written.push({
            ...structuredClone(head),
            id: `b-${takeId()}`,
            start: start.toISOString(),
            end: new Date(start.getTime() + length).toISOString(),
            localDate: d,
            kind: blockKindFor(start.toISOString(), length / 60_000),
            createdAt: now,
            updatedAt: now,
          })
        }
      }
      const at = blocks.findIndex((b) => b.id === head.id)
      if (at >= 0) blocks[at] = written[0]!
      else blocks.push(written[0]!)
      blocks.push(...written.slice(1))
      return structuredClone(written)
    }

    // Mirrors `Vault::delete_block_series`: from this block on, or all of
    // it -- and a block that does not repeat is refused, not deleted alone.
    case 'delete_block_series': {
      const block = blocks.find((b) => b.id === args.id)
      if (!block) throw new VaultError('not_found', `block ${str(args.id)} not found`)
      const series = block.series
      if (!series) throw new VaultError('invalid', 'that block does not repeat')
      const all = args.scope === 'all'
      const doomed = blocks
        .filter(
          (b) => b.series?.id === series.id && (all || b.start >= block.start || b.id === block.id),
        )
        .map((b) => b.id)
      for (let i = blocks.length - 1; i >= 0; i--) {
        if (doomed.includes(blocks[i]!.id)) blocks.splice(i, 1)
      }
      return doomed
    }

    case 'task_tags': {
      const counts = new Map<string, number>()
      for (const tags of [
        ...projects.map((p) => p.tags),
        ...tasks.map((t) => t.tags),
        ...blocks.map((b) => b.tags),
      ]) {
        for (const tag of tags) counts.set(tag, (counts.get(tag) ?? 0) + 1)
      }
      return [...counts]
        .map(([tag, count]) => ({ tag, count }))
        .sort((a, b) => b.count - a.count || a.tag.localeCompare(b.tag))
    }

    case 'task_stats': {
      const minutes = (kind: BlockKind) =>
        blocks
          .filter((b) => b.kind === kind)
          .reduce(
            (sum, b) =>
              sum + Math.max(0, Math.round((Date.parse(b.end) - Date.parse(b.start)) / 60_000)),
            0,
          )
      return {
        projects: projects.length,
        activeProjects: projects.filter((p) => p.status === 'active' || p.status === 'paused')
          .length,
        tasks: tasks.length,
        openTasks: tasks.filter((t) => isOpen(t.status)).length,
        doneTasks: tasks.filter((t) => t.status === 'done').length,
        blocks: blocks.length,
        loggedMinutes: minutes('actual'),
        plannedMinutes: minutes('planned'),
        dueToday: tasks.filter((t) => isOpen(t.status) && t.dueDate && t.dueDate <= day(0)).length,
        overdue: tasks.filter((t) => isOpen(t.status) && t.dueDate && t.dueDate < day(0)).length,
        openByProject: [...openPerProject()].map(([projectId, open]) => ({
          projectId,
          open,
        })),
      } satisfies TaskStats
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

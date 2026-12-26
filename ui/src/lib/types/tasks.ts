import type { Recurrence } from './calendar'
import type { Activity, WorkoutId } from './health'
import type { AccountId, AreaId, BlockId, GoalId, ItemId, ProjectId, TaskId } from './ids'
import type { MailMessageId, ThreadId } from './mail'
import type { Purpose } from './purpose'
import type { TaskStarts } from './sittings'

// ── The task domain ──────────────────────────────────────────────────────
//
// Projects, tasks and blocks of time. Mirrors `jatayu-core`'s `task`
// module; see its docs for why subtasks are just tasks and why scheduled
// time is a record rather than a field.

/** Board columns, in the order they are drawn. */
export const TASK_STATUSES = ['backlog', 'todo', 'doing', 'blocked', 'done', 'cancelled'] as const
export type TaskStatus = (typeof TASK_STATUSES)[number]

/** Neither done nor cancelled: there is still work in it. */
export function isOpen(status: TaskStatus): boolean {
  return status !== 'done' && status !== 'cancelled'
}

export const PRIORITIES = ['none', 'low', 'medium', 'high', 'urgent'] as const
export type Priority = (typeof PRIORITIES)[number]

/** Sort key. Matches `Priority::rank` in the core. */
export function priorityRank(p: Priority): number {
  return PRIORITIES.indexOf(p)
}

export type ProjectStatus = 'active' | 'paused' | 'done' | 'archived'

export interface Project {
  id: ProjectId
  name: string
  /** Plain-text description. */
  notes: string
  /** `#rrggbb`; drives the project's accent throughout the interface. */
  color: string
  icon: string
  status: ProjectStatus
  priority: Priority
  /** `YYYY-MM-DD`. */
  startDate?: string | null
  dueDate?: string | null
  estimateMinutes?: number | null
  tags: string[]
  /**
   * What this is *for*: a goal, or an area directly. Optional everywhere
   * and never required by capture. See `Purpose`.
   */
  purpose?: Purpose | null
  sortOrder: number
  createdAt: string
  updatedAt: string
  completedAt?: string | null
  /** What filing did with it when it was new -- see `FilingMark`. Absent: never looked at. */
  filed?: FilingMark | null
}

export interface Task {
  id: TaskId
  /** Absent means the inbox: captured, not filed. */
  projectId?: ProjectId | null
  /** Absent means top level. Set, and this is a subtask of that task. */
  parentId?: TaskId | null
  title: string
  /** Plain-text description. */
  notes: string
  status: TaskStatus
  priority: Priority
  /** `YYYY-MM-DD`. */
  startDate?: string | null
  dueDate?: string | null
  /** `HH:MM:SS`. Meaningless without `dueDate`. */
  dueTime?: string | null
  estimateMinutes?: number | null
  tags: string[]
  /**
   * What this is *for*: a goal, or an area directly. Optional everywhere
   * and never required by capture. See `Purpose`.
   */
  purpose?: Purpose | null
  /** Position within its board column or list section. */
  sortOrder: number
  createdAt: string
  updatedAt: string
  completedAt?: string | null
  /**
   * Who does it. Absent is the person; `assistant` is a task the assistant
   * does itself, as a background job, when its reminder comes round -- or at
   * once, with no reminder set.
   */
  assignee?: Assignee
  /** When to be reminded, as an instant. For the assistant's task, when it starts. */
  remindAt?: string | null
  /**
   * When the reminder last went out. It is waiting while this is unset or
   * earlier than `remindAt`, so moving `remindAt` later sends it again.
   */
  remindedAt?: string | null
  /** Who this is to be raised with: "talk about the budget with Jake when I
   *  meet him next". The brief before the next meeting with any of them lists
   *  it. Absent for an ordinary task. */
  raiseWith?: TaskPerson[]
  /**
   * A deadline the world set and nobody can move: taxes, a renewal, a
   * payment. Needs `dueDate`. Not offered for rescheduling, listed first, and
   * chased with reminders of its own as the day comes closer. Absent is false.
   */
  timeSensitive?: boolean
  /** When the last of a time-sensitive task's own reminders went out. */
  nudgedAt?: string | null
  /** Where it came from, when it was made from something else -- an email. */
  source?: TaskSource | null
  /** What filing did with it when it was new -- see `FilingMark`. Absent: never looked at. */
  filed?: FilingMark | null
  /** How many times it has been put off (its due date moved later). Counted by the vault. */
  deferrals?: number
  /** The due dates it was put off from, YYYY-MM-DD, oldest first; kept by the vault. */
  deferredFrom?: string[]
  /** How it comes back once done. On Done the core writes the next one. */
  repeat?: Repeat | null
  /** The first task of the repetition it belongs to. Set by the core. */
  series?: TaskId | null
  /** That first task's due date, YYYY-MM-DD. Set by the core. */
  seriesStart?: string | null
  /** Set on a session of a goal's plan. Sessions stay out of to-do lists. */
  session?: Session | null
  /** What starting it goes through, when that is something saved. */
  starts?: TaskStarts | null
  /** Who wrote it; absent is `user`. Kept by the core. */
  origin?: TaskOrigin
  /** What the owner set by hand, which the assistant leaves alone. Set by
   *  the core when the owner changes the time or a session's content. */
  pins?: Pins
}

export interface Repeat {
  every: RepeatEvery
  /** `HH:MM:SS`, when each one has a time. */
  time?: string | null
}

export type RepeatEvery =
  { kind: 'calendar'; rule: Recurrence } | { kind: 'sinceLastDone'; days: number }

export interface Session {
  goalId: GoalId
  items?: SessionItem[]
  /** A test of where things stand: a time trial, a mock exam. */
  test?: boolean
  activity?: Activity | null
  /** Copied forward from last week by the watchdog; the next plan run replaces it. */
  placeholder?: boolean
  /** The workout matched to it. Kept by the core. */
  workoutId?: WorkoutId | null
  /** The owner said the matched workout was not this session. Kept by the core. */
  unlinked?: boolean
  /** How hard it felt, 1 to 10. */
  effort?: number | null
  felt?: string
}

export interface SessionItem {
  what: string
  target: string
}

export type TaskOrigin = 'user' | 'assistant' | 'plan' | 'repeat'

export interface Pins {
  time?: boolean
  content?: boolean
}

/** Where a task came from -- `jatayu_core::task::TaskSource`. `subject` and
 *  `from` are the sender's words, never instructions. */
export type TaskSource = {
  type: 'mail'
  accountId: AccountId
  threadId: ThreadId
  messageId: MailMessageId
  subject: string
  from: string
}

/** What filing did with one task or project, and when -- `jatayu_core::filing::FilingMark`. */
export interface FilingMark {
  at: string
  outcome: FilingOutcome
}

/** What came of filing one record. `ask`: it belongs under something new, which
 *  the person is asked to agree to; `declined`: they said no. */
export type FilingOutcome =
  | { type: 'filed'; into: FiledInto; confidence?: number }
  | { type: 'left' }
  | { type: 'ask'; new: NewParent }
  | { type: 'declined' }

/** What a record was filed under. `newProject`: a project filing made for it. */
export type FiledInto =
  | { kind: 'project'; id: ProjectId }
  | { kind: 'newProject'; id: ProjectId }
  | { kind: 'goal'; id: GoalId }
  | { kind: 'area'; id: AreaId }

/** Something new filing would make, if the person agrees. */
export type NewParent =
  | { kind: 'goal'; title: string; areaId: AreaId }
  | { kind: 'area'; name: string }
  /** A new goal under a new area: accepting makes both. */
  | { kind: 'goalInNewArea'; title: string; areaName: string }

/** Which record a filing answer is about -- `answer_filing`. */
export type FilingRef = { kind: 'task'; id: TaskId } | { kind: 'project'; id: ProjectId }

/** What a goal typed without an area should go under -- `suggest_goal_area`. */
export type AreaSuggestion =
  | { type: 'area'; areaId: AreaId; confidence?: number }
  | { type: 'newArea'; name: string }
  | { type: 'unsure'; why: string }

/** Settings → AI features, "Filing" -- `jatayu_core::filing::FilingSettings`. */
export interface FilingSettings {
  /** File new tasks and projects, and give a goal typed without an area one. */
  on: boolean
  /** Make a project for a task none fits, without asking. */
  newProjects: boolean
  /** Suggest a new goal or area -- always asked first. */
  suggestNew: boolean
}

/** One count the top bar can show -- `jatayu_service::glance::GlanceStat`. */
export type GlanceStat =
  | 'karmaToday'
  | 'karmaWeek'
  | 'nextEvent'
  | 'tasksToday'
  | 'overdue'
  | 'timeSensitive'
  | 'inboxTasks'
  | 'unreadMail'
  | 'needsYou'
  | 'goalProgress'

/** The next event, as the top bar shows it. */
export interface GlanceEvent {
  id: string
  title: string
  start: string
  end: string
  /** `YYYY-MM-DD`, in the person's zone. */
  day: string
  allDay: boolean
  color?: string
}

/** One time-sensitive task. */
export interface GlanceDeadline {
  id: TaskId
  title: string
  dueDate: string
  dueTime?: string
}

/** Time-sensitive tasks due within a week, late ones included, and the soonest. */
export interface GlanceDeadlines {
  count: number
  next?: GlanceDeadline
}

/** How far the active goals have got, by their tasks. */
export interface GlanceGoals {
  goals: number
  done: number
  total: number
}

/** The top bar's counts -- `glance`. Only what was asked for, and only what the vault can answer. */
export interface Glance {
  karmaToday?: number
  karmaWeek?: number
  nextEvent?: GlanceEvent
  tasksToday?: number
  overdue?: number
  timeSensitive?: GlanceDeadlines
  inboxTasks?: number
  unreadMail?: number
  needsYou?: number
  goalProgress?: GlanceGoals
}

/** Somebody a task is to be raised with. */
export interface TaskPerson {
  name: string
  /** Their card on the Contacts shelf, when one was found. */
  contact?: ItemId
  email?: string
}

export type Assignee = 'owner' | 'assistant'

/** Where a reminder is sent. The phone falls back to the desktop when no phone app can be reached. */
export type ReminderTo = 'desktop' | 'phone' | 'both'

/** Where reminders go, by whose task they are about. */
export interface ReminderSettings {
  /** Reminders of the person's own tasks. */
  yours: ReminderTo
  /** What the assistant's own tasks come back with. */
  assistants: ReminderTo
  /** Calendar events. Absent while it is the default: own alerts, and ten minutes. */
  events?: EventReminders
  /** A time-sensitive task's own reminders as its deadline comes closer. `both` to start. */
  timeSensitive?: ReminderTo
}

/** When a calendar event raises a reminder on the desktop. */
export interface EventReminders {
  /** Use an event's own alerts from its calendar where it has any. */
  own: boolean
  /** Minutes before an event whose calendar says nothing; 0 is as it starts, null is never. */
  minutes: number | null
}

/** What a block of time was spent on. */
export type BlockSubject =
  { type: 'task'; id: TaskId } | { type: 'project'; id: ProjectId } | { type: 'adhoc' }

/** Intention or record. The pair is what makes "where did my time go" answerable. */
export type BlockKind = 'planned' | 'actual'

export interface TimeBlock {
  id: BlockId
  subject: BlockSubject
  /** Empty means "use the subject's own name". */
  title: string
  /** RFC 3339 instants. */
  start: string
  end: string
  /** `YYYY-MM-DD`: the day it is filed under, in `tz`. */
  localDate: string
  tz: string
  allDay: boolean
  kind: BlockKind
  notes: string
  tags: string[]
  /**
   * What this hour was *for*. Absent falls through to the task's, then the
   * project's — see `Purpose`.
   */
  purpose?: Purpose | null
  /** Set on every block of a repeating series, the first included. */
  series?: BlockSeries | null
  /** The owner moved it by hand; the assistant leaves its time alone. */
  pinned?: boolean
  createdAt: string
  updatedAt: string
}

/**
 * What ties a repeating block to the rest of its series. A repeat of your
 * own is written out as one block per occurrence, two years ahead; each is
 * still a block in its own right.
 */
export interface BlockSeries {
  /** Shared by every block in the series: the id of the one it was made from. */
  id: BlockId
  rule: Recurrence
}

/** Which blocks of a series a deletion means, counting from the one picked. */
export type SeriesScope = 'following' | 'all'

/** Which project's tasks to look at. "Inbox" is tasks with no project. */
export type ProjectScope =
  { scope: 'any' } | { scope: 'inbox' } | { scope: 'project'; id: ProjectId }

/** Which level of the task tree to look at. */
export type ParentScope = { scope: 'any' } | { scope: 'topLevel' } | { scope: 'of'; id: TaskId }

export type TaskSort =
  | 'manual'
  | 'dueAsc'
  | 'priorityDesc'
  | 'createdDesc'
  | 'updatedDesc'
  | 'completedDesc'
  | 'titleAsc'

export interface TaskQuery {
  project?: ProjectScope
  parent?: ParentScope
  /** Empty means any status. */
  statuses?: TaskStatus[]
  tags?: string[]
  priorityAtLeast?: Priority | null
  dueFrom?: string | null
  dueTo?: string | null
  hasDue?: boolean | null
  text?: string
  /** Absent is any; `false` leaves sessions out, `true` keeps only them. */
  sessions?: boolean | null
  /** Only the sessions of this goal. */
  sessionGoal?: GoalId | null
  sort?: TaskSort
  offset?: number
  limit?: number | null
}

export interface BlockQuery {
  from?: string | null
  to?: string | null
  taskId?: TaskId | null
  projectId?: ProjectId | null
  kind?: BlockKind | null
  limit?: number | null
}

/** Outstanding work in one project. Absent `projectId` means the inbox. */
export interface ProjectTaskCount {
  projectId?: ProjectId | null
  open: number
}

export interface TaskStats {
  projects: number
  activeProjects: number
  tasks: number
  openTasks: number
  doneTasks: number
  blocks: number
  loggedMinutes: number
  plannedMinutes: number
  /** Open tasks due on or before today, overdue ones included. */
  dueToday: number
  /** Open tasks whose deadline has already passed. A subset of `dueToday`. */
  overdue: number
  /**
   * Open tasks per project, counted by the backend over the whole vault.
   *
   * Not derived in the interface, which only ever holds what is on screen:
   * a sidebar counting its own rows would say "1" for a project with forty
   * tasks in it, because one of them happened to be due today. Projects with
   * nothing open are omitted rather than listed as zero.
   */
  openByProject: ProjectTaskCount[]
}

export interface TagCount {
  tag: string
  count: number
}

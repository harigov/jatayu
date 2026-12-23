import { call } from './transport'
import type {
  BlockId,
  BlockKind,
  BlockQuery,
  BlockSubject,
  Project,
  ProjectId,
  Recurrence,
  SeriesScope,
  Task,
  TaskId,
  TaskQuery,
  TaskStatus,
  TimeBlock,
} from '../types'

export const tasksApi = {
  // ── The task domain ────────────────────────────────────────────────
  //
  // Available only when `status.capabilities.tasks` is true; a
  // vault stores journals and nothing else, and the interface hides the
  // todo app rather than letting these fail at click time.

  projects: () => call('listProjects', {}),
  newProject: (name: string) => call('newProject', { name }),
  saveProject: (project: Project) => call('saveProject', { project }),
  /** Deletes the project, its tasks and their time blocks. */
  deleteProject: (id: ProjectId) => call('deleteProject', { id }),

  tasks: (query: TaskQuery) => call('listTasks', { query }),
  task: (id: TaskId) => call('getTask', { id }),
  /** Mints an unsaved task; fill it in and pass it to `saveTask`. */
  newTask: (opts: {
    projectId: ProjectId | null
    parentId: TaskId | null
    status: TaskStatus | null
  }) => call('newTask', opts),
  saveTask: (task: Task) => call('saveTask', { task }),
  /** One write for many tasks: what a board reorder is. */
  saveTasks: (tasks: Task[]) => call('saveTasks', { tasks }),
  /** How a session went: 1 to 10, and a note. Fills the linked workout's effort too. */
  recordSession: (id: TaskId, effort: number | null, felt: string) =>
    call('recordSession', { id, effort, felt }),
  /** The matched workout was not this session: reopen it and stop matching. */
  unlinkSession: (id: TaskId) => call('unlinkSession', { id }),
  /** Deletes the task, its subtasks and their time blocks. */
  deleteTask: (id: TaskId) => call('deleteTask', { id }),

  blocks: (query: BlockQuery) => call('listBlocks', { query }),
  /** Mints an unsaved block, with the machine's own time zone resolved. */
  newBlock: (opts: {
    subject: BlockSubject
    start: string
    minutes: number
    kind: BlockKind | null
  }) => call('newBlock', opts),
  saveBlock: (block: TimeBlock) => call('saveBlock', { block }),
  deleteBlock: (id: BlockId) => call('deleteBlock', { id }),
  /**
   * Save `block` as the first of a repeating series -- or, with `null`, as
   * one that stops repeating here -- and write the rest of it out, two
   * years ahead. Every *later* block of whatever series it was already in
   * is replaced, which is also how "apply this change to the following
   * ones" is said: the same call, with the rule it already has. Answers
   * every block written, `block` first.
   */
  saveBlockSeries: (block: TimeBlock, recurrence: Recurrence | null) =>
    call('saveBlockSeries', { block, recurrence }),
  /** Delete `id` and the blocks of its series after it, or the whole series. */
  deleteBlockSeries: (id: BlockId, scope: SeriesScope) => call('deleteBlockSeries', { id, scope }),

  /** Every tag in the task domain with its usage count, most used first. */
  taskTags: () => call('taskTags', {}),
  taskStats: () => call('taskStats', {}),
}

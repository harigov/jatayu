// The mock backend's "What Jatayu has learned": `jatayu_core::learning`, standing
// in, with made-up lines. One prompt has something waiting to be told, one has
// learned nothing, and one cannot learn, so every state of the page is there.

import { VaultError } from '../types'
import type { ChangeView, Learnable, LearnedView, LineView, LessonId, OwnLine } from '../types'

export const MOCK_LEARNED_COMMANDS: ReadonlySet<string> = new Set([
  'learned',
  'switch_learning',
  'save_own_line',
  'remove_own_line',
  'change_lesson',
  'strike_lesson',
  'unstrike_lesson',
  'undo_lesson',
  'forget_learned',
  'learn_now',
])

/** `MAX_LINE_CHARS` in `crates/jatayu-core/src/learning/mod.rs`. */
const MAX_LINE = 300

function ago(days: number, hour = 9): string {
  const d = new Date()
  d.setDate(d.getDate() - days)
  d.setHours(hour, 0, 0, 0)
  return d.toISOString()
}

let made = 0
const nextId = () => `lesson-new-${++made}`

const line = (id: string, text: string, why: string, days: number, cases: number): LineView => ({
  id,
  text,
  why,
  since: ago(days),
  cases,
})

function empty(prompt: Learnable, name: string, about: string): LearnedView {
  return {
    prompt,
    name,
    about,
    on: true,
    lines: [],
    own: [],
    struck: [],
    versions: [],
    counts: { kept: 0, changed: 0, dismissed: 0 },
  }
}

function seed(): LearnedView[] {
  const named = line(
    'lesson-name',
    'Start a follow-up with the person’s name: “Priya: send the draft”.',
    'You changed four that way.',
    14,
    4,
  )
  const short = line(
    'lesson-short',
    'Keep replies to colleagues to two or three sentences.',
    'You cut the last six suggestions down.',
    21,
    6,
  )
  return [
    {
      ...empty(
        'meetingSteps',
        'Tasks from meetings',
        'How your next steps from a meeting become tasks: the wording, the date, and which ones are worth suggesting.',
      ),
      lines: [
        named,
        line(
          'lesson-friday',
          'A step with no date said gets the Friday of that week.',
          'You moved three to Friday.',
          6,
          3,
        ),
      ],
      own: [{ id: 'own-1', text: 'Never suggest a task for booking a room.', at: ago(9) }],
      versions: [
        {
          number: 2,
          toldAt: ago(6),
          same: 1,
          changes: [
            {
              said: 'A step with no date now gets that week’s Friday. You moved three there.',
              line: line(
                'lesson-friday',
                'A step with no date said gets the Friday of that week.',
                'You moved three to Friday.',
                6,
                3,
              ),
              before: [],
            },
          ],
        },
        {
          number: 1,
          toldAt: ago(14),
          same: 0,
          changes: [
            {
              said: 'Follow-ups from meetings now start with the person’s name. You changed four that way.',
              line: named,
              before: [],
            },
          ],
        },
      ],
      struck: [
        {
          id: 'lesson-struck',
          text: 'Leave out steps about reading a document.',
          at: ago(5),
          by: 'struck',
        },
      ],
      counts: { kept: 12, changed: 4, dismissed: 3 },
      lastPass: ago(0, 3),
    },
    {
      ...empty(
        'mailReplies',
        'Replies to mail',
        'How a reply of yours sounds: how long, how direct, how you begin, sign off, accept and decline.',
      ),
      lines: [short],
      waiting: {
        madeAt: ago(0, 3),
        changes: [
          {
            said: 'I no longer open with thanks. You took it out five times.',
            line: line(
              'lesson-thanks',
              'Don’t open a reply with thanks.',
              'You took it out five times.',
              0,
              5,
            ),
            before: [],
          },
        ],
      },
      counts: { kept: 7, changed: 9, dismissed: 1 },
      lastPass: ago(0, 3),
    },
    empty(
      'dayPlan',
      'Planning your day',
      'When your sessions, focus time and tasks go in the day, and how much fits in one.',
    ),
    empty(
      'weekPlan',
      'Planning your week',
      'How much goes in a week’s plan, how it is laid out, and what it leaves out.',
    ),
    {
      ...empty(
        'suggestions',
        'What Jatayu suggests',
        'What is worth suggesting to you, and what isn’t.',
      ),
      cannot: 'Turn on Assistant in Settings to learn from this.',
    },
  ]
}

let views = seed()

const copy = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T

function viewOf(prompt: unknown): LearnedView {
  const view = views.find((v) => v.prompt === prompt)
  if (!view) throw new VaultError('invalid', 'no such thing learns')
  return view
}

const gone = () => new VaultError('invalid', 'that line is no longer there')

/** A line of theirs as it is kept: one line, not too long. */
function ownText(text: unknown): string {
  const said = (typeof text === 'string' ? text : '').split(/\s+/).filter(Boolean).join(' ')
  if (!said) throw new VaultError('invalid', 'write something first')
  if (said.length > MAX_LINE) {
    throw new VaultError('invalid', `keep it under ${MAX_LINE} characters`)
  }
  return said
}

function addOwn(view: LearnedView, text: string, insteadOf?: LessonId): OwnLine {
  const have = view.own.find((l) => l.text.toLowerCase() === text.toLowerCase())
  if (have) return have
  const own: OwnLine = { id: nextId(), text, at: new Date().toISOString(), insteadOf }
  view.own.push(own)
  return own
}

function strikeOut(view: LearnedView, id: LessonId, by: 'struck' | 'undone' | 'changed'): boolean {
  const waiting = view.waiting?.changes.find((c) => c.line?.id === id)
  const found = view.lines.find((l) => l.id === id) ?? waiting?.line
  if (!found) return false
  view.lines = view.lines.filter((l) => l.id !== id)
  if (view.waiting) {
    view.waiting.changes = view.waiting.changes.filter((c) => c.line?.id !== id)
    if (view.waiting.changes.length === 0 || by !== 'struck') delete view.waiting
  }
  view.struck = [
    { id, text: found.text, at: new Date().toISOString(), by },
    ...view.struck.filter((s) => s.id !== id),
  ]
  return true
}

function undo(view: LearnedView, number: number, index: number | null) {
  const version = view.versions.find((v) => v.number === number)
  if (!version) throw gone()
  const chosen: ChangeView[] =
    index === null ? version.changes.filter((c) => !c.undoneAt) : [version.changes[index]!]
  if (version.undoneAt || chosen.length === 0 || chosen.some((c) => !c || c.undoneAt)) {
    throw new VaultError('invalid', 'this has already been undone')
  }
  const now = new Date().toISOString()
  for (const change of chosen) {
    if (change.line) strikeOut(view, change.line.id, 'undone')
    change.undoneAt = now
  }
  if (version.changes.every((c) => c.undoneAt)) version.undoneAt = now
}

function write(cmd: string, view: LearnedView, args: Record<string, unknown>) {
  const id = args.id as LessonId | undefined
  switch (cmd) {
    case 'switch_learning':
      view.on = args.on === true
      break
    case 'save_own_line': {
      const text = ownText(args.text)
      if (!id) addOwn(view, text)
      else {
        const own = view.own.find((l) => l.id === id)
        if (!own) throw gone()
        own.text = text
      }
      break
    }
    case 'remove_own_line':
      if (!view.own.some((l) => l.id === id)) throw gone()
      view.own = view.own.filter((l) => l.id !== id)
      break
    case 'change_lesson': {
      const text = ownText(args.text)
      if (!id || !strikeOut(view, id, 'changed')) throw gone()
      addOwn(view, text, id)
      break
    }
    case 'strike_lesson':
      if (!id || !strikeOut(view, id, 'struck')) throw gone()
      break
    case 'unstrike_lesson': {
      const struck = view.struck.find((s) => s.id === id)
      if (!struck) throw gone()
      view.struck = view.struck.filter((s) => s.id !== id)
      view.lines.push(line(struck.id, struck.text, 'You brought it back.', 0, 0))
      break
    }
    case 'undo_lesson':
      undo(view, Number(args.version), (args.change as number | undefined) ?? null)
      break
    case 'forget_learned':
      view.lines = []
      view.versions = []
      view.struck = []
      delete view.waiting
      view.counts = { kept: 0, changed: 0, dismissed: 0 }
      view.lastPass = new Date().toISOString()
      break
    case 'learn_now':
      if (view.cannot) throw new VaultError('invalid', view.cannot)
      view.lastPass = new Date().toISOString()
      break
  }
}

export function mockLearned(cmd: string, args: Record<string, unknown>): unknown {
  if (cmd === 'learned') return copy(views)
  const view = viewOf(args.prompt)
  write(cmd, view, args)
  return copy(view)
}

/** As a new vault starts, for a test. */
export function resetMockLearned() {
  views = seed()
}

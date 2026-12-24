// The quick model: the small answers the interface asks for as somebody
// types, and the switches for them.

import type { QuickAskRow, Recurrence } from '../types'
import { VaultError } from '../types'
import { isoDate } from '../time'
import { WEEKDAYS, weekdayOf } from '../calendar/recurrence'
import { day, trackers, tasks } from './mock-db'

// ── The assistant ────────────────────────────────────────────────────────
//
// A scripted one. There is no model behind the mock and there must not be:
// the whole point of this module is an interface that runs with no Rust, no
// vault and no network, and a mock that reached for an API key would be none
// of those things. What it does instead is exercise every shape the panel
// has to draw -- prose arriving in pieces, a tool card, a confirmation, and
// a failure -- so the panel can be built and reviewed without a provider.

/**
 * The quick ask catalogue, mirrored from `jatayu_core::quick::ASKS`.
 *
 * A copy, and the only one in this file that is a copy of a Rust table rather
 * than of a record shape -- which is a cost worth naming. It is here because
 * the settings pane's list of switches is a thing to lay out and read, and
 * laying it out against an empty array would be laying out nothing. The
 * *behaviour* it drives is all in Rust, so a drift here costs a mock pane
 * that lists the wrong asks and nothing else.
 */
const MOCK_QUICK_ASKS: QuickAskRow[] = (
  [
    [
      'library.fields',
      'Fill in details for a Library item',
      'Library',
      true,
      'Sends the title you looked up and the search results it found.',
    ],
    [
      'library.pick',
      'Choose the right search result',
      'Library',
      true,
      'Sends what you typed and the titles of the results found.',
    ],
    [
      'library.kind',
      'Draft a new shelf',
      'Library',
      true,
      'Sends the shelf name you typed, and nothing else.',
    ],
    [
      'library.import_map',
      'Match columns when you import a list',
      'Library',
      true,
      'Sends the column names of the file you are importing, and one example row.',
    ],
    [
      'todo.purpose',
      'Suggest an area or goal',
      'Tasks',
      true,
      'Sends the task’s title and the names of your areas and goals.',
    ],
    [
      'todo.parse',
      'Turn a typed sentence into a task',
      'Tasks',
      true,
      'Sends the line you typed to add a task.',
    ],
    [
      'todo.subtasks',
      'Break a task into steps',
      'Tasks',
      true,
      'Sends the task’s title and description.',
    ],
    [
      'todo.estimate',
      'Suggest how long a task will take',
      'Tasks',
      true,
      'Sends the task’s title and how long similar past tasks took.',
    ],
    [
      'calendar.parse',
      'Turn a typed sentence into an event',
      'Calendar',
      true,
      'Sends the line you typed to add an event.',
    ],
    [
      'calendar.title',
      'Tidy a subscribed event’s title',
      'Calendar',
      false,
      'Sends the titles of events from calendars you subscribe to.',
    ],
    [
      'journal.readings',
      'Find numbers worth tracking in an entry',
      'Journal',
      false,
      'Sends the text of the journal entry you just wrote.',
    ],
    [
      'journal.title',
      'Suggest a title for an entry',
      'Journal',
      false,
      'Sends the text of the journal entry you just wrote.',
    ],
    [
      'journal.labels',
      'Suggest tags for an entry',
      'Journal',
      false,
      'Sends the text of the journal entry you just wrote.',
    ],
    ['notes.title', 'Suggest a title for a note', 'Notes', true, 'Sends the text of the note.'],
    ['notes.tasks', 'Find the tasks in a note', 'Notes', true, 'Sends the text of the note.'],
    ['notes.labels', 'Suggest tags for a note', 'Notes', true, 'Sends the text of the note.'],
    [
      'tracker.parse',
      'Turn a typed sentence into a tracker value',
      'Trackers',
      true,
      'Sends the line you typed, and the names of your trackers.',
    ],
    [
      'tracker.draft',
      'Suggest settings for a new tracker',
      'Trackers',
      true,
      'Sends the tracker’s name and the first line you logged to it.',
    ],
    [
      'purpose.goal',
      'Sharpen a goal’s wording',
      'Goals',
      true,
      'Sends the goal you typed and the area it sits under.',
    ],
    [
      'purpose.backfill',
      'Find past items that fit a new goal',
      'Goals',
      true,
      'Sends the goal’s name and the titles of items with no goal yet.',
    ],
    [
      'overview.week',
      'Write the week in a sentence or two',
      'Home',
      false,
      'Sends this week’s and last week’s hours by area.',
    ],
    [
      'data.import_map',
      'Match details when you import a folder',
      'Import',
      true,
      'Sends the field names found at the top of your imported files.',
    ],
    [
      'assistant.title',
      'Name a new chat',
      'Assistant',
      true,
      'Sends the start of your first few messages in it. Never the replies, which may quote what is yours.',
    ],
    [
      'research.extract',
      'Read pages while researching',
      'Assistant',
      true,
      'Sends each web page opened during research, and the question being researched.',
    ],
  ] as const
).map(([name, label, app, defaultOn, blurb]) => ({
  name,
  label,
  // The blurb is the sentence somebody reads to decide, so the mock carries
  // the real ones: a pane of twenty identical placeholders cannot be
  // reviewed for the thing it is for.
  blurb,
  app,
  on: defaultOn,
  defaultOn,
}))

/**
 * The quick-ask policy, as the difference from the defaults.
 *
 * Two sets rather than one, mirroring `QuickPolicy` in the core -- a single
 * "off" set cannot express an ask switched *on* that defaults off, which is
 * every one of the journal's.
 */
const mockQuickOn = new Set<string>()
const mockQuickOff = new Set<string>()

export const MOCK_QUICK_COMMANDS: ReadonlySet<string> = new Set([
  'quick_asks',
  'set_quick_ask',
  'quick_item_fields',
  'quick_pick_result',
  'quick_kind_draft',
  'quick_import_columns',
  'quick_front_matter',
  'quick_task_labels',
  'quick_entry_labels',
  'quick_note_labels',
  'quick_task_from_line',
  'quick_subtasks',
  'quick_note_tasks',
  'quick_estimate',
  'quick_event_from_line',
  'quick_event_title',
  'quick_entry_readings',
  'quick_reading_from_line',
  'quick_tracker_draft',
  'quick_entry_title',
  'quick_note_title',
  'quick_goal_wording',
  'quick_goal_backfill',
  'quick_week_note',
])

/** Answers the commands above, as the service would. */
export function mockQuick(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    // ── The quick model ────────────────────────────────────────────────
    //
    // Canned answers rather than a fake model: the point of these is that the
    // *chips* can be built and reviewed -- where they sit, what dismissing
    // one does, what happens when the answer is empty -- with no provider
    // anywhere. So each returns something plausible for the shapes the
    // components have to draw, and the empty-answer case is reachable by
    // asking about anything whose text contains "nothing".

    case 'quick_asks':
    case 'set_quick_ask': {
      if (cmd === 'set_quick_ask') {
        const { name, on } = args as { name: string; on: boolean }
        mockQuickOn.delete(name)
        mockQuickOff.delete(name)
        const ask = MOCK_QUICK_ASKS.find((a) => a.name === name)
        if (ask && on !== ask.defaultOn) (on ? mockQuickOn : mockQuickOff).add(name)
      }
      return MOCK_QUICK_ASKS.map((ask) => ({
        ...ask,
        on: mockQuickOn.has(ask.name) || (ask.defaultOn && !mockQuickOff.has(ask.name)),
      }))
    }

    case 'quick_item_fields': {
      return {
        creator: 'Frank Herbert',
        year: 1965,
        summary: 'A desert planet, a spice, and a boy who is told what he is.',
        facts: { pages: '412' },
      }
    }

    case 'quick_pick_result':
      return (args.results as unknown[]).length > 0 ? 0 : null

    case 'quick_kind_draft': {
      return {
        icon: '\u{1f377}',
        color: '#7a2f4a',
        wishlistVerb: 'To try',
        activeVerb: 'Tasting',
        doneVerb: 'Tasted',
        itemNoun: 'wine',
        fields: [
          { key: 'producer', label: 'Producer' },
          { key: 'vintage', label: 'Vintage' },
          { key: 'region', label: 'Region' },
          { key: 'grape', label: 'Grape' },
        ],
        source: 'wikipedia',
      }
    }

    case 'quick_import_columns':
    case 'quick_front_matter':
      return { columns: { title: 'Title' } }

    case 'quick_task_labels':
    case 'quick_entry_labels':
    case 'quick_note_labels':
      return { tags: ['travel'], purpose: null }

    case 'quick_task_from_line': {
      const line = (args.line as string | undefined) ?? ''
      if (line.includes('nothing')) return null
      return {
        title: line.trim() || 'Something to do',
        dueDate: day(0),
        dueTime: null,
        priority: 'medium',
        estimateMinutes: 30,
        tags: [],
      }
    }

    case 'quick_subtasks':
    case 'quick_note_tasks':
      return [
        {
          title: 'Draft the list',
          dueDate: null,
          dueTime: null,
          priority: null,
          estimateMinutes: 20,
          tags: [],
        },
        {
          title: 'Send the invitations',
          dueDate: null,
          dueTime: null,
          priority: null,
          estimateMinutes: 15,
          tags: [],
        },
      ]

    case 'quick_estimate':
      return 45

    case 'quick_event_from_line': {
      const line = (args.line as string | undefined) ?? ''
      if (line.includes('nothing')) return null
      // Enough of the grammar for a repeat to be tried from the command bar:
      // "every tuesday", "daily", "weekly". An "every Tuesday" begins on the
      // next Tuesday, today included.
      const weekly = WEEKDAYS.find((d) => new RegExp(`\\bevery\\s+${d}`, 'i').test(line))
      const recurrence: Recurrence | null = weekly
        ? { frequency: 'weekly', interval: 1, weekdays: [weekly] }
        : /\b(daily|every day)\b/i.test(line)
          ? { frequency: 'daily', interval: 1 }
          : /\b(weekly|every week)\b/i.test(line)
            ? { frequency: 'weekly', interval: 1 }
            : null
      let date = day(0)
      if (weekly) {
        const at = new Date()
        while (weekdayOf(isoDate(at)) !== weekly) at.setDate(at.getDate() + 1)
        date = isoDate(at)
      }
      return {
        title: line.trim() || 'Lunch',
        date,
        start: '13:00',
        end: '14:00',
        location: '',
        recurrence,
      }
    }

    case 'quick_event_title':
      return ((args.title as string | undefined) ?? '')
        .replace(/^(\[[^\]]*\]|FW:|RE:|Fwd:)\s*/gi, '')
        .trim()

    case 'quick_entry_readings': {
      const first = trackers[0]
      if (!first) return []
      return [
        {
          trackerId: first.id,
          name: first.name,
          value: 1,
          at: '08:00',
          label: `${first.name}, 8am`,
        },
      ]
    }

    case 'quick_reading_from_line': {
      const first = trackers[0]
      if (!first) return null
      return {
        trackerId: first.id,
        name: first.name,
        value: 1,
        at: null,
        label: `${first.name} \u00d7 1`,
      }
    }

    case 'quick_tracker_draft':
      return {
        name: (args.name as string | undefined) ?? 'Something',
        kind: 'amount',
        unit: 'minutes',
        scaleMax: null,
        icon: '\u{1f3c3}',
        color: '#2f6f4a',
      }

    case 'quick_entry_title':
    case 'quick_note_title':
      return 'The long way round'

    case 'quick_goal_wording':
      return 'Run 10k without stopping'

    case 'quick_goal_backfill':
      return tasks
        .filter((t) => !t.purpose)
        .slice(0, 2)
        .map((t) => ({ taskId: t.id, title: t.title }))

    case 'quick_week_note':
      return 'You logged eleven hours against Parent this week and two against Yourself, which is the reverse of the fortnight before.'
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

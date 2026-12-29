// The mock backend's record of what happened: `jatayu_core::activity`,
// standing in, with a made-up week. A nightly review whose three changes can
// be undone (the change log in `mock-memory-topics.ts` has them), a sync that
// failed, mail notifications enough to fold, a chat, another AI tool, a mail
// rule, a stretch of use with a stranger's two minutes in it, an unlock and a
// wrong password.

import { VaultError } from '../types'
import type { ActivityRow, ActivityPart, ActivityQuery } from '../types'

export const MOCK_ACTIVITY_COMMANDS: ReadonlySet<string> = new Set([
  'list_activity',
  'get_activity',
  'activity_kept',
  'keep_activity',
  'clear_activity',
])

/** `days` ago at `hour:minute`, here. */
function ago(days: number, hour: number, minute = 0): string {
  const d = new Date()
  d.setDate(d.getDate() - days)
  d.setHours(hour, minute, 0, 0)
  return d.toISOString()
}

/** `minutes` before now, so today's rows are never ahead of the clock. */
const before = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString()

type Seed = Partial<ActivityRow> & Pick<ActivityRow, 'id' | 'at' | 'kind' | 'text'>

const row = (seed: Seed): ActivityRow => ({ outcome: 'done', ...seed })

const mail = (id: string, minutes: number, who: string, text: string): ActivityRow =>
  row({
    id,
    at: before(minutes),
    kind: 'notice',
    source: 'mail',
    app: 'mail',
    text: who,
    detail: text,
    told: [{ channel: 'desktop', at: before(minutes), ok: true }],
  })

/** A stretch of use: apps by the minute, then somebody else two minutes
 *  after. */
function use(): ActivityRow {
  const screen = (hour: number, from: number, to: number, app: string): ActivityPart => ({
    at: ago(1, hour, from),
    until: ago(1, hour, to),
    app,
  })
  return row({
    id: 'act-use',
    at: ago(1, 13, 30),
    until: ago(1, 14, 25),
    kind: 'use',
    device: 'work-laptop',
    text: 'Used on work-laptop',
    parts: [
      { at: ago(1, 13, 30), until: ago(1, 14, 8), app: 'notes' },
      screen(14, 10, 14, 'mail'),
      screen(14, 14, 25, 'money'),
      { at: ago(1, 14, 22), text: 'Deleted a note, “Trip to Kyoto”', app: 'notes' },
    ],
  })
}

function seed(): ActivityRow[] {
  return [
    mail('act-mail-1', 20, 'Dr. Rao', 'Your results are back.'),
    mail('act-mail-2', 26, 'Ana Costa', 'Re: Lisbon dates.'),
    mail('act-mail-3', 31, 'Petra Raman', 'The 14th works for me.'),
    mail('act-mail-4', 44, 'Sam Lee', 'Photos from Saturday.'),
    row({
      id: 'act-dexcom',
      at: before(65),
      kind: 'notice',
      source: 'health',
      app: 'health',
      text: 'Dexcom stopped updating',
      detail: 'Sign in to Dexcom again',
      outcome: 'failed',
      opens: '/?app=health&item=sources',
      told: [{ channel: 'push', at: before(65), ok: true }],
    }),
    row({
      id: 'act-chat',
      at: before(150),
      kind: 'chat',
      app: 'todo',
      text: 'Added “Book the dentist” to your tasks',
      conversation: 'conv-1',
    }),
    row({
      id: 'act-tool',
      at: before(180),
      kind: 'tool',
      by: 'Claude Code',
      source: 'save_note',
      app: 'notes',
      text: 'Wrote a note, “Release checklist”',
    }),
    row({
      id: 'act-night',
      at: before(300),
      kind: 'work',
      source: 'run',
      by: 'Nightly review',
      app: 'todo',
      text: 'Nightly review: 3 changes',
      parts: [
        {
          at: before(300),
          text: 'Moved “Draft the Q1 plan” from Tuesday to Thursday',
          app: 'todo',
          change: 'chg-1',
        },
        {
          at: before(300),
          text: 'Moved the reminder for “Book the dentist” to Friday at 9:00',
          app: 'todo',
          change: 'chg-2',
        },
        {
          at: before(300),
          text: 'Merged two memories about running into one',
          app: 'assistant',
          change: 'chg-3',
        },
      ],
      told: [{ channel: 'push', at: before(299), ok: true }],
      conversation: 'conv-2',
    }),
    row({
      id: 'act-rule',
      at: ago(1, 18, 5),
      kind: 'mailRule',
      source: 'screening',
      app: 'mail',
      text: 'Moved 6 messages out of your inbox',
      detail: 'From Shoply, Daily Deals and 2 more',
    }),
    use(),
    row({
      id: 'act-unlock',
      at: ago(1, 13, 30),
      kind: 'security',
      device: 'work-laptop',
      text: 'Unlocked with your password',
    }),
    row({
      id: 'act-wrong',
      at: ago(2, 23, 41),
      kind: 'security',
      device: 'My phone',
      text: 'A wrong password was typed',
      outcome: 'failed',
    }),
    row({
      id: 'act-research',
      at: ago(3, 9, 12),
      kind: 'work',
      source: 'job',
      by: 'Research',
      app: 'assistant',
      text: 'Research: heat pumps',
      detail: 'Two are worth a look.',
    }),
  ]
}

let rows: ActivityRow[] | null = null
let days: number | null = null

const all = () => (rows ??= seed())

/** Newest first, as the vault reads them. */
const newest = (a: ActivityRow, b: ActivityRow) =>
  Date.parse(b.at) - Date.parse(a.at) || b.id.localeCompare(a.id)

function list(query: ActivityQuery) {
  const words = (query.words ?? '').toLowerCase().split(/\s+/).filter(Boolean)
  const limit = Math.min(query.limit || 60, 200)
  const cursor = query.cursor
  const found = [...all()].sort(newest).filter((r) => {
    if (cursor) {
      const gap = Date.parse(r.at) - Date.parse(cursor.at)
      if (gap > 0 || (gap === 0 && r.id >= cursor.id)) return false
    }
    if (query.kinds?.length && !query.kinds.includes(r.kind)) return false
    if (query.failed && r.outcome !== 'failed') return false
    if (query.app && r.app !== query.app && !r.parts?.some((p) => p.app === query.app)) return false
    if (query.main && r.about && all().some((w) => w.id === r.about)) return false
    const own = [r.text, r.detail, r.why, r.by, r.device, r.answer]
    const said = [...own, ...(r.parts ?? []).map((p) => p.text)].join('\n').toLowerCase()
    return words.every((w) => said.includes(w))
  })
  const page = found.slice(0, limit)
  const last = page.at(-1)
  return {
    rows: page,
    next: found.length > limit && last ? { at: last.at, id: last.id } : null,
  }
}

export function mockActivity(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_activity':
      return structuredClone(list((args.query ?? {}) as ActivityQuery))
    case 'get_activity': {
      const found = all().find((r) => r.id === args.id)
      if (!found) throw new VaultError('not_found', 'that is no longer kept')
      return structuredClone(found)
    }
    case 'activity_kept':
      return { days }
    case 'keep_activity': {
      days = (args.days as number | null | undefined) ?? null
      if (days !== null) {
        const from = Date.now() - days * 86_400_000
        rows = all().filter((r) => Date.parse(r.at) >= from)
      }
      return { days }
    }
    case 'clear_activity': {
      const before = all().length
      rows = all().filter((r) => r.kind === 'security')
      return before - rows.length
    }
    default:
      throw new VaultError('unsupported', `${cmd} is not an activity command`)
  }
}

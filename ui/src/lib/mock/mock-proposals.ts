// What the assistant has proposed, waiting to be accepted or declined.

import type {
  TimeBlock,
  DeclineReason,
  MemoryOrigin,
  Proposal,
  ProposalQuery,
  ProposedRecord,
} from '../types'
import { VaultError } from '../types'
import {
  iso,
  day,
  para,
  items,
  logs,
  notes,
  routines,
  seedTask,
  tasks,
  blockAt,
  blocks,
  memories,
  skills,
} from './mock-db'

// ── Proposals ────────────────────────────────────────────────────────────
//
// Work a dream prepared: a task and a block for tomorrow, a memory, a
// routine, and two already answered so the weekly reading has something to
// show. See docs/plans/dreaming.md.

function blockProposalAt(daysAhead: number, hour: number, minutes: number): TimeBlock {
  const b = blockAt(`b-prop-${hour}`, 't-van', -daysAhead, hour, minutes, 'planned')
  return { ...b, subject: { type: 'adhoc' }, title: 'Deep work: the insurance claim' }
}

const DREAM_RUN = 'run-dream-1'

const proposals: Proposal[] = [
  {
    id: 'prop-touch',
    kind: 'task',
    payload: {
      type: 'create',
      record: {
        kind: 'task',
        value: seedTask({
          id: 't-prop-ada',
          title: 'Get in touch with Ada Byron',
          notes: 'Last caught up by phone: her new flat, and the book she still owes me.',
        }),
      },
    },
    caption: 'Get in touch with Ada Byron',
    why: 'Every 14 days, and it has been 26. Last caught up by phone: her new flat.',
    about: { kind: 'item', id: 'i-ada' },
    madeBy: { type: 'keepInTouch' },
    madeAt: iso(0),
    expiresAt: iso(-7),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-which-rafa',
    kind: 'log',
    payload: {
      type: 'create',
      record: {
        kind: 'log',
        value: {
          log: {
            id: 'l-prop-rafa',
            itemId: 'i-rafa-k',
            event: 'contact',
            date: day(1),
            tz: 'Europe/London',
            note: 'Talked about the move',
            via: 'call',
            source: { type: 'entry', id: 'e-1' },
            createdAt: iso(0),
            updatedAt: iso(0),
          },
          candidates: [
            { itemId: 'i-rafa-k', name: 'Rafa Kumar' },
            { itemId: 'i-rafa-m', name: 'Rafa Menon' },
          ],
          askedAs: 'Rafa',
        },
      },
    },
    caption: 'Which Rafa were you in touch with yesterday?',
    why: 'Talked about the move',
    about: { kind: 'entry', id: 'e-1' },
    madeBy: { type: 'keepInTouch' },
    madeAt: iso(0),
    expiresAt: iso(-7),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-task',
    kind: 'task',
    payload: {
      type: 'create',
      record: {
        kind: 'task',
        value: seedTask({
          id: 't-prop-dentist',
          title: 'Book the dentist',
          dueDate: day(-1),
          estimateMinutes: 10,
        }),
      },
    },
    caption: 'Create task: Book the dentist',
    why: 'Mentioned in two journal entries this week and not on the list.',
    madeBy: { type: 'run', runId: DREAM_RUN },
    targetDate: day(-1),
    madeAt: iso(0),
    expiresAt: iso(-2),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-block',
    kind: 'block',
    payload: { type: 'create', record: { kind: 'block', value: blockProposalAt(1, 9, 90) } },
    caption: 'Plan time tomorrow 09:00–10:30: Deep work: the insurance claim',
    why: 'The claim is due Friday and tomorrow morning is clear.',
    about: { kind: 'task', id: 't-van' },
    madeBy: { type: 'run', runId: DREAM_RUN },
    targetDate: day(-1),
    madeAt: iso(0),
    expiresAt: iso(-1),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-skill',
    kind: 'skill',
    payload: {
      type: 'replace',
      record: {
        kind: 'skill',
        value: {
          ...skills[0]!,
          instructions:
            skills[0]!.instructions +
            ' Ask whether the trip is for work or for leisure before proposing any blocks.',
          updatedAt: iso(0),
        },
      },
      expectedUpdatedAt: skills[0]!.updatedAt,
    },
    caption: 'Change skill: Plan a trip',
    why: 'Twice yesterday you asked whether a trip was for work before planning it.',
    madeBy: { type: 'run', runId: DREAM_RUN },
    madeAt: iso(0),
    expiresAt: iso(-14),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-memory',
    kind: 'memory',
    payload: {
      type: 'create',
      record: {
        kind: 'memory',
        value: {
          id: 'mem-prop-1',
          text: 'Runs on Tuesday and Saturday mornings.',
          sourceId: null,
          pinned: false,
          origin: 'inferred',
          lastSupported: day(1),
          createdAt: iso(0),
          updatedAt: iso(0),
        },
      },
    },
    caption: 'Remember: Runs on Tuesday and Saturday mornings.',
    why: 'Run readings on six of the last eight Tuesdays and Saturdays.',
    madeBy: { type: 'run', runId: DREAM_RUN },
    madeAt: iso(0),
    expiresAt: iso(-30),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-routine',
    kind: 'routine',
    payload: {
      type: 'create',
      record: {
        kind: 'routine',
        value: {
          id: 'ro-prop-1',
          name: 'Friday wind-down',
          instructions:
            'Remind me at half past nine to write in the journal, and list what I finished this week.',
          trigger: { type: 'schedule', at: '21:30', days: ['fri'] },
          graceMinutes: 60,
          enabled: true,
          kind: { type: 'custom' },
          createdAt: iso(0),
          updatedAt: iso(0),
        },
      },
    },
    caption: 'Create routine: Friday wind-down',
    why: 'You wrote on five of the last seven nights, and never on a Friday.',
    madeBy: { type: 'run', runId: DREAM_RUN },
    madeAt: iso(0),
    expiresAt: iso(-14),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  // Four more, for WP6's ghosts: a proposed change to a task already on the
  // list, a proposed deletion, a note nobody asked for, and a mail draft the
  // dream wants sent -- see `docs/plans/dreaming.md`.
  {
    id: 'prop-task-replace',
    kind: 'task',
    payload: {
      type: 'replace',
      record: {
        kind: 'task',
        value: seedTask({
          id: 't-van',
          title: 'Book the van',
          projectId: 'p-house',
          priority: 'urgent',
          dueDate: day(1),
          dueTime: '12:00:00',
          estimateMinutes: 30,
          tags: ['moving', 'money'],
          notes:
            'Two quotes so far. The cheaper one has no tail lift. Moved earlier: the depot closes at five.',
          sortOrder: 1,
        }),
      },
      expectedUpdatedAt: iso(0),
    },
    caption: 'Update task: Book the van — move to midday',
    why: 'The depot closes at five and the quote appointment overruns most days.',
    about: { kind: 'task', id: 't-van' },
    madeBy: { type: 'run', runId: DREAM_RUN },
    targetDate: day(1),
    madeAt: iso(0),
    expiresAt: iso(-1),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-task-delete',
    kind: 'task',
    payload: { type: 'delete', kind: 'task', id: 't-meter' },
    caption: 'Delete task: Read the meters on the day',
    why: 'The completion note for the house move already covers this.',
    about: { kind: 'task', id: 't-meter' },
    madeBy: { type: 'run', runId: DREAM_RUN },
    madeAt: iso(0),
    expiresAt: iso(-7),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-note',
    kind: 'note',
    payload: {
      type: 'create',
      record: {
        kind: 'note',
        value: {
          id: 'n-prop-1',
          title: 'Packing day, the short version',
          body: {
            type: 'doc',
            content: [
              ...para('Books first, while the boxes are still flat-packed and easy to carry down.'),
              ...para('Label everything for the room it is going *to*, not the room it is in.'),
              ...para('Keep the kettle and two mugs out until the last hour.'),
            ],
          },
          tags: ['moving'],
          pinned: false,
          attachments: [],
          origin: 'assistant',
          createdAt: iso(0),
          updatedAt: iso(0),
        },
      },
    },
    caption: 'Create note: Packing day, the short version',
    why: 'The same three things came up across four journal entries this week.',
    madeBy: { type: 'run', runId: DREAM_RUN },
    madeAt: iso(0),
    expiresAt: iso(-7),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-mail',
    kind: 'mail',
    payload: { type: 'sendMail', draftId: 'draft-2' },
    caption: "Send: Re: Ana's birthday — thoughts?",
    why: 'Drafted three days ago and the birthday is Saturday.',
    about: { kind: 'thread', id: 'th-6' },
    madeBy: { type: 'run', runId: DREAM_RUN },
    madeAt: iso(0),
    expiresAt: iso(-2),
    outcome: { type: 'pending' },
    seen: false,
    updatedAt: iso(0),
  },
  {
    id: 'prop-old-1',
    kind: 'task',
    payload: {
      type: 'create',
      record: { kind: 'task', value: seedTask({ id: 't-prop-old', title: 'Renew the passport' }) },
    },
    caption: 'Create task: Renew the passport',
    why: 'Expires in March.',
    madeBy: { type: 'run', runId: 'run-dream-0' },
    madeAt: iso(4),
    expiresAt: iso(-3),
    outcome: { type: 'accepted', at: iso(3), savedAs: 't-prop-old', edited: true },
    seen: true,
    updatedAt: iso(3),
  },
  {
    id: 'prop-old-2',
    kind: 'block',
    payload: { type: 'create', record: { kind: 'block', value: blockProposalAt(-3, 13, 60) } },
    caption: 'Plan time 13:00–14:00: Prepare for the one-to-one',
    why: 'A one-to-one with Petra is at two.',
    madeBy: { type: 'run', runId: 'run-dream-0' },
    targetDate: day(3),
    madeAt: iso(4),
    expiresAt: iso(3),
    outcome: { type: 'declined', at: iso(3), reason: { type: 'neverThis' } },
    seen: true,
    updatedAt: iso(3),
  },
]

function proposalPending(p: Proposal): boolean {
  return p.outcome.type === 'pending'
}

/** Save what a proposal carries, the way the real accept does. */
function applyProposal(p: Proposal, edited: ProposedRecord | null, confirm: boolean): string {
  const payload = p.payload
  if (payload.type === 'delete') {
    const lists: Record<string, { id: string }[]> = {
      task: tasks,
      block: blocks,
      memory: memories,
      routine: routines,
      note: notes,
      skill: skills,
    }
    const list = lists[payload.kind]
    const at = list?.findIndex((r) => r.id === payload.id) ?? -1
    if (list && at >= 0) list.splice(at, 1)
    return payload.id
  }
  if (payload.type === 'sendMail') return payload.draftId
  const record = edited ?? payload.record
  const upsert = <R extends { id: string }>(list: R[], value: R) => {
    const at = list.findIndex((r) => r.id === value.id)
    if (payload.type === 'replace' && at < 0) {
      throw new VaultError('not_found', 'what this proposal changes has been deleted')
    }
    if (at >= 0) list[at] = value
    else list.push(value)
    return value.id
  }
  switch (record.kind) {
    case 'task':
      return upsert(tasks, { ...record.value, updatedAt: new Date().toISOString() })
    case 'block':
      return upsert(blocks, { ...record.value, updatedAt: new Date().toISOString() })
    case 'memory': {
      const origin: MemoryOrigin = confirm || edited ? 'confirmed' : 'inferred'
      return upsert(memories, { ...record.value, origin })
    }
    case 'routine':
      return upsert(routines, { ...record.value, kind: { type: 'custom' } })
    case 'note':
      return upsert(notes, record.value)
    case 'skill':
      return upsert(skills, record.value)
    case 'log': {
      const { log, newContact, candidates } = record.value
      if (!edited && (candidates?.length ?? 0) > 1) {
        throw new VaultError('invalid', 'this needs to say which person it was')
      }
      if (newContact) {
        items.push({ ...newContact, status: 'active' })
        log.itemId = newContact.id
      }
      return upsert(logs, { ...log, updatedAt: new Date().toISOString() })
    }
  }
}

export const MOCK_PROPOSAL_COMMANDS: ReadonlySet<string> = new Set([
  'list_proposals',
  'get_proposal',
  'accept_proposal',
  'decline_proposal',
  'mark_proposals_seen',
  'unseen_proposals',
])

/** Answers the commands above, as the service would. */
export function mockProposals(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_proposals': {
      const q = (args.query ?? {}) as ProposalQuery
      let rows = [...proposals]
      if (q.kinds?.length) rows = rows.filter((p) => q.kinds!.includes(p.kind))
      if (q.states?.length) rows = rows.filter((p) => q.states!.includes(p.outcome.type))
      if (q.from || q.to) {
        rows = rows.filter(
          (p) =>
            !!p.targetDate &&
            (!q.from || p.targetDate >= q.from) &&
            (!q.to || p.targetDate <= q.to),
        )
      }
      if (q.madeSince) rows = rows.filter((p) => p.madeAt >= q.madeSince!)
      if (q.aboutKind) rows = rows.filter((p) => p.about?.kind === q.aboutKind)
      if (q.aboutId) rows = rows.filter((p) => p.about?.id === q.aboutId)
      if (q.runId) {
        rows = rows.filter((p) => p.madeBy?.type === 'run' && p.madeBy.runId === q.runId)
      }
      if (q.unseen != null) rows = rows.filter((p) => p.seen === !q.unseen)
      rows.sort((a, b) => b.madeAt.localeCompare(a.madeAt))
      return rows.slice(0, q.limit ?? rows.length)
    }

    case 'get_proposal': {
      const found = proposals.find((p) => p.id === args.id)
      if (!found) throw new VaultError('not_found', 'no such proposal')
      return found
    }

    case 'accept_proposal': {
      const found = proposals.find((p) => p.id === args.id)
      if (!found) throw new VaultError('not_found', 'no such proposal')
      if (!proposalPending(found)) throw new VaultError('invalid', 'this has already been answered')
      const edited = (args.edited ?? null) as ProposedRecord | null
      const savedAs = applyProposal(found, edited, args.confirm === true)
      const now = new Date().toISOString()
      found.outcome = { type: 'accepted', at: now, savedAs, edited: edited !== null }
      found.seen = true
      found.updatedAt = now
      return found
    }

    case 'decline_proposal': {
      const found = proposals.find((p) => p.id === args.id)
      if (!found) throw new VaultError('not_found', 'no such proposal')
      if (!proposalPending(found)) throw new VaultError('invalid', 'this has already been answered')
      const now = new Date().toISOString()
      found.outcome = {
        type: 'declined',
        at: now,
        reason: (args.reason ?? null) as DeclineReason | null,
      }
      found.seen = true
      found.updatedAt = now
      if (found.payload.type === 'create' && found.payload.record.kind === 'memory') {
        // A struck-out inference is kept, so a later dream cannot learn it.
        memories.push({ ...found.payload.record.value, origin: 'rejected' })
      }
      return found
    }

    case 'mark_proposals_seen': {
      const ids = (args.ids ?? []) as string[]
      for (const p of proposals) {
        if (proposalPending(p) && (ids.length === 0 || ids.includes(p.id))) p.seen = true
      }
      return undefined
    }

    case 'unseen_proposals':
      return proposals.filter((p) => proposalPending(p) && !p.seen).length
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

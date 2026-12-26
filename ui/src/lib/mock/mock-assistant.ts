// The assistant's conversations, memories and skills.

import { VaultError } from '../types'
import type {
  AgentMessage,
  Conversation,
  Memory,
  MemoryOrigin,
  Skill,
  LibrarySkillEntry,
} from '../types'
import { DIGEST_MARKER } from '../assistant/dream'
import { mockMemoryTopics } from './mock-memory-topics'
import { mockTrashed } from './mock-trash'
import {
  str,
  iso,
  runs,
  conversations,
  memories,
  skillLibrary,
  skills,
  DREAM_CONVERSATION,
  MOCK_CHAT_LINES,
  mockTrustSite,
  takeId,
} from './mock-db'
export const agentMessages: AgentMessage[] = []

// Matched by name the way the service does: case and surrounding spaces aside.
const sameSkillName = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()

function libraryEntries(): LibrarySkillEntry[] {
  return skillLibrary.map((l) => {
    const mine = skills.find((s) => s.fromLibrary === l.slug)
    return {
      ...l,
      added: mine ? mine.id : null,
      unchanged:
        !!mine &&
        mine.name === l.name &&
        mine.description === l.description &&
        mine.instructions === l.instructions,
      nameTaken:
        !mine && skills.some((s) => s.fromLibrary !== l.slug && sameSkillName(s.name, l.name)),
    }
  })
}
agentMessages.push(
  {
    id: 'am-dream-1',
    conversationId: DREAM_CONVERSATION,
    role: 'user',
    content: [
      'Here is what yesterday looked like.',
      DIGEST_MARKER,
      '## Tasks',
      '- 2 completed, 1 rescheduled',
      '- Overdue: **Book the dentist** (mentioned in two journal entries this week)',
      '',
      '## Time',
      '5.5 hours logged: 3h work, 1.5h home, 1h health. Work ran forty minutes over plan.',
      '',
      '## Readings',
      'Runs: a three-day streak kept.',
      '',
      '## Calendar',
      'One meeting: the one-to-one with Petra, two o’clock. No meeting note.',
      '',
      '## Notes',
      '“Weekly review” touched.',
      '',
      '## Mail',
      '14 threads, 3 awaiting a reply.',
      '',
      '## Proposals pending',
      '2, against a cap of 40.',
    ].join('\n'),
    toolCalls: [],
    toolCallId: null,
    failed: false,
    createdAt: iso(0),
  },
  {
    id: 'am-dream-2',
    conversationId: DREAM_CONVERSATION,
    role: 'assistant',
    content:
      'The dentist has come up twice and is not on your list, and tomorrow morning is clear for the insurance claim. Left three proposals and revised one memory about when you run.',
    toolCalls: [],
    toolCallId: null,
    failed: false,
    createdAt: iso(0),
  },
)

// What was said in the seeded pinned chats and in Jatayu's own, over several
// days so that the dividers between days are there to see. Each chat was last
// used when its last message was written.
for (const [conversationId, lines] of Object.entries(MOCK_CHAT_LINES)) {
  lines.forEach(([role, daysAgo, content], n) => {
    agentMessages.push({
      id: `am-${conversationId}-${n + 1}`,
      conversationId,
      role,
      content,
      toolCalls: [],
      toolCallId: null,
      failed: false,
      createdAt: iso(daysAgo),
    })
  })
}

/** How a confirmation the scripted turn below is waiting on was answered. */
export type MockAnswer = 'confirm' | 'decline' | 'later'

/** Confirmations the scripted turn below is waiting on. */
export const mockPending = new Map<string, (answer: MockAnswer) => void>()

/**
 * The website each of those questions offered "Always allow" for, by call --
 * what the service's gate holds on to for `ConfirmAnswer::TrustSite`.
 */
export const mockPendingSite = new Map<string, string>()

function mockConfirm(callId: string, approved: boolean, later: boolean, always = false): boolean {
  const resolve = mockPending.get(callId)
  if (!resolve) return false
  mockPending.delete(callId)
  const site = mockPendingSite.get(callId)
  mockPendingSite.delete(callId)
  // Only a yes carries it, and only a question that named a site: anywhere
  // else the service reads "always" as a plain yes, and so does this.
  if (always && approved && !later && site) mockTrustSite(site)
  resolve(later ? 'later' : approved ? 'confirm' : 'decline')
  return true
}

/**
 * Turns the scripted assistant is in the middle of, by conversation, and how
 * to stop each -- what `cancel_turn` reaches for.
 */
export const mockRunning = new Map<string, { stopped: boolean; wake: () => void }>()

function mockCancel(conversationId: string): boolean {
  const run = mockRunning.get(conversationId)
  if (!run || run.stopped) return false
  run.stopped = true
  run.wake()
  return true
}

export const MOCK_ASSISTANT_COMMANDS: ReadonlySet<string> = new Set([
  'list_conversations',
  'new_conversation',
  'conversation_messages',
  'rename_conversation',
  'delete_conversation',
  'delete_conversations',
  'pin_conversation',
  'unpin_conversation',
  'confirm_tool_call',
  'cancel_turn',
  'list_memories',
  'new_memory',
  'save_memory',
  'set_memory_origin',
  'file_memory',
  'delete_memory',
  'list_skills',
  'new_skill',
  'save_skill',
  'skill_library',
  'add_library_skill',
  'delete_skill',
])

/** Whether somebody talks in it: not the transcript of a routine or a job. */
function isChat(c: Conversation): boolean {
  return !c.jobId && !runs.some((r) => r.conversationId === c.id)
}

const notPinnable = () =>
  new VaultError('invalid', 'the record of a routine or a background job cannot be pinned')

/** Delete a chat, keeping it with what was said in it in Recently deleted. */
function dropChat(id: string): void {
  const chat = conversations.find((c) => c.id === id)
  const said = agentMessages.filter((m) => m.conversationId === id)
  take(agentMessages, (m) => m.conversationId === id)
  if (!chat) return
  take(conversations, (c) => c.id === id)
  if (!isChat(chat)) return
  mockTrashed({ kind: 'conversation', recordId: id, title: chat.title || 'Untitled chat' }, () => {
    conversations.push(chat)
    agentMessages.push(...said)
  })
}

/** Take out of `list` everything `gone` says yes to. */
function take<T>(list: T[], gone: (one: T) => boolean): void {
  for (let n = list.length - 1; n >= 0; n--) if (gone(list[n]!)) list.splice(n, 1)
}

/** Answers the commands above, as the service would. */
export function mockAssistant(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_conversations': {
      // A run's transcript is a conversation too, and is left out unless
      // asked for -- as the service's `chats_only` does -- so the history
      // list is the person's own conversations, not every routine's.
      // So is a background job's, which carries its job's id.
      const regular = args.regular === true
      const sorted = conversations
        .filter(
          (c) =>
            (args.includeRuns === true || isChat(c)) &&
            (!regular || (isChat(c) && !c.pin && !c.fromAssistant)),
        )
        .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt) || b.id.localeCompare(a.id))
      // Asked for everyday chats there are no pinned ones; otherwise all of
      // them follow the page of the others, whatever the limit.
      const pinned = sorted.filter((c) => c.pin)
      const others = sorted.filter((c) => !c.pin)
      const limit = args.limit as number | undefined
      return [...(limit == null ? others : others.slice(0, limit)), ...pinned].map((c) => ({
        ...c,
        messages: agentMessages.filter((m) => m.conversationId === c.id).length,
      }))
    }

    case 'pin_conversation': {
      const title = str(args.title).split(/\s+/).filter(Boolean).join(' ')
      const name = [...title].slice(0, 120).join('').trimEnd()
      if (!name) throw new VaultError('invalid', 'a pinned chat needs a name')
      const emoji = [...str(args.emoji).replace(/[\s\p{Cc}]/gu, '')].slice(0, 16).join('')
      if (!emoji) throw new VaultError('invalid', 'a pinned chat needs an emoji')
      let thread = conversations.find((c) => c.id === args.id)
      if (!thread) {
        const now = new Date().toISOString()
        thread = { id: str(args.id), title: '', createdAt: now, updatedAt: now }
        if (!isChat(thread)) throw notPinnable()
        conversations.push(thread)
      } else if (!isChat(thread)) {
        throw notPinnable()
      }
      thread.title = name
      thread.pin = { emoji, at: thread.pin?.at ?? new Date().toISOString() }
      thread.fromAssistant = false
      return { ...thread }
    }

    case 'unpin_conversation': {
      const thread = conversations.find((c) => c.id === args.id)
      if (!thread) throw new VaultError('not_found', 'no such conversation')
      thread.pin = null
      return { ...thread }
    }

    case 'new_conversation': {
      const now = new Date().toISOString()
      return { id: `conv-${takeId()}`, title: '', createdAt: now, updatedAt: now }
    }

    case 'conversation_messages':
      return agentMessages.filter((m) => m.conversationId === args.id)

    case 'rename_conversation': {
      const thread = conversations.find((c) => c.id === args.id)
      if (!thread) throw new VaultError('not_found', 'no such conversation')
      thread.title = str(args.title).split(/\s+/).filter(Boolean).join(' ')
      if (!thread.title) throw new VaultError('invalid', 'a conversation needs a name')
      return thread
    }

    case 'delete_conversation':
      dropChat(str(args.id))
      return undefined

    case 'delete_conversations': {
      const ids = [...new Set(args.ids as string[])]
      ids.forEach(dropChat)
      return ids
    }

    case 'confirm_tool_call':
      return mockConfirm(
        str(args.callId),
        args.approved === true,
        args.later === true,
        args.always === true,
      )

    case 'cancel_turn':
      return mockCancel(str(args.conversationId))

    case 'list_memories':
      return memories

    case 'new_memory':
      return {
        id: `m-${takeId()}`,
        text: '',
        sourceId: null,
        pinned: true,
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
      } satisfies Memory

    case 'save_memory': {
      // The pin is whatever was sent, as the real one now is: the Memory pane
      // sets it when it adds a fact, and can clear it again.
      const memory = args.memory as Memory
      const i = memories.findIndex((m) => m.id === memory.id)
      const previous = i >= 0 ? memories[i] : null
      // Who stands behind a memory is not this command's to change -- the
      // real `save_memory` command's rule. A new one is told; a stored one
      // keeps its origin and date, except that rewriting an inferred one
      // confirms it. Origins otherwise move only through `set_memory_origin`.
      const origin: MemoryOrigin = !previous
        ? 'told'
        : previous.origin === 'inferred' && previous.text !== memory.text
          ? 'confirmed'
          : (previous.origin ?? 'told')
      const lastSupported = previous ? (previous.lastSupported ?? null) : null
      // What the assistant worked out about it -- its kind, its topic, what
      // it rests on -- is kept as stored too.
      const worked = previous
        ? {
            kind: previous.kind,
            topicId: previous.topicId,
            evidence: previous.evidence,
            prediction: previous.prediction,
            tests: previous.tests,
            fromJournal: previous.fromJournal,
            raisedOn: previous.raisedOn,
          }
        : {}
      const saved = { ...memory, ...worked, origin, lastSupported }
      if (i >= 0) memories[i] = saved
      else memories.push(saved)
      // Answers with the whole list, so a caller can redraw without a second
      // call. Nothing is evicted here; the cap is the real one's business.
      return [...memories]
    }

    case 'set_memory_origin': {
      const found = memories.find((m) => m.id === args.id)
      if (!found) throw new VaultError('not_found', 'no such memory')
      found.origin = args.origin as MemoryOrigin
      found.updatedAt = new Date().toISOString()
      return found
    }

    case 'file_memory': {
      const found = memories.find((m) => m.id === args.id)
      if (!found) throw new VaultError('not_found', 'no such memory')
      const topicId = (args.topicId ?? null) as string | null
      if (topicId && !mockMemoryTopics().some((t) => t.id === topicId)) {
        throw new VaultError('not_found', 'no such topic')
      }
      found.topicId = topicId
      found.updatedAt = new Date().toISOString()
      return found
    }

    case 'delete_memory': {
      const i = memories.findIndex((m) => m.id === args.id)
      if (i >= 0) memories.splice(i, 1)
      return undefined
    }

    case 'list_skills':
      return skills

    case 'new_skill':
      return {
        id: `skill-${takeId()}`,
        name: '',
        description: '',
        instructions: '',
        enabled: true,
        createdAt: new Date().toISOString(),
        updatedAt: new Date().toISOString(),
      } satisfies Skill

    case 'save_skill': {
      const next = { ...(args.skill as Skill), updatedAt: new Date().toISOString() }
      const i = skills.findIndex((s) => s.id === next.id)
      if (i >= 0) skills[i] = next
      else skills.push(next)
      return next
    }

    case 'skill_library':
      return libraryEntries()

    case 'add_library_skill': {
      const shipped = skillLibrary.find((l) => l.slug === args.slug)
      if (!shipped) throw new Error('No such skill')
      const i = skills.findIndex((s) => s.fromLibrary === shipped.slug)
      if (i < 0) throw new Error(`You already have a skill called "${shipped.name}"`)
      const next: Skill = {
        ...skills[i]!,
        name: shipped.name,
        description: shipped.description,
        instructions: shipped.instructions,
        updatedAt: new Date().toISOString(),
      }
      skills[i] = next
      return next
    }

    case 'delete_skill': {
      const i = skills.findIndex((s) => s.id === args.id)
      if (skills[i]?.fromLibrary)
        throw new Error('This skill comes with Jatayu; switch it off instead')
      if (i >= 0) skills.splice(i, 1)
      return undefined
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

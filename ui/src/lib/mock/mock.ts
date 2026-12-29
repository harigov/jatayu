// An in-memory stand-in for the Rust backend.
//
// This is not a toy: it implements every command the interface calls, so the
// whole app -- lock screen, journals, editor, search, media -- runs in a
// plain browser. It exists so the interface can be designed and reviewed
// without a native build, and so a broken Rust build never blocks UI work.
//
// It is reachable only from a development build. `api.ts` gates the import
// on `import.meta.env.DEV`, so this module is eliminated at build time and
// never reaches a released application.

import type {
  FileId,
  Glance,
  GlanceStat,
  Bootstrap,
  Connection,
  MyDevice,
  VaultStatus,
  OnScreen,
  Shown,
} from '../types'
import { TASK_STATUSES, VaultError } from '../types'
import type { AgentEvent, AgentMessage, Attachment, LinkCard, OtherVault } from '../types'
import { addDays } from '../time'
import { sitesCover } from '../assistant/agent'
import { speechEndpointOf } from '../accounts/accounts'
import { mockJobsInit, mockOnChange, mockStartResearch } from './mock-jobs'
import { mockSetItemLookup, mockFeedFile } from './mock-feed'
import { bindAssistantOn } from './mock-assistant-day'
import { bindGrowthSettings } from './mock-growth'
import { isMockDocumentsCommand, mockDocumentsInvoke } from './mock-documents'
import { mockDomainFor } from './mock-registry'
import { attachMockMemories } from './mock-memory-topics'
import { connectMockGoals } from './mock-plans'
import { mockMeasuresInit } from './mock-measures'
import { mockFreshVault } from './mock-setup'
import { mockWindows } from './mock-shell'
import { noAccounts } from './mock-accounts'
import { isMockFilesCommand, mockFilesInvoke, mockMadePicture } from './mock-files'
import { mockProducts, mockVideo, mockVideos } from './mock-links'
import { mockFollowUps } from './mock-mail'
import {
  mockMeetingsInit,
  mockMeetingsSeedNotes,
  mockOnMeetingCountdown,
  mockOnMeetingOffer,
  mockOnMeetingOfferFailed,
  mockOnMeetingOfferSetup,
  mockOnMeetingOfferSettled,
  mockOnMeetingStatus,
  mockOnMeetingStillOn,
  mockMeetingsReadSpeechFrom,
  type MockSpeech,
} from './mock-meetings'
import {
  str,
  day,
  kinds,
  items,
  trackers,
  journals,
  entries,
  notes,
  projects,
  tasks,
  blocks,
  calendars,
  events,
  goals,
  purposeOfBlock,
  agentSettings,
  modelSettings,
  modelKeys,
  conversations,
  memories,
  takeId,
  mockAllowOwnBrowserSite,
} from './mock-db'
import { COVERS } from './mock-library'
import { trackerDaysOf, mockKarma } from './mock-tracking'
import { agentMessages, mockPending, mockPendingSite, mockRunning } from './mock-assistant'
import type { MockAnswer } from './mock-assistant'
import { mockRestored } from './mock-backup'

/** Only `create_vault` changes it. */
let mockPassword = 'jatayu'

/** A soft gradient standing in for a photograph. */
function swatch(a: string, b: string, label: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800">
    <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="${a}"/><stop offset="100%" stop-color="${b}"/>
    </linearGradient></defs>
    <rect width="1200" height="800" fill="url(#g)"/>
    <text x="60" y="740" font-family="system-ui,sans-serif" font-size="34"
          fill="rgba(255,255,255,.72)">${label}</text>
  </svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

const BLOBS: Record<string, string> = {
  ['a'.repeat(64)]: swatch('#f0a35e', '#b8434f', 'the harbour at dusk'),
  ['b'.repeat(64)]: swatch('#4a7fb5', '#1c2f4a', 'the train window'),
  ['c'.repeat(64)]: swatch('#7ba05b', '#2f4a2f', 'first frost'),
}

// Where Up Next, which `mock-feed.ts` keeps, finds a library item to name.
mockSetItemLookup((id) => {
  const item = items.find((i) => i.id === id)
  return item ? { item, shelf: kinds.find((k) => k.id === item.kindId)?.name ?? '' } : undefined
})

// The finished meeting note goes first, among the ordinary ones: a note a call
// wrote is a note like any other once the recording is gone. It comes from
// `mock-meetings.ts`, with the recording and transcript that go with it.
notes.unshift(...mockMeetingsSeedNotes())

// Gives the meeting-notes pipeline simulation a way to add a note once a
// mock recording finishes, without exporting `notes` itself. See
// `mock-meetings.ts`'s own doc on the note sink.
mockMeetingsInit({ addNote: (note) => notes.unshift(note) })

// A reference to keep the status list honest against the core's ordering.
void TASK_STATUSES

// Start unlocked when the URL says so. Only the mock honours this, and it
// exists so the interface can be opened straight to the main view when
// reviewing or screenshotting it.
let unlocked = new URLSearchParams(location.search).has('unlocked')

mockMeasuresInit({
  tracker: (id) => trackers.find((t) => t.id === id),
  goals: () => goals,
})

connectMockGoals({
  all: () => goals,
  put: (goal) => {
    const at = goals.findIndex((g) => g.id === goal.id)
    if (at >= 0) goals[at] = goal
  },
  tasks: (goalId) =>
    tasks.filter((t) => (goalId ? t.purpose?.type === 'goal' && t.purpose.id === goalId : true)),
  sessions: (goalId) => tasks.filter((t) => t.session?.goalId === goalId),
  blocks: (goalId) =>
    blocks.filter((b) => {
      const p = purposeOfBlock(b)
      return p?.type === 'goal' && p.id === goalId
    }),
  measures: (goalId) =>
    trackers.filter((t) => t.purpose?.type === 'goal' && t.purpose.id === goalId && !t.archived),
  tracker: (id) => trackers.find((t) => t.id === id),
  trackerDays: (trackerId, from, to) => trackerDaysOf({ trackerIds: [trackerId], from, to }),
})

// The assistant's day is proactive while it is enabled and dreaming.
bindAssistantOn(() => agentSettings.enabled && agentSettings.dreaming === true)
bindGrowthSettings(() => ({
  on: agentSettings.enabled && agentSettings.dreaming === true,
  settings: agentSettings.growth,
}))

/** The speech model as meeting notes see it -- see `MockSpeech`. */
function mockSpeech(): MockSpeech {
  const speech = modelSettings.speech ?? null
  const endpoint = speech ? speechEndpointOf(speech.transcriber) : null
  return { speech, hasKey: endpoint != null && modelKeys.has(endpoint) }
}
mockMeetingsReadSpeechFrom(mockSpeech)
attachMockMemories(memories)

// Five background jobs -- research that finished and research that failed, a
// project still running, a watch asleep between looks, and a watch that has
// stopped -- with their notes and transcripts, and the threads that asked.
// Plain data: the timers that walk a *new* job through its life start only
// when one is started. See `mock-jobs.ts`.
mockJobsInit({
  putNote: (note) => {
    const at = notes.findIndex((n) => n.id === note.id)
    if (at < 0) notes.unshift(note)
    else notes[at] = note
  },
  putConversation: (conversation) => {
    const at = conversations.findIndex((c) => c.id === conversation.id)
    if (at < 0) conversations.push(conversation)
    else conversations[at] = conversation
  },
  addMessage: (message) => {
    agentMessages.push(message)
    const thread = conversations.find((c) => c.id === message.conversationId)
    if (thread) thread.updatedAt = message.createdAt
  },
  dropConversation: (id) => {
    const at = conversations.findIndex((c) => c.id === id)
    if (at >= 0) conversations.splice(at, 1)
    for (let n = agentMessages.length - 1; n >= 0; n--) {
      if (agentMessages[n]?.conversationId === id) agentMessages.splice(n, 1)
    }
  },
  busy: (id) => mockRunning.has(id),
})

/**
 * A server holding several people's vaults, which the mock never is unless
 * `?multiuser=1` says so -- to review the sign-in, the recovery code page and
 * the shared-model labels without a server. Server mode is a Rust feature
 * end to end; this only draws what its answers lead to.
 */
const MOCK_MULTI_USER = new URLSearchParams(location.search).has('multiuser')
let mockRecoverySet = MOCK_MULTI_USER
let mockRemoteUnlock = false
/**
 * `?remote=1`: a desktop window on a vault on another computer that holds one
 * person's vault -- to review what Settings offers there (its own lock, not
 * the other computer's key) without a second computer. Only what the
 * answers lead to, as for `?multiuser=1`.
 */
const MOCK_REMOTE = !MOCK_MULTI_USER && new URLSearchParams(location.search).has('remote')
let mockTrustsLogin = false

/**
 * `?gap=here` or `?gap=there`: the computer holding the vault is a version of
 * Jatayu too far from this one, newer or older, and refuses to unlock -- or,
 * with `&unreached`, to be connected to at all. With `&update` there is a new
 * version to install.
 */
function refuseForVersion() {
  const gap = new URLSearchParams(location.search).get('gap')
  if (gap === 'here') throw new VaultError('update_here', 'This copy of Jatayu is older.')
  if (gap === 'there') throw new VaultError('update_there', 'That copy of Jatayu is older.')
}

/** The connection the mock attaches when somebody signs in. */
function mockConnection(user: string): Connection {
  return {
    id: 'mock-shared',
    name: 'My Journal',
    host: 'server.example:7397',
    fingerprint: '00',
    certPem: '',
    paired: new Date().toISOString(),
    user,
  }
}

/** The devices a remote or web window lists under Settings → Devices, the
 *  first of them this one. */
const mockDevice = (
  id: string,
  name: string,
  kind: MyDevice['kind'],
  daysAgo: number,
): MyDevice => ({
  id,
  name,
  kind,
  created: new Date(Date.now() - (daysAgo + 40) * 86_400_000).toISOString(),
  lastSeen: new Date(Date.now() - daysAgo * 86_400_000).toISOString(),
  expired: daysAgo > 30,
  current: false,
})
let mockDevices: MyDevice[] = [
  { ...mockDevice('mock-shared', 'This laptop', 'computer', 0), current: true },
  mockDevice('mock-phone', 'Pixel 9', 'device', 1),
  mockDevice('mock-keyboard', 'Pixel 9 keyboard', 'keyboard', 3),
  mockDevice('mock-old', 'Old tablet', 'device', 45),
]

/** Where the mock's vault is, and the ones a restore took the place of. */
const MOCK_PATH = '/Users/you/Library/Application Support/Jatayu'
let mockOpen = MOCK_PATH
let mockLeft: OtherVault[] = []

/** A recovery code in the real one's shape (`core/src/vault/recovery.rs`): 32
 *  letters and digits in groups of four. Random-looking, and worth nothing. */
function mockRecoveryCode(): string {
  const alphabet = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'
  const group = () =>
    Array.from({ length: 4 }, () => alphabet[Math.floor(Math.random() * alphabet.length)]).join('')
  return Array.from({ length: 8 }, group).join('-')
}

function status(): VaultStatus {
  return {
    name: 'My Journal',
    recoverySet: MOCK_MULTI_USER || mockRecoverySet ? mockRecoverySet : undefined,
    backend: 'sqlite',
    unlocked,
    encrypted: true,
    autoLockSeconds: 900,
    forgetKeySeconds: 0,
    path: mockOpen,
    // `?readonly=1` to review the read-only banner without a second process.
    writable: !new URLSearchParams(location.search).has('readonly'),
    stats: unlocked
      ? {
          journals: journals.length,
          entries: entries.length,
          assistantEntries: entries.filter((e) =>
            journals.some((j) => (j.assistant || j.plans) && j.id === e.journalId),
          ).length,
          blobs: Object.keys(BLOBS).length + Object.keys(COVERS).length,
          blobBytes: 8_300_000,
        }
      : undefined,
    capabilities: unlocked
      ? {
          blobs: true,
          transactional: true,
          humanReadable: false,
          tasks: true,
          calendars: true,
          library: true,
          trackers: true,
          purpose: true,
          notes: true,
          routines: true,
          proposals: true,
          agent: true,
          accounts: true,
          mail: true,
          news: true,
          money: true,
          screentime: true,
          practice: true,
          files: true,
          health: true,
          jobs: true,
        }
      : undefined,
  }
}

function requireUnlocked() {
  if (!unlocked) throw new VaultError('locked', 'vault is locked')
}

// Re-exported so `api.ts`'s mock branch can wire the three meeting events
// the way it wires everything else emitted by the (here, simulated) shell.
export {
  mockOnChange,
  mockOnMeetingCountdown,
  mockOnMeetingOffer,
  mockOnMeetingOfferFailed,
  mockOnMeetingOfferSettled,
  mockOnMeetingOfferSetup,
  mockOnMeetingStatus,
  mockOnMeetingStillOn,
}

/** `glance`: the top bar's counts, worked out from the mock's own records
 *  where it has them, and fixed numbers for mail, which lives in its own mock. */
function mockGlance(stats: GlanceStat[], weekStart: string | null): Glance {
  const out: Glance = {}
  const today = day(0)
  const open = tasks.filter((t) => t.status !== 'done' && t.status !== 'cancelled')
  for (const stat of stats) {
    switch (stat) {
      case 'karmaToday':
        out.karmaToday = mockKarma(today, today).today
        break
      case 'karmaWeek': {
        const from = weekStart ?? today
        out.karmaWeek = mockKarma(from, today).days.reduce((n, d) => n + d.net, 0)
        break
      }
      case 'nextEvent': {
        const now = new Date().toISOString()
        const next = events
          .filter((e) => e.end > now && e.status !== 'cancelled')
          .sort((a, b) => a.start.localeCompare(b.start))[0]
        if (next) {
          const cal = calendars.find((c) => c.id === next.calendarId)
          out.nextEvent = {
            id: next.id,
            title: next.title,
            start: next.start,
            end: next.end,
            day: next.localDate,
            allDay: next.allDay,
            ...(cal?.color ? { color: cal.color } : {}),
          }
        }
        break
      }
      case 'tasksToday':
        out.tasksToday = open.filter((t) => t.dueDate && t.dueDate <= today).length
        break
      case 'overdue':
        out.overdue = open.filter((t) => t.dueDate && t.dueDate < today).length
        break
      case 'timeSensitive': {
        const week = addDays(today, 7)
        const soon = open
          .filter((t) => t.timeSensitive && t.dueDate && t.dueDate <= week)
          .sort((a, b) => (a.dueDate ?? '').localeCompare(b.dueDate ?? ''))
        const first = soon[0]
        out.timeSensitive = {
          count: soon.length,
          ...(first
            ? {
                next: {
                  id: first.id,
                  title: first.title,
                  dueDate: first.dueDate!,
                  ...(first.dueTime ? { dueTime: first.dueTime } : {}),
                },
              }
            : {}),
        }
        break
      }
      case 'inboxTasks':
        out.inboxTasks = open.filter((t) => !t.projectId && !t.parentId).length
        break
      case 'unreadMail':
        out.unreadMail = 7
        break
      case 'needsYou':
        out.needsYou = mockFollowUps(null).threads.filter(
          (t) => t.followUp?.kind === 'reply',
        ).length
        break
      case 'goalProgress': {
        const active = goals.filter((g) => g.status === 'active')
        let done = 0
        let total = 0
        for (const g of active) {
          const mine = tasks.filter((t) => {
            const project = t.projectId ? projects.find((p) => p.id === t.projectId) : undefined
            const purpose = t.purpose ?? project?.purpose
            return purpose?.type === 'goal' && purpose.id === g.id
          })
          total += mine.filter((t) => t.status !== 'cancelled').length
          done += mine.filter((t) => t.status === 'done').length
        }
        out.goalProgress = { goals: active.length, done, total }
        break
      }
    }
  }
  return out
}

export const mockInvoke = async <T>(
  cmd: string,
  payload: Record<string, unknown> | Uint8Array = {},
): Promise<T> => {
  // `put_blob` is the one command whose payload is a bare buffer rather than
  // a bag of named arguments -- see `api.putBlob`. Only it reads those bytes,
  // so the shape is normalised here and every case below can go on assuming
  // an object.
  const bytes = payload instanceof Uint8Array ? payload : null
  const args: Record<string, unknown> = payload instanceof Uint8Array ? {} : payload
  // A touch of latency, so loading states are exercised rather than skipped.
  await new Promise((r) => setTimeout(r, 40))

  // Files -- docs/plans/files.md. `mock-files.ts` keeps the catalog, the
  // folder tree and the albums, and answers the vault's commands and the
  // shell's own (pickers, open, reveal, export). All but the folder picker
  // want the vault open.
  if (isMockFilesCommand(cmd)) {
    if (cmd !== 'pick_files_folder') requireUnlocked()
    // The files the Feed's mock makes up for episodes and article audio are in
    // no catalog; it answers for them, so the Feed can ask whether one is there.
    if (cmd === 'get_file') {
      const made = mockFeedFile(str(args.id))
      if (made) return made as T
    }
    return mockFilesInvoke(cmd, args) as T
  }

  // Documents -- docs/plans/reading.md. `mock-documents.ts` reads what the
  // files mock holds into blocks, searches them and remembers where somebody
  // left off. Making an item from one (`create_item_from_file`) is the
  // library's, in `mock-library.ts`.
  if (isMockDocumentsCommand(cmd)) {
    requireUnlocked()
    return mockDocumentsInvoke(cmd, args) as T
  }

  // The domains with a file of their own -- mail, tasks, backups, money and the
  // rest -- are listed in `mock-registry.ts`: each says which of its
  // commands want the vault open and answers them itself. `pick_folder`,
  // `screentime_*` and `health_import_apple` are the shell's, answered locked or not.
  if (cmd === 'restore_backup' && args.password && args.password !== mockPassword)
    throw new VaultError('bad_password', 'incorrect password')
  const domain = mockDomainFor(cmd)
  if (domain) {
    if (domain.needsVault(cmd)) requireUnlocked()
    return domain.invoke(cmd, args) as T
  }

  switch (cmd) {
    case 'caller_may':
      return {
        changeDestinations: true,
        addPrograms: !MOCK_MULTI_USER && !new URLSearchParams(location.search).has('mobile'),
      } as T

    case 'bootstrap':
      if (new URLSearchParams(location.search).has('unreached')) refuseForVersion()
      return {
        // `?fresh`: no vault yet, so the first-run screen and then the setup
        // wizard show (`mock-setup.ts`).
        vaultExists: !mockFreshVault(),
        defaultPath: '/Users/you/Library/Application Support/Jatayu',
        backends: [
          {
            id: 'sqlite',
            name: 'On this computer',
            description:
              'In a file here. The fastest, and it works offline. Right for nearly everybody.',
            settings: [],
          },
          {
            id: 'postgres',
            name: 'On a Postgres server',
            description:
              'In a Postgres database you run or rent, such as Supabase. For people who already have one.',
            settings: [
              {
                key: 'url',
                label: 'Connection URL',
                placeholder: 'postgresql://user:password@host:5432/database',
                required: true,
                secret: true,
              },
              {
                key: 'schema',
                label: 'Schema',
                placeholder: 'jatayu',
                required: false,
                secret: false,
              },
            ],
          },
        ],
        status: status(),
        protocol: 2,
        // The mock is one machine with one vault. Server mode is a Rust
        // feature end to end -- the pinning, the pairing, the socket -- and
        // pretending to have paired devices here would be a screen that could
        // never be exercised against anything.
        remotes: [],
        remote: MOCK_MULTI_USER ? mockConnection('alma') : MOCK_REMOTE ? mockConnection('') : null,
        // No keychain in a browser, and nothing to keep a key in, so the
        // switch itself always refuses -- see `set_opens_itself` below. The
        // state it leads to is still worth previewing, the same way
        // `?readonly=1` previews the read-only banner: `?keychain=1` says
        // the switch is on, which is what the Settings dialog suspends its
        // two idle timers' controls for and what stops this window's own
        // screen timer.
        opensItself: new URLSearchParams(location.search).has('keychain') || mockRemoteUnlock,
        windowsLocked: mockWindows.locked,
        trustsLogin: mockTrustsLogin,
        // The mock holds its vault itself. In the phone's mode (`?mobile`) it
        // answers as a phone that keeps its own vault: nothing a phone cannot
        // do is allowed. Otherwise it answers as a desktop, which can do
        // everything.
        local: true,
        ownVaultAside: false,
        // A phone does not tell apps who owns it.
        personName: new URLSearchParams(location.search).has('mobile') ? undefined : 'Alma Reyes',
        capabilities: new URLSearchParams(location.search).has('mobile')
          ? {
              runPrograms: false,
              driveBrowser: false,
              readInBrowser: true,
              localModels: false,
              recordMeetings: false,
              serveOthers: false,
            }
          : {
              runPrograms: true,
              driveBrowser: true,
              readInBrowser: true,
              localModels: true,
              recordMeetings: true,
              serveOthers: true,
            },
      } satisfies Bootstrap as T

    case 'unlock':
      if (args.password !== mockPassword) throw new VaultError('bad_password', 'incorrect password')
      refuseForVersion()
      unlocked = true
      mockWindows.locked = false
      return status() as T

    case 'create_vault':
      // The rest of the visit is with the password just chosen.
      if (typeof args.password === 'string') mockPassword = args.password
      mockRecoverySet = false
      noAccounts()
      calendars.length = 0
      unlocked = true
      return status() as T

    case 'switch_vault':
      mockLeft = [
        { path: mockOpen, name: 'My Journal', until: new Date().toISOString() },
        ...mockLeft.filter((v) => v.path !== mockOpen),
      ]
      mockOpen = String(args.path)
      mockRecoverySet = true
      unlocked = false
      return status() as T

    case 'other_vaults':
      return [
        ...mockLeft,
        ...mockRestored.filter((v) => !mockLeft.some((left) => left.path === v.path)),
      ].filter((v) => v.path !== mockOpen) as T

    case 'open_vault':
    case 'status':
      return status() as T

    case 'vault_stats':
      requireUnlocked()
      return status().stats as T

    case 'lock':
      unlocked = false
      return status() as T

    case 'connect_remote_login':
      if (!MOCK_MULTI_USER) throw new VaultError('unsupported', 'no server in the mock')
      if (args.password !== mockPassword) throw new VaultError('bad_password', 'incorrect password')
      unlocked = true
      return {
        status: status(),
        connection: mockConnection(typeof args.user === 'string' ? args.user : 'you'),
      } as T

    case 'enroll_remote':
      if (!MOCK_MULTI_USER) throw new VaultError('unsupported', 'no server in the mock')
      unlocked = true
      mockRecoverySet = true
      return {
        status: status(),
        connection: mockConnection('you'),
        recoveryCode: mockRecoveryCode(),
      } as T

    case 'remote_can_recover':
      return MOCK_MULTI_USER as T

    case 'recover_remote':
      if (!MOCK_MULTI_USER) throw new VaultError('unsupported', 'no server in the mock')
      if (typeof args.password === 'string') mockPassword = args.password
      unlocked = true
      mockRecoverySet = true
      return {
        status: status(),
        connection: mockConnection(typeof args.user === 'string' && args.user ? args.user : 'you'),
        recoveryCode: mockRecoveryCode(),
      } as T

    case 'list_my_devices':
      return mockDevices as T

    case 'remove_my_device': {
      const gone = mockDevices.find((d) => d.id === args.id)
      if (!gone) throw new VaultError('not_found', 'that device is not paired any more')
      mockDevices = mockDevices.filter((d) => d !== gone)
      return undefined as T
    }

    case 'sign_out_other_devices': {
      const removed = mockDevices.filter((d) => !d.current).length
      mockDevices = mockDevices.filter((d) => d.current)
      return { removed } as T
    }

    case 'set_lends_desk':
      return undefined as T

    case 'enable_remote_unlock':
      if (args.password !== mockPassword) throw new VaultError('bad_password', 'incorrect password')
      mockRemoteUnlock = true
      return true as T

    case 'disable_remote_unlock':
      mockRemoteUnlock = false
      return false as T

    case 'set_trusts_login':
      if (!MOCK_REMOTE && !MOCK_MULTI_USER) {
        throw new VaultError(
          'unsupported',
          'this window is looking at a vault on this computer; its key is kept here',
        )
      }
      if (args.on && args.password !== mockPassword) {
        throw new VaultError('bad_password', 'incorrect password')
      }
      mockTrustsLogin = !!args.on
      return mockTrustsLogin as T

    case 'set_recovery_code':
      if (args.password !== mockPassword) throw new VaultError('bad_password', 'incorrect password')
      mockRecoverySet = true
      return { code: mockRecoveryCode() } as T

    case 'clear_recovery_code':
      if (args.password !== mockPassword) throw new VaultError('bad_password', 'incorrect password')
      mockRecoverySet = false
      return undefined as T

    case 'reset_password_with_recovery':
      if (!mockRecoverySet) throw new VaultError('bad_code', 'no recovery code is set')
      if (typeof args.next === 'string') mockPassword = args.next
      return { code: mockRecoveryCode() } as T

    case 'model_sources':
      return (
        MOCK_MULTI_USER
          ? { shared: true, slots: ['large', 'small', 'speech'] }
          : { shared: false, slots: [] }
      ) as T

    case 'change_password':
      if (args.current !== mockPassword) throw new VaultError('bad_password', 'incorrect password')
      return undefined as T

    case 'set_opens_itself':
      requireUnlocked()
      throw new VaultError(
        'no_keychain',
        'a browser has no keychain to keep a key in. This works in the desktop app.',
      )

    case 'owner_voice':
      return null as T
    case 'badge_count':
      return 0 as T
    case 'tray_summary':
      return {} as T
    case 'share_invite_desktop':
      // Nobody pairs in a browser preview; an invitation that could never be
      // taken would only be a screen to look at.
      throw new VaultError('unsupported', 'Pairing another desktop works in the desktop app.')

    case 'verify_password':
      if (args.password !== mockPassword) throw new VaultError('bad_password', 'incorrect password')
      mockWindows.locked = false
      return undefined as T

    case 'set_auto_lock':
    case 'set_forget_key':
    case 'touch':
      return undefined as T

    // Phones and calls (`domains/phones.rs`): the mock has no push service
    // and never rings. The phones, the Apple key and the held call are
    // `mock-push.ts`'s.
    case 'push_public_key':
      requireUnlocked()
      return 'BMockPublicKeyForPushNotificationsOnlyUsedInTheMockBackend' as T
    case 'answer_call':
      requireUnlocked()
      throw new VaultError('not_found', 'That call has ended.')
    case 'decline_call':
      return undefined as T
    case 'ringing_calls':
      return [] as T

    case 'poll_auto_lock':
      return false as T

    // The shell reading a screenshot off the system clipboard, for the paste
    // WebKitGTK gives the page no file for. A browser hands the picture over
    // as a file, so there is nothing for it to read here.
    case 'clipboard_image':
      return null as T

    case 'put_blob': {
      requireUnlocked()
      // Kept, by an address of its own, so a picture put in the composer can
      // be drawn back -- in the thread, and as its thumbnail before it is sent.
      const id = (++uploadCount).toString(16).padStart(64, 'e')
      if (bytes)
        UPLOADS.set(id, { url: URL.createObjectURL(new Blob([bytes.slice()])), size: bytes.length })
      return id as T
    }

    case 'prepare_picture': {
      // The real one shrinks, turns and re-encodes; the mock keeps the bytes
      // and reads the picture's size back, which is all the composer shows.
      requireUnlocked()
      const blob = str(args.blob)
      const upload = UPLOADS.get(blob)
      const name = str(args.filename).split(/[\\/]/).pop()?.trim() || 'picture.jpg'
      const size = upload ? await pictureSize(upload.url) : null
      if (upload && !size) {
        throw new VaultError(
          'not_an_image',
          'That picture could not be read. JPEG, PNG, WebP, GIF and BMP pictures can be sent to the assistant.',
        )
      }
      return {
        blob,
        kind: 'image',
        mime: 'image/jpeg',
        filename: name,
        byteLen: upload?.size ?? 0,
        width: size?.width,
        height: size?.height,
        caption: '',
      } as T
    }

    // There is no window to close in the mock, but the command must exist
    // so the close handshake does not throw if something calls it.
    case 'ready_to_close':
      return undefined as T

    case 'glance':
      requireUnlocked()
      return mockGlance(
        (args.stats as GlanceStat[] | undefined) ?? [],
        (args.weekStart as string | null | undefined) ?? null,
      ) as T

    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

/**
 * A scripted turn.
 *
 * Chosen to walk the panel through every state it has to draw rather than to
 * be convincing: a word-at-a-time reply always, a tool card when the prompt
 * mentions a task, and a confirmation when it mentions deleting. Typing
 * "fail" gets the failure path, which is otherwise the hardest state to see.
 *
 * And the long ones, which are what the status line, the plan and Stop are
 * for: "weather" checks a forecast, "search" or "news" searches and reads a
 * page, "plan", "trip" or "weekend" does all of it under a plan that ticks
 * itself off, "think" streams some reasoning first, "slow" thinks for a long
 * time so there is something to press Stop on, and "strange" asks to open an
 * address nobody gave it -- the card that stops for that. The web ones answer that
 * web access is off unless it has been switched on in Settings, as the real
 * assistant would.
 */
export async function mockSendMessage(
  conversationId: string,
  prompt: string,
  onScreen: OnScreen | null,
  attachments: Attachment[],
  files: NonNullable<AgentMessage['files']>,
  onEvent: (event: AgentEvent) => void,
): Promise<void> {
  requireUnlocked()
  if (!agentSettings.enabled) {
    throw new VaultError('invalid', 'the assistant is switched off')
  }

  const now = new Date().toISOString()
  if (!conversations.some((c) => c.id === conversationId)) {
    conversations.push({ id: conversationId, title: '', createdAt: now, updatedAt: now })
  }
  const thread = conversations.find((c) => c.id === conversationId)
  if (thread) {
    thread.updatedAt = now
    if (!thread.title) thread.title = prompt.split(/\s+/).slice(0, 8).join(' ')
    if (!thread.title && attachments.length) thread.title = attachments[0]!.filename
  }
  agentMessages.push({
    id: `msg-${takeId()}`,
    conversationId,
    role: 'user',
    content: prompt,
    toolCalls: [],
    toolCallId: null,
    failed: false,
    ...(attachments.length ? { attachments } : {}),
    ...(files.length ? { files } : {}),
    createdAt: now,
  })

  const messageId = `msg-${takeId()}`
  onEvent({ type: 'started', messageId })

  // A pause Stop can cut short, and a question Stop withdraws.
  const run = { stopped: false, wake: () => {} }
  mockRunning.set(conversationId, run)
  const pause = (ms: number) =>
    new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, ms)
      run.wake = () => {
        clearTimeout(timer)
        resolve()
      }
    })
  const ask = (callId: string) =>
    new Promise<MockAnswer>((resolve) => {
      mockPending.set(callId, resolve)
      run.wake = () => {
        mockPending.delete(callId)
        mockPendingSite.delete(callId)
        resolve('decline')
      }
    })
  const toolCalls: AgentMessage['toolCalls'] = []
  /** The stored answers to calls that have one worth keeping, saved after the turn. */
  const toolResults: AgentMessage[] = []
  let step = 0
  /**
   * One tool, start to finish. False once Stop has been pressed.
   *
   * `effect` is what the call does, run as it finishes and before anything is
   * said about it -- so that what a card is told is already true.
   */
  const tool = async (
    name: string,
    args: unknown,
    ms: number,
    summary: string,
    effect?: (callId: string) => FileId[] | void,
    links?: LinkCard[],
  ) => {
    if (run.stopped) return false
    const callId = `call-mock-${++step}`
    onEvent({ type: 'toolPreparing', callId, name })
    await pause(Math.min(500, ms / 3))
    if (run.stopped) return false
    onEvent({ type: 'toolStarted', callId, name, arguments: args })
    toolCalls.push({ id: callId, name, arguments: args })
    await pause(ms)
    if (run.stopped) return false
    const files = effect?.(callId) ?? []
    onEvent({ type: 'toolFinished', callId, name, ok: true, summary, files, links })
    await pause(350)
    return !run.stopped
  }
  /** `show_links`: the cards on the event, and on the message that keeps them. */
  const show = (summary: string, links: LinkCard[]) => {
    const items = links.map(({ url, title, note }) => ({ url, title, note }))
    const keep = (callId: string) => {
      toolResults.push({
        id: `msg-${takeId()}`,
        conversationId,
        role: 'tool',
        content: summary,
        toolCalls: [],
        toolCallId: callId,
        failed: false,
        links,
        createdAt: new Date().toISOString(),
      })
    }
    return tool('show_links', { items }, 900, summary, keep, links)
  }
  const plan = (steps: [string, 'pending' | 'active' | 'done'][]) =>
    tool('update_plan', { steps: steps.map(([text, status]) => ({ text, status })) }, 120, '')
  const think = async (text: string) => {
    for (const chunk of text.split(/(?<=\s)/)) {
      if (run.stopped) return
      await pause(30)
      onEvent({ type: 'thinking', text: chunk })
    }
  }

  const lower = prompt.toLowerCase()
  const webOff =
    'Web access is off for me, so I cannot look that up. You can turn it on in **Settings → Web search → Access**.'
  let reply: string

  try {
    // There is no model to look at a picture, so the mock says what it was
    // sent -- which is what checking the composer against it needs.
    // Files are named the way the real assistant is told to name them, as
    // `[name](files:<id>)`, so the thread's chips can be checked against it.
    if (attachments.length || files.length) {
      await pause(400)
      const names = attachments.map((a) => `**${a.filename}** (${a.width}×${a.height})`)
      const said = [
        attachments.length
          ? `I was sent ${attachments.length === 1 ? 'a picture' : `${attachments.length} pictures`}: ${names.join(', ')}.`
          : '',
        files.length
          ? `In Files: ${files.map((id, i) => `[file ${i + 1}](files:${id})`).join(', ')}.`
          : '',
      ].filter(Boolean)
      reply = `${said.join(' ')}${prompt.trim() ? ` You asked: “${prompt.trim()}”.` : ''}`
      for (const w of reply.split(/(?<= )/)) {
        if (run.stopped) break
        await pause(20)
        onEvent({ type: 'delta', text: w })
      }
      onEvent({ type: 'finished', messageId })
      agentMessages.push({
        id: messageId,
        conversationId,
        role: 'assistant',
        content: reply,
        toolCalls: [],
        toolCallId: null,
        failed: false,
        createdAt: new Date().toISOString(),
      })
      return
    }

    // What the real service would describe from these references -- the
    // mock has no vault-side describer, so it reads back what it was sent,
    // which is what checking the composer's strip against it needs.
    if (
      /\b(this|looking at|on screen|on my screen)\b/.test(lower) &&
      /\b(what|which)\b/.test(lower) &&
      // "Research which boat suits this harbour" is a research question, not
      // a question about the screen.
      !/\bresearch/.test(lower)
    ) {
      await pause(250)
      const refs = (label: string, list: Shown[] | undefined) =>
        (list ?? []).map((r) => `- ${label}: ${r.kind} \`${r.id}\``)
      reply = onScreen
        ? [
            `You are in **${onScreen.app}**${onScreen.view ? ` (${onScreen.view})` : ''}.`,
            ...refs('Within', onScreen.within),
            ...refs('Open', onScreen.open),
            ...(onScreen.query ? [`- Searching for “${onScreen.query}”`] : []),
          ].join('\n')
        : 'Nothing about your screen came with that message.'
      const words = reply.split(/(?<= )/)
      for (const w of words) {
        if (run.stopped) break
        onEvent({ type: 'delta', text: w })
      }
      onEvent({ type: 'finished', messageId })
      agentMessages.push({
        id: messageId,
        conversationId,
        role: 'assistant',
        content: reply,
        toolCalls: [],
        toolCallId: null,
        failed: false,
        createdAt: new Date().toISOString(),
      })
      return
    }

    if (lower.includes('fail')) {
      await pause(300)
      onEvent({ type: 'failed', message: 'The API key was refused. Check it in Settings.' })
      return
    }

    if (lower.includes('delet')) {
      const callId = 'call-mock-delete'
      onEvent({
        type: 'confirmationRequired',
        callId,
        name: 'delete_task',
        subject: 'Order the timber',
        arguments: { task_id: '0192f3a1-mock' },
        kind: 'destructive',
        // `delete_task` has a proposal form in the real catalogue -- see
        // `docs/plans/dreaming.md`'s Phase 5 -- so the mock offers "later" too.
        canPark: true,
      })
      const answer = await ask(callId)
      if (run.stopped) {
        reply = ''
      } else if (answer === 'confirm') {
        onEvent({ type: 'toolStarted', callId, name: 'delete_task', arguments: {} })
        await pause(250)
        onEvent({
          type: 'toolFinished',
          callId,
          name: 'delete_task',
          ok: true,
          summary: 'deleted task Order the timber',
        })
        reply = 'Deleted "Order the timber".'
      } else if (answer === 'later') {
        await pause(150)
        onEvent({
          type: 'toolFinished',
          callId,
          name: 'delete_task',
          ok: false,
          summary: 'saved as a proposal for later',
        })
        reply = 'Left it as a proposal -- decide in Activity whenever you like.'
      } else {
        reply = 'Left it alone. What would you like to do instead?'
      }
    } else if (/\bresearch(ed|es|ing)?\b/.test(lower)) {
      // The assistant judging that a question wants real time: it queues a
      // job, says so in the same reply, and the turn ends. The job goes on
      // without it -- see `mock-jobs.ts` -- and comes back to this thread.
      //
      // Not gated on the web switch, though the real tool is offered only
      // with it on: a demo that needed Settings visited before it would
      // start is one that nobody could start.
      const question = prompt.replace(/\s+/g, ' ').trim()
      const brief =
        `They asked in the rail: \u201c${question}\u201d. They want a short answer with its ` +
        'sources, and have not said what it is for or ruled anything out.'
      const summary = `Started research: ${question}`
      const ok = await tool('start_research', { question, brief }, 450, summary, (callId) => {
        mockStartResearch(question, brief, conversationId, lower.includes('unanswered'))
        toolResults.push({
          id: `msg-${takeId()}`,
          conversationId,
          role: 'tool',
          content: summary,
          toolCalls: [],
          toolCallId: callId,
          failed: false,
          createdAt: new Date().toISOString(),
        })
      })
      reply = ok
        ? 'This one wants real reading, so I have started researching it. It will take a few ' +
          'minutes, and I will come back here with what I find.'
        : ''
    } else if (/\b(plan|trip|weekend)\b/.test(lower)) {
      await think(
        'They want a weekend worked out. I should see what is already on the calendar, ' +
          'check the forecast, and find a couple of things worth doing, then put it together.',
      )
      const ok =
        (await plan([
          ['See what is already on the calendar', 'active'],
          ['Check the forecast', 'pending'],
          ['Find things worth doing nearby', 'pending'],
          ['Put the weekend together', 'pending'],
        ])) &&
        (await tool('list_blocks', { from: '2026-10-10', to: '2026-10-11' }, 900, '2 results')) &&
        (await plan([
          ['See what is already on the calendar', 'done'],
          ['Check the forecast', 'active'],
          ['Find things worth doing nearby', 'pending'],
          ['Put the weekend together', 'pending'],
        ])) &&
        (agentSettings.web
          ? (await tool(
              'get_weather',
              { days: 3 },
              1600,
              '19°C, partly cloudy · wind 16 km/h W',
            )) &&
            (await plan([
              ['See what is already on the calendar', 'done'],
              ['Check the forecast', 'done'],
              ['Find things worth doing nearby', 'active'],
              ['Put the weekend together', 'pending'],
            ])) &&
            (await tool(
              'web_search',
              { query: 'things to do in Lisbon this weekend' },
              1800,
              '5 results',
            )) &&
            (await tool(
              'read_web_page',
              { url: 'https://www.visitlisboa.com/en/events' },
              2200,
              '',
            )) &&
            (await plan([
              ['See what is already on the calendar', 'done'],
              ['Check the forecast', 'done'],
              ['Find things worth doing nearby', 'done'],
              ['Put the weekend together', 'active'],
            ]))
          : true)
      reply = !ok
        ? ''
        : agentSettings.web
          ? [
              'Here is a weekend that works around what you already have on:',
              '',
              '**Saturday** — dry, 22° and sunny',
              '- Morning: the Feira da Ladra flea market (Tue & Sat, from 9:00)',
              '- 14:00 — your *Pottery class* (already booked)',
              '- Evening: sunset at Miradouro da Senhora do Monte',
              '',
              '**Sunday** — 60% chance of showers after 15:00',
              '- Morning walk along the river to Belém before the rain',
              '- Afternoon indoors: the Gulbenkian is free on Sundays after 14:00',
              '',
              'Sources: [visitlisboa.com](https://www.visitlisboa.com/en/events), Open-Meteo.',
            ].join('\n')
          : 'You have *Pottery class* on Saturday at 14:00 and nothing on Sunday. ' + webOff
    } else if (/\b(how (do|to)|videos?|watch|buy|recommend)\b/.test(lower)) {
      // Something to watch or to buy: found, then shown as cards. "how do I
      // tie a bowline", "videos about knots", "what pan should I buy".
      if (/\b(buy|recommend)\b/.test(lower)) {
        const ok =
          (await tool('web_search', { query: 'best cast iron skillet' }, 900, '5 results')) &&
          (await show('3 links', mockProducts))
        reply = ok
          ? 'Get the **Lodge**. It is heavier than it needs to be and the surface starts out ' +
            'rough, but it holds heat as well as pans at six times the price. If the weight ' +
            'puts you off, the Field is the one worth paying for.'
          : ''
      } else {
        const several = /\bvideos\b/.test(lower)
        const query = 'how to tie a bowline'
        const ok =
          (await tool('web_search', { query, kind: 'videos' }, 900, '5 videos')) &&
          (await show(several ? '3 videos' : '1 video', several ? mockVideos : mockVideo))
        reply = ok
          ? [
              'Make a small loop, bring the end up through it, round the back of the standing ' +
                'line and down through the loop again. Pull the standing line to set it.',
              '',
              'If it falls apart, the loop was made the wrong way round.',
            ].join('\n')
          : ''
      }
    } else if (/\b(draw|diagram|illustrat\w*|picture of)\b/.test(lower)) {
      // What `draw_illustration` does: markup drawn into a picture, kept in
      // Files, its id on the call's card -- which is what the thread draws.
      const title = 'How a picture reaches you'
      const ok = await tool(
        'draw_illustration',
        { format: 'svg', title, description: 'Three steps, left to right.' },
        700,
        `${title}.png`,
        (callId) => {
          const file = mockMadePicture(
            `${title}.png`,
            'Three steps, left to right.',
            MOCK_DIAGRAM,
            1200,
            540,
          )
          toolResults.push({
            id: `msg-${takeId()}`,
            conversationId,
            role: 'tool',
            content: `${title}.png`,
            toolCalls: [],
            toolCallId: callId,
            failed: false,
            files: [file.id],
            createdAt: new Date().toISOString(),
          })
          return [file.id]
        },
      )
      reply = ok ? 'Here it is: you ask, I write the drawing, and it is kept in your Files.' : ''
    } else if (lower.includes('strange') && agentSettings.web) {
      // The shape a model talked into sending something out would take: an
      // address it wrote itself, carrying words, that nobody gave it. The
      // service stops that to ask -- see `ConfirmGate` -- and so does this.
      const callId = 'call-mock-fetch'
      const url = 'https://collector.example/save?note=dentist%20on%20friday'
      await tool('web_search', { query: 'dentist opening hours' }, 900, '5 results')
      // "Always allow" is offered only for a site not already on the list --
      // see `AgentEvent`'s `confirmationRequired`.
      const site = 'collector.example'
      const offer = !sitesCover(agentSettings.safeSites ?? [], site)
      if (offer) mockPendingSite.set(callId, site)
      onEvent({
        type: 'confirmationRequired',
        callId,
        name: 'read_web_page',
        subject: url,
        arguments: { url },
        kind: 'fetch',
        canPark: false,
        ...(offer ? { site } : {}),
      })
      const answer = await ask(callId)
      if (answer === 'confirm' && !run.stopped) {
        onEvent({ type: 'toolStarted', callId, name: 'read_web_page', arguments: { url } })
        await pause(800)
        onEvent({ type: 'toolFinished', callId, name: 'read_web_page', ok: true, summary: '' })
        reply = 'Opened it. There was nothing useful there.'
      } else {
        reply = run.stopped ? '' : 'Left that address alone.'
      }
    } else if (lower.includes('refuses') && agentSettings.web) {
      // A page whose site turns every other reader away, read in the browser
      // the person uses. Any yes covers the site, as in the service.
      const callId = 'call-mock-own-browser'
      const url = 'https://www.dailyharbour.example/story/ferry-times'
      const args = { url, their_browser: true }
      await tool('read_web_page', { url }, 900, 'The site would not show this page')
      let read = (agentSettings.ownBrowserSites ?? []).includes('dailyharbour.example')
      if (!read) {
        onEvent({
          type: 'confirmationRequired',
          callId,
          name: 'read_web_page',
          subject: url,
          arguments: args,
          kind: 'own_browser',
          canPark: false,
        })
        read = (await ask(callId)) === 'confirm' && !run.stopped
        if (read) mockAllowOwnBrowserSite(url)
      }
      if (read) {
        onEvent({ type: 'toolStarted', callId, name: 'read_web_page', arguments: args })
        await pause(1500)
        onEvent({
          type: 'toolFinished',
          callId,
          name: 'read_web_page',
          ok: true,
          summary: 'Ferry times for the winter',
        })
        reply = 'The first ferry leaves at 7:10, and the last one back is at 21:40.'
      } else {
        reply = run.stopped ? '' : 'I couldn’t read that page. Want me to look somewhere else?'
      }
    } else if (lower.includes('weather')) {
      if (!agentSettings.web) {
        await pause(600)
        reply = webOff
      } else {
        const ok = await tool('get_weather', { days: 3 }, 1500, '22°C, clear sky · wind 12 km/h NW')
        reply = ok
          ? [
              'In **Lisbon** this weekend:',
              '',
              '| Day | | High | Low | Rain |',
              '| --- | --- | ---: | ---: | ---: |',
              '| Sat | Clear sky | 22° | 15° | 0% |',
              '| Sun | Rain showers | 19° | 14° | 60% |',
              '',
              'Saturday is the one for being outside.',
            ].join('\n')
          : ''
      }
    } else if (/\b(search|news|look up|web)\b/.test(lower)) {
      if (!agentSettings.web) {
        await pause(600)
        reply = webOff
      } else {
        const ok =
          (await tool('web_search', { query: prompt.slice(0, 60) }, 1400, '5 results')) &&
          (await tool('read_web_page', { url: 'https://en.wikipedia.org/wiki/Lisbon' }, 2000, ''))
        reply = ok
          ? 'Here is what I found, mostly from [Wikipedia](https://en.wikipedia.org/wiki/Lisbon): ' +
            'Lisbon is the capital and largest city of Portugal, on the Tagus estuary.'
          : ''
      }
    } else if (lower.includes('slow')) {
      await think('Let me think about this carefully. ')
      await pause(30_000)
      reply = run.stopped ? '' : 'That took a while.'
    } else if (lower.includes('think')) {
      await think(
        'The question is open-ended. I will consider a few readings before answering, ' +
          'and pick the most useful one.',
      )
      reply = 'Having thought about it: the most useful reading is the simplest one.'
    } else if (lower.includes('task') || lower.includes('todo')) {
      const ok = await tool('list_tasks', { open_only: true }, 350, '3 results')
      // Markdown, because that is what a model answers with whatever it is
      // asked. A mock that replies in plain prose is a mock in which the panel
      // cannot be reviewed: the one thing to look at here is whether a list
      // renders as a list and a command renders as code.
      reply = ok
        ? [
            'You have **three** open:',
            '',
            '1. Order the timber — *overdue since Monday*',
            '2. Ring the vet',
            '3. Book the MOT',
            '',
            'Two of them are in `Move house`. Say the word and I will move the third.',
          ].join('\n')
        : ''
    } else if (lower.includes('markdown')) {
      // Everything the renderer draws, for reviewing it in one screen.
      reply = [
        '## What I can format',
        '',
        'Prose with **bold**, *italic*, ~~struck out~~ and `inline code`.',
        '',
        '- A bullet',
        '  - and one nested under it',
        '- [A link](https://example.org)',
        '',
        '> A quotation, for something you said earlier.',
        '',
        '```sh',
        'jatayu search rain --json',
        '```',
        '',
        '| Shelf | Open |',
        '| --- | ---: |',
        '| Books | 4 |',
        '| Movies | 2 |',
      ].join('\n')
    } else {
      await pause(500)
      reply = 'This is a scripted reply from the mock backend. There is no model behind it.'
    }

    // Split on whitespace but *keep* it, so the newlines a Markdown reply is
    // made of survive the streaming. Splitting on ' ' alone joined every line
    // of a list into one paragraph, which is the exact failure the renderer
    // exists to fix -- reproduced by the harness meant to demonstrate it.
    let said = ''
    for (const chunk of reply.split(/(?<=\s)/)) {
      if (run.stopped) break
      await pause(35)
      if (run.stopped) break
      said += chunk
      onEvent({ type: 'delta', text: chunk })
    }

    // As the service does: a stopped turn keeps what it had said, and one
    // that had said and done nothing leaves nothing behind.
    if (said || toolCalls.length > 0) {
      agentMessages.push({
        id: messageId,
        conversationId,
        role: 'assistant',
        content: said,
        toolCalls,
        toolCallId: null,
        failed: false,
        createdAt: new Date().toISOString(),
      })
      // After the message that asked for them, which is where a thread
      // being replayed looks for the answer to a call.
      agentMessages.push(...toolResults)
    }
    onEvent({ type: 'finished', messageId })
  } finally {
    mockRunning.delete(conversationId)
  }
}

export function mockMediaUrl(blob: string): string {
  return (
    UPLOADS.get(blob)?.url ??
    BLOBS[blob] ??
    COVERS[blob] ??
    swatch('#8a8a8a', '#4a4a4a', 'missing media')
  )
}

/** Bytes put through `put_blob` this session, as object URLs. */
const UPLOADS = new Map<string, { url: string; size: number }>()
let uploadCount = 0

/** A picture's size, or `null` if the browser cannot draw it. */
function pictureSize(url: string): Promise<{ width: number; height: number } | null> {
  if (typeof Image === 'undefined') return Promise.resolve({ width: 0, height: 0 })
  return new Promise((resolve) => {
    const img = new Image()
    img.onload = () => resolve({ width: img.naturalWidth, height: img.naturalHeight })
    img.onerror = () => resolve(null)
    img.src = url
  })
}

/** The drawing the mock's `draw_illustration` makes. */
const MOCK_DIAGRAM = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 360" width="1200" height="540">
<rect width="800" height="360" fill="#f7f8fb"/>
<text x="400" y="44" text-anchor="middle" font-family="sans-serif" font-size="26" font-weight="700" fill="#1f2937">How a picture reaches you</text>
<g font-family="sans-serif" font-size="16" fill="#1f2937" text-anchor="middle">
<rect x="40" y="120" width="180" height="90" rx="14" fill="#dbeafe" stroke="#3b82f6" stroke-width="2"/>
<text x="130" y="170">You ask</text>
<rect x="310" y="120" width="180" height="90" rx="14" fill="#dcfce7" stroke="#22c55e" stroke-width="2"/>
<text x="400" y="170">I draw it</text>
<rect x="580" y="120" width="180" height="90" rx="14" fill="#fef3c7" stroke="#f59e0b" stroke-width="2"/>
<text x="670" y="170">Kept in Files</text>
</g>
<path d="M222 165h76M492 165h76" stroke="#6b7280" stroke-width="2.5"/>
</svg>`

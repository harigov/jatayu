// Which mock answers which command, once.
//
// Each domain of the mock -- mail, tasks, money, backups and the rest --
// keeps its state and its answers in a file of its own with a switch of its
// own, and says here which commands are its own and which of them want the
// vault open. `mockInvoke` in `mock.ts` asks this list before it reaches its
// own switch, which is left with the vault itself and the few answers that are
// no one domain's. What two domains read or write is in `mock-db.ts`; a domain
// imports that and never `mock.ts`. (Files and Documents keep their own gate
// in `mockInvoke`: the files mock has one answer that the Feed's mock gets
// first.)
//
// A command's name goes in its domain's file, next to the switch that answers
// it. A command that wants the vault open is in the domain's `*_COMMANDS`; one
// that is the shell's own -- this computer's, answered locked or not -- is in
// its `*_SHELL_COMMANDS`.

import { MOCK_ACTIVITY_COMMANDS, mockActivity } from './mock-activity'
import { MOCK_ADMIN_SHELL_COMMANDS, mockAdmin } from './mock-admin'
import { MOCK_BOARD_COMMANDS, mockBoards } from './mock-boards'
import { MOCK_BACKUP_COMMANDS, MOCK_BACKUP_SHELL_COMMANDS, mockBackup } from './mock-backup'
import { MOCK_ASSISTANT_DAY_COMMANDS, mockAssistantDay } from './mock-assistant-day'
import { MOCK_CONNECTION_COMMANDS, mockConnections } from './mock-connections'
import { MOCK_OPENROUTER_COMMANDS, mockOpenRouter } from './mock-openrouter'
import { MOCK_PLACE_COMMANDS, mockPlaces } from './mock-places'
import { MOCK_PLANS_COMMANDS, mockPlanCommands } from './mock-plans'
import { MOCK_PRACTICE_COMMANDS, mockPractice } from './mock-practice'
import { MOCK_GROWTH_COMMANDS, mockGrowth } from './mock-growth'
import { MOCK_HEALTH_COMMANDS, MOCK_HEALTH_SHELL_COMMANDS, mockHealth } from './mock-health'
import { MOCK_MEASURE_COMMANDS, mockMeasures } from './mock-measures'
import { MOCK_MEMORY_TOPIC_COMMANDS, mockMemoryTopicCommands } from './mock-memory-topics'
import { MOCK_MONEY_COMMANDS, mockMoney } from './mock-money'
import { MOCK_NOTICE_COMMANDS, mockNotices } from './mock-notices'
import { MOCK_APP_LOCK_SHELL_COMMANDS, mockAppLock } from './mock-applock'
import { MOCK_PHONE_SHELL_COMMANDS, mockPhone } from './mock-phone'
import { MOCK_PUSH_COMMANDS, MOCK_PUSH_SHELL_COMMANDS, mockPush } from './mock-push'
import { MOCK_SPEAKING_COMMANDS, mockSpeaking } from './mock-speaking'
import { MOCK_TRASH_COMMANDS, mockTrash } from './mock-trash'
import { MOCK_SERVER_COMMANDS, MOCK_SERVER_SHELL_COMMANDS, mockServer } from './mock-server'
import { MOCK_SESSION_COMMANDS, mockSessions } from './mock-sessions'
import { MOCK_SETUP_COMMANDS, MOCK_SETUP_SHELL_COMMANDS, mockSetup } from './mock-setup'
import {
  MOCK_SCREENTIME_COMMANDS,
  MOCK_SCREENTIME_SHELL_COMMANDS,
  mockScreenTime,
} from './mock-screentime'
import { MOCK_MAIL_COMMANDS, mockMailCommands } from './mock-mail'
import {
  MOCK_MEETING_COMMANDS,
  MOCK_MEETING_SHELL_COMMANDS,
  mockMeetingCommands,
} from './mock-meetings'
import { MOCK_FEED_COMMANDS, mockFeedCommands } from './mock-feed'
import { MOCK_TEMPLATE_COMMANDS, mockTemplateCommands } from './mock-templates'
import { MOCK_JOB_COMMANDS, mockJobCommands } from './mock-jobs'
import { MOCK_TASK_COMMANDS, mockTasks } from './mock-tasks'
import { MOCK_CALENDAR_COMMANDS, mockCalendar } from './mock-calendar'
import { MOCK_LIBRARY_COMMANDS, MOCK_LIBRARY_SHELL_COMMANDS, mockLibrary } from './mock-library'
import { MOCK_GOAL_COMMANDS, mockGoals } from './mock-goals'
import { MOCK_QUICK_COMMANDS, mockQuick } from './mock-quick'
import { MOCK_JOURNAL_COMMANDS, mockJournals } from './mock-journals'
import { MOCK_NOTE_COMMANDS, mockNotes } from './mock-notes'
import { MOCK_ROUTINE_COMMANDS, mockRoutines } from './mock-routines'
import { MOCK_PROPOSAL_COMMANDS, mockProposals } from './mock-proposals'
import { MOCK_TRACKING_COMMANDS, mockTracking } from './mock-tracking'
import { MOCK_WEB_COMMANDS, mockWeb } from './mock-web'
import { MOCK_AGENT_COMMANDS, mockAgent } from './mock-agent'
import { MOCK_MODEL_COMMANDS, mockModels } from './mock-models'
import { MOCK_ASSISTANT_COMMANDS, mockAssistant } from './mock-assistant'
import { MOCK_LEARNED_COMMANDS, mockLearned } from './mock-learned'
import { MOCK_TRANSFER_COMMANDS, MOCK_TRANSFER_SHELL_COMMANDS, mockTransfer } from './mock-transfer'
import { MOCK_ACCOUNT_COMMANDS, MOCK_ACCOUNT_SHELL_COMMANDS, mockAccounts } from './mock-accounts'
import { MOCK_VOICE_COMMANDS, MOCK_VOICE_SHELL_COMMANDS, mockVoiceCommands } from './mock-voice'
import { MOCK_IMAGE_COMMANDS, MOCK_IMAGE_SHELL_COMMANDS, mockImageCommands } from './mock-images'
import { MOCK_SHELL_SHELL_COMMANDS, mockShell } from './mock-shell'

/** One file's worth of the mock: the commands it answers, and how. */
export interface MockDomain {
  /** Whether this domain answers `cmd`. */
  handles(cmd: string): boolean
  /** Whether `cmd` wants the vault open. Asked only of a command `handles` accepts. */
  needsVault(cmd: string): boolean
  /** The answer, as the real command would give it. */
  invoke(cmd: string, args: Record<string, unknown>): unknown
}

function domain(
  vault: ReadonlySet<string>,
  shell: ReadonlySet<string>,
  invoke: (cmd: string, args: Record<string, unknown>) => unknown,
): MockDomain {
  return {
    handles: (cmd) => vault.has(cmd) || shell.has(cmd),
    needsVault: (cmd) => vault.has(cmd),
    invoke,
  }
}

const NONE: ReadonlySet<string> = new Set()

/** Every domain with a file of its own, in the order they are asked. */
export const MOCK_DOMAINS: readonly MockDomain[] = [
  domain(MOCK_BACKUP_COMMANDS, MOCK_BACKUP_SHELL_COMMANDS, mockBackup),
  domain(MOCK_CONNECTION_COMMANDS, NONE, mockConnections),
  domain(MOCK_ASSISTANT_DAY_COMMANDS, NONE, mockAssistantDay),
  domain(MOCK_GROWTH_COMMANDS, NONE, mockGrowth),
  domain(MOCK_TRASH_COMMANDS, NONE, mockTrash),
  domain(MOCK_MEASURE_COMMANDS, NONE, mockMeasures),
  domain(MOCK_SPEAKING_COMMANDS, NONE, mockSpeaking),
  domain(MOCK_BOARD_COMMANDS, NONE, mockBoards),
  domain(MOCK_PLACE_COMMANDS, NONE, mockPlaces),
  domain(MOCK_MEMORY_TOPIC_COMMANDS, NONE, mockMemoryTopicCommands),
  domain(MOCK_LEARNED_COMMANDS, NONE, mockLearned),
  domain(MOCK_PLANS_COMMANDS, NONE, mockPlanCommands),
  domain(MOCK_NOTICE_COMMANDS, NONE, mockNotices),
  domain(MOCK_ACTIVITY_COMMANDS, NONE, mockActivity),
  domain(MOCK_SETUP_COMMANDS, MOCK_SETUP_SHELL_COMMANDS, mockSetup),
  domain(MOCK_MONEY_COMMANDS, NONE, mockMoney),
  domain(MOCK_PRACTICE_COMMANDS, NONE, mockPractice),
  domain(MOCK_SESSION_COMMANDS, NONE, mockSessions),
  domain(MOCK_SCREENTIME_COMMANDS, MOCK_SCREENTIME_SHELL_COMMANDS, mockScreenTime),
  domain(MOCK_HEALTH_COMMANDS, MOCK_HEALTH_SHELL_COMMANDS, mockHealth),
  domain(NONE, MOCK_ADMIN_SHELL_COMMANDS, mockAdmin),
  domain(NONE, MOCK_PHONE_SHELL_COMMANDS, mockPhone),
  domain(MOCK_PUSH_COMMANDS, MOCK_PUSH_SHELL_COMMANDS, mockPush),
  domain(NONE, MOCK_APP_LOCK_SHELL_COMMANDS, mockAppLock),
  domain(MOCK_SERVER_COMMANDS, MOCK_SERVER_SHELL_COMMANDS, mockServer),
  domain(MOCK_OPENROUTER_COMMANDS, NONE, mockOpenRouter),
  domain(MOCK_MAIL_COMMANDS, NONE, mockMailCommands),
  domain(MOCK_MEETING_COMMANDS, MOCK_MEETING_SHELL_COMMANDS, mockMeetingCommands),
  domain(MOCK_FEED_COMMANDS, NONE, mockFeedCommands),
  domain(MOCK_TEMPLATE_COMMANDS, NONE, mockTemplateCommands),
  domain(MOCK_JOB_COMMANDS, NONE, mockJobCommands),
  domain(MOCK_TASK_COMMANDS, NONE, mockTasks),
  domain(MOCK_CALENDAR_COMMANDS, NONE, mockCalendar),
  domain(MOCK_LIBRARY_COMMANDS, MOCK_LIBRARY_SHELL_COMMANDS, mockLibrary),
  domain(MOCK_GOAL_COMMANDS, NONE, mockGoals),
  domain(MOCK_QUICK_COMMANDS, NONE, mockQuick),
  domain(MOCK_JOURNAL_COMMANDS, NONE, mockJournals),
  domain(MOCK_NOTE_COMMANDS, NONE, mockNotes),
  domain(MOCK_ROUTINE_COMMANDS, NONE, mockRoutines),
  domain(MOCK_PROPOSAL_COMMANDS, NONE, mockProposals),
  domain(MOCK_TRACKING_COMMANDS, NONE, mockTracking),
  domain(MOCK_WEB_COMMANDS, NONE, mockWeb),
  domain(MOCK_AGENT_COMMANDS, NONE, mockAgent),
  domain(MOCK_MODEL_COMMANDS, NONE, mockModels),
  domain(MOCK_ASSISTANT_COMMANDS, NONE, mockAssistant),
  domain(MOCK_TRANSFER_COMMANDS, MOCK_TRANSFER_SHELL_COMMANDS, mockTransfer),
  domain(MOCK_ACCOUNT_COMMANDS, MOCK_ACCOUNT_SHELL_COMMANDS, mockAccounts),
  domain(MOCK_VOICE_COMMANDS, MOCK_VOICE_SHELL_COMMANDS, mockVoiceCommands),
  domain(MOCK_IMAGE_COMMANDS, MOCK_IMAGE_SHELL_COMMANDS, mockImageCommands),
  domain(NONE, MOCK_SHELL_SHELL_COMMANDS, mockShell),
]

/** The domain that answers `cmd`, if one does. */
export function mockDomainFor(cmd: string): MockDomain | undefined {
  return MOCK_DOMAINS.find((d) => d.handles(cmd))
}

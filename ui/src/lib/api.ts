// The single boundary between the interface and the Rust core.
//
// Everything the UI can do to a vault goes through here, which means the
// mock backend below is a complete substitute: `JATAYU_MOCK=1 npm run dev`
// runs the entire interface in a browser with no Rust, no vault and no
// native dependencies. That is what makes the design workable on its own.
//
// How a call reaches a backend is in `api/transport.ts`. The calls themselves
// are in `api/`, a file for each domain, and are put together here as one
// `api`. The calls that only name their arguments are not written by hand:
// `gen-api.mjs` writes them to `generated/api.ts`. A name is in one of those
// files and no other.

import { commandApi } from './generated/api'
import { vaultApi } from './api/vault'
import { serverApi } from './api/server'
import { sharingApi } from './api/sharing'
import { desktopApi } from './api/desktop'
import { meetingsApi } from './api/meetings'
import { sessionApi } from './api/session'
import { journalApi } from './api/journal'
import { setupApi } from './api/setup'
import { jobsApi } from './api/jobs'
import { noticesApi } from './api/notices'
import { assistantApi } from './api/assistant'
import { notesApi } from './api/notes'
import { windowApi } from './api/window'
import { tasksApi } from './api/tasks'
import { calendarApi } from './api/calendar'
import { libraryApi } from './api/library'
import { webApi } from './api/web'
import { goalsApi } from './api/goals'
import { trackingApi } from './api/tracking'
import { modelsApi } from './api/models'
import { quickApi } from './api/quick'
import { transferApi } from './api/transfer'
import { backupsApi } from './api/backups'
import { connectionsApi } from './api/connections'
import { mailApi } from './api/mail'
import { boardsApi } from './api/boards'
import { practiceApi } from './api/practice'
import { sittingsApi } from './api/sittings'
import { feedApi } from './api/feed'
import { moneyApi } from './api/money'
import { screentimeApi } from './api/screentime'
import { phoneApi } from './api/phone'
import { filesApi } from './api/files'
import { healthApi } from './api/health'
import { accountsApi } from './api/accounts'
import { activityApi } from './api/activity'

export {
  onSaveAndClose,
  onShellNotification,
  onTrayAction,
  onTrayHost,
  onRing,
  onNotificationOpened,
  onPhoneCall,
  onPhoneCallVoice,
  onChange,
  onLockState,
  onWindowsLocked,
  onStream,
  onPalette,
  onShortcutPressed,
  onUpdateChange,
  onOpenCalendar,
  onShowInMain,
  onMailLink,
  onTalk,
  onVoiceMuted,
  onMeetingOfferSettled,
  onMeetingOfferFailed,
  onMeetingOfferSetup,
  onMeetingStatus,
  onMeetingStillOn,
  onMeetingOffer,
  onMeetingCountdown,
  sendMessage,
  voiceStart,
  listenStart,
  dictationStart,
  PROOF_NEEDED,
  onProofNeeded,
  newRequestId,
  isMock,
  mobileShell,
  shellInvoke,
  isWeb,
  webAsksName,
  recoverInBrowser,
  hasShell,
  onOwnWrite,
  callCommand,
} from './api/transport'
export type { ShowInMain, OpenItem, MeetingOfferPayload, MeetingOfferAnswer } from './api/transport'
export {
  scaledSet,
  mediaUrl,
  fileUrl,
  contentRange,
  fetchWhole,
  playUrl,
  playBlobUrl,
  listenAudioUrl,
  listenTimelineUrl,
  fileVersion,
  thumbnailUrl,
} from './api/media'

export const api = {
  ...commandApi,
  ...vaultApi,
  ...serverApi,
  ...sharingApi,
  ...desktopApi,
  ...meetingsApi,
  ...sessionApi,
  ...journalApi,
  ...setupApi,
  ...jobsApi,
  ...noticesApi,
  ...assistantApi,
  ...notesApi,
  ...windowApi,
  ...tasksApi,
  ...calendarApi,
  ...libraryApi,
  ...webApi,
  ...goalsApi,
  ...trackingApi,
  ...modelsApi,
  ...quickApi,
  ...transferApi,
  ...backupsApi,
  ...connectionsApi,
  ...mailApi,
  ...boardsApi,
  ...practiceApi,
  ...sittingsApi,
  ...feedApi,
  ...moneyApi,
  ...screentimeApi,
  ...phoneApi,
  ...filesApi,
  ...healthApi,
  ...accountsApi,
  ...activityApi,
}

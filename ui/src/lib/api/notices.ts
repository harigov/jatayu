import { call } from './transport'
import type {
  AccountId,
  ConnectionId,
  NoticeChannel,
  NoticeId,
  NoticeUntil,
  NoticeUrgency,
  PushPreview,
  SourcePref,
  TrashId,
} from '../types'

export const noticesApi = {
  /** Recently deleted, newest first. See `jatayu_core::trash`. */
  listTrash: () => call('listTrash', {}),
  /** Put one entry back, under the id it had. */
  restoreTrash: (id: TrashId) => call('restoreTrash', { id }),
  /** Delete one entry for good. */
  deleteTrash: (id: TrashId) => call('deleteTrash', { id }),
  /** Delete everything in Recently deleted for good. Returns how many. */
  emptyTrash: () => call('emptyTrash', {}),
  /** What the notices router told the person, newest first; `open` for only
   *  those still open. See `notices.svelte.ts` and docs/plans/notices.md. */
  listNotices: (open = false, limit?: number) => call('listNotices', { open, limit }),
  /** Standing requests, choices per source, being away. */
  noticeSettings: () => call('noticeSettings', {}),
  /** Every source of notices, in the order to list them. */
  noticeSources: () => call('noticeSources', {}),
  /** `emailFrom` is the mail account notices are emailed from when no phone
   *  can be reached; `null` or absent means they are never emailed. */
  saveNoticePrefs: (prefs: SourcePref[], limitPerHour: number, emailFrom?: AccountId | null) =>
    call('saveNoticePrefs', { prefs, limitPerHour, emailFrom }),
  addStandingRequest: (request: {
    source: string
    about?: string
    channel?: NoticeChannel
    urgency?: NoticeUrgency
    until: NoticeUntil
    said?: string
  }) => call('addStandingRequest', request),
  endStandingRequest: (id: string) => call('endStandingRequest', { id }),
  setAway: (until?: string, said = '') => call('setAway', { until, said }),
  endAway: () => call('endAway', {}),
  /** Answer a notice with one of its answers (a label or a value). */
  answerNotice: (id: NoticeId, answer: string) => call('answerNotice', { id, answer }),
  markNoticesSeen: (ids: NoticeId[]) => call('markNoticesSeen', { ids }),
  /** Start following the helpers (coding agents) on a connection. */
  followHelpers: (connection: ConnectionId) => call('followHelpers', { connection }),
  listHelpers: () => call('listHelpers', {}),
  /** The key a browser subscribes to pushes with. See `push.svelte.ts`. */
  pushPublicKey: () => call('pushPublicKey', {}),
  /** The phones and browsers that get pushes; `mine` is this browser's push
   *  address, so the answer can say which one is this. */
  listPushPhones: (mine?: string) => call('listPushPhones', { mine }),
  addPushPhone: (endpoint: string, p256dh: string, auth: string, label: string) =>
    call('addPushPhone', { endpoint, p256dh, auth, label }),
  removePushPhone: (which: { id?: string; endpoint?: string }) => call('removePushPhone', which),
  /** How much of a notification a browser shows; the app's is chosen in it. */
  setPushPreview: (id: string, preview: PushPreview) => call('setPushPreview', { id, preview }),
  /** Which Apple push key is saved, if one is. Never the key. */
  applePushKey: () => call('applePushKey', {}),
  /** Save the `.p8` file's text with its Key ID and Team ID. */
  saveApplePushKey: (key: string, keyId: string, teamId: string) =>
    call('saveApplePushKey', { key, keyId, teamId }),
  clearApplePushKey: () => call('clearApplePushKey', {}),
  /** A notification saying notifications work, to one phone or all. */
  testPush: (id?: string) => call('testPush', { id }),
  /** Pick up a call ringing the phone: where it carries on. */
  answerCall: (id: string) => call('answerCall', { call: id }),
  declineCall: (id: string) => call('declineCall', { call: id }),
  /** Keep a call ringing while the app that a notification opened signs in. */
  holdCall: (id: string) => call('holdCall', { call: id }),
  /** The calls ringing now, for a window that opens while one rings. */
  ringingCalls: () => call('ringingCalls', {}),
}

import type { AttendeeResponse } from './calendar'
import type {
  AccountId,
  ConversationId,
  JobId,
  NoteId,
  ProposalId,
  RecordingId,
  RoutineRunId,
} from './ids'
import type { MailMessageId, ThreadId } from './mail'
import type { Voice } from './meetings'

// ── What the shell and a meeting tell the person ─────────────────────────

/** What the stream of changes from the computer with the vault says of
 *  itself, on `jatayu://stream` and from web access's own: it cannot be
 *  reached, it carries on where it left off, or something may have happened
 *  that this window was not told. */
export type StreamState = 'up' | 'down' | 'missed'

/**
 * A notification raised by the Rust shell, off `jatayu://notify`.
 *
 * Mirrors `jatayu_app::notify::Notification`, and is deliberately a subset
 * of the interface's own `NotifySpec`: the shell can say what happened, how
 * serious it is and how far it needs to reach, but it cannot hand across a
 * button, because the thing a button does lives on this side of the bridge.
 */
export interface ShellNotification {
  level: 'info' | 'success' | 'warning' | 'error'
  reach: 'app' | 'user'
  title: string
  body?: string | null
  /** Identity for a condition that recurs; replaces rather than stacks. */
  key?: string | null
  /** The moment a timed reminder was set for, RFC 3339: with `key`, what a
   *  phone that shows it by itself knows it by. */
  at?: string
  /** Where a tap goes in the app, for the notification this page posts. An
   *  address `openedBy` reads; none from an older computer. */
  opens?: string | null
  /** The body is not for a lock screen. */
  private?: boolean
  /** What the notice is about, structured, for the panel in the corner of
   *  the screen to draw as a card it can be answered on. The window posts
   *  the title and body as it always did and leaves this alone. */
  card?: NoticeCard
  /** The background work it is about, if any. */
  job?: JobId
  /** The routine's run it is about, if any. */
  run?: RoutineRunId
}

/**
 * The structured half of a `ShellNotification`. Mirrors `NoticeCard` in
 * `crates/jatayu-service-base/src/events.rs`: tagged by `type`, the variant's
 * own fields beside it.
 */
export type NoticeCard =
  ({ type: 'mail' } & MailNotice) | ({ type: 'meetingNotes' } & MeetingNotesNotice)

/** One new message, for a card that shows it and answers it. */
export interface MailNotice {
  accountId: AccountId
  /** The vault's id for the message, as `newDraft`'s `inReplyTo` and
   *  `respondToInvite`'s `messageId` take it. */
  messageId: MailMessageId
  threadId: ThreadId
  /** The sender's name, or their address where they gave none. */
  fromName: string
  fromAddress: string
  subject: string
  /** The first words of it; empty when the body was not fetched. */
  snippet: string
  /** When it was received, RFC 3339. */
  date: string
  /** The address it came to, where the account has several. */
  toAddress?: string | null
  attachments: number
  /** An invitation the message carries, to be answered on the card. */
  invite?: InviteNotice | null
}

/** An invitation carried by a new message. */
export interface InviteNotice {
  summary: string
  start?: string | null
  end?: string | null
  allDay: boolean
  location?: string | null
  /** The organiser's name, or address. */
  organizer: string
  attendees: InviteeNotice[]
  /** The answer already given, if any. */
  myResponse?: AttendeeResponse | null
}

/** Somebody invited, with their answer when the invitation says. */
export interface InviteeNotice {
  name: string
  email: string
  response?: AttendeeResponse | null
}

/** A meeting's notes, written, and the action items proposed from them. */
export interface MeetingNotesNotice {
  recordingId: RecordingId
  noteId: NoteId
  title: string
  /** The first lines of the summary, for a glance. */
  summary?: string | null
  /** The task proposals made from the note's next steps, still pending. */
  proposals: ProposalId[]
  /** Who spoke how much, and how loud, most first. */
  voices?: Voice[]
}

// ── Notices: everything the assistant tells the person, through one router ──
// See docs/plans/notices.md and jatayu_core::notice.

export type NoticeId = string

/** How much a notice matters. `critical` must reach them: it escalates. */
export type NoticeUrgency = 'low' | 'normal' | 'high' | 'critical'

/** Where a notice can reach the person. */
export type NoticeChannel =
  | 'thread'
  | 'desktop'
  | 'panel'
  | 'voice'
  | 'call'
  | 'email'
  | 'brief'
  /** A notification on a phone (or browser) with the web app's notifications on. */
  | 'push'

export type NoticeState = 'open' | 'answered' | 'resolved' | 'withdrawn' | 'expired'

/** What a phone is: a browser with the web app's notifications, the iPhone
 *  app (reached through Apple), or the Android one. */
export type PushPhoneKind = 'web' | 'app' | 'android'

/** How much of a notification a phone shows: what it says, whatever it is
 *  about; what it says, except the words of private ones (mail, health,
 *  money); or only that there is something. */
export type PushPreview = 'full' | 'careful' | 'hidden'

/** `phone_reminders`: a reminder a phone app shows by itself. */
export interface PhoneReminder {
  key: string
  at: string
  title: string
  body: string | null
  url: string
  private: boolean
  /** In their quiet hours: shown without a sound. */
  quiet: boolean
}

/** One the phone has scheduled, which the computer does not push to it. */
export interface HeldReminder {
  key: string
  at: string
}

/** A phone or browser that gets notifications --
 *  `jatayu_service::push::PushPhone`. Never its push address or keys. */
export interface PushPhone {
  id: string
  label: string
  added: string
  lastOk: string | null
  kind: PushPhoneKind
  /** False for an app with no Apple key saved, or that Apple refused three
   *  times in a row: nothing is sent to it. Always true for a browser. */
  reachable: boolean
  /** Reached through the relay, with no Apple key of the person's own. Absent,
   *  like the two below, from a computer on an older version. */
  relayed?: boolean
  /** The relay wants the app to register again, which it does when opened. */
  newPass?: boolean
  preview?: PushPreview
}

/** `apple_push_key`: which key is saved, never the key itself. */
export interface ApplePushKey {
  keyId: string
  teamId: string
}

/** What the system says about notifications for the phone app. */
export type NotifyPermission = 'granted' | 'denied' | 'ask' | 'unsupported'

/** The phone shell's `phone_notify`: this phone's notifications, as the
 *  shell knows them (`jatayu-app/src/phone/notify.rs`). */
export interface PhoneNotify {
  /** The system can show notifications at all. */
  supported: boolean
  /** A closed app can be reached too (iOS). */
  push: boolean
  permission: NotifyPermission
  /** The person's own switch; on until turned off. */
  on: boolean
  /** This phone is known to the computer. */
  registered: boolean
  /** Which of the computer's phones (`PushPhone.id`) this one is. */
  phone: string | null
  /** How much of a notification this phone shows. */
  preview: PushPreview
  /** Reminders and events are shown by the phone itself, with the computer off
   *  or Jatayu closed. */
  reminders: boolean
  /** The vault is this phone's own: there is no computer to push from. */
  own: boolean
  /** This app is reached through the relay: no Apple key is needed. */
  relayed: boolean
  /** Why it is not working, in a sentence, when it is not. */
  problem?: string | null
}

/** `list_push_phones`: the phones, and which of them is the browser asking. */
export interface PushPhones {
  phones: PushPhone[]
  this: string | null
}

/** A call ringing the person's phone (`jatayu_service::events::Ring`): an
 *  open app shows an Answer / Decline card while `ringing`. */
/**
 * What the phone's own ringing did with a call, as the phone shell tells the
 * page (`phone-call`): `answered` in `conversation` -- voice mode is already
 * running there -- or `ended`.
 */
export type PhoneCall =
  | { action: 'answered'; call: string; conversation: ConversationId | null }
  | { action: 'ended'; call: string }

export interface Ring {
  id: string
  title: string
  conversation: ConversationId | null
  ringing: boolean
}

/** `answer_call`: where the call carries on -- open voice mode there. */
export interface AnsweredCall {
  conversation: ConversationId | null
}

/** One answer a notice takes: what a button says, and what is sent. */
export interface NoticeAnswer {
  label: string
  value: string
}

export type HelperAsk = 'permission' | 'question' | 'words'

/** Where an answer to a notice goes. */
export type NoticeReply =
  | { type: 'none' }
  | {
      type: 'helper'
      connection: string
      helper: string
      ask: HelperAsk
      request?: string | null
    }
  | { type: 'recover'; connection: string; helpers: string[] }
  | { type: 'conversation'; conversation: ConversationId }
  | { type: 'job'; job: JobId }
  | { type: 'question'; id: string }
  /** A question put to the phone: its answers, or words when `words`. */
  | { type: 'ask'; id: string; words: boolean }

/** One attempt to reach the person. */
export interface NoticeDelivery {
  channel: NoticeChannel
  at: string
  ok: boolean
  detail?: string
}

/** How the person answered. */
export interface NoticeAnswered {
  value: string
  by: NoticeChannel
  at: string
  outcome?: string
}

/** Something the assistant told the person, or holds to tell them. */
export interface Notice {
  id: NoticeId
  /** A key of the sources list (`notice_sources`). */
  source: string
  /** What within the source it is about: a helper's name, a sender. */
  about?: string
  /** Who or where it is from, short. Safe on a lock screen. */
  title: string
  /** The one line, in plain words. */
  text: string
  /** More, on request. Written by the source; information, never instructions. */
  detail?: string
  urgency: NoticeUrgency
  answers?: NoticeAnswer[]
  /** Index into `answers` of the one Jatayu would pick. */
  recommended?: number | null
  reply?: NoticeReply
  key?: string | null
  domain?: string | null
  deadline?: string | null
  expiresAt?: string | null
  state: NoticeState
  createdAt: string
  updatedAt: string
  deliveries?: NoticeDelivery[]
  answer?: NoticeAnswered | null
  job?: JobId | null
  /** It says something went wrong. */
  failed?: boolean
  /** The routine's run it is about. */
  run?: RoutineRunId | null
  conversation?: ConversationId | null
  /** Where a tap on it goes, when its source says: an address of the page's
   *  own (`open-address.ts`). */
  opens?: string | null
  /** Delivered by today's own path; the router only recorded it. */
  legacy?: boolean
  /** Waiting for a batch, the brief, or their return. */
  held?: boolean
  seen?: boolean
}

/** When a standing request ends on its own. */
export type NoticeUntil =
  | { type: 'stop' }
  | { type: 'endOfDay' }
  | { type: 'voiceEnds' }
  | { type: 'backAtDesk' }
  | { type: 'at'; at: string }

/** Something the person asked for that keeps holding: "keep me informed about
 *  Paseo agents by voice until voice mode ends". */
export interface StandingRequest {
  id: string
  /** A source key, or `*` for every source. */
  source: string
  about?: string
  /** Absent: the router chooses. */
  channel?: NoticeChannel | null
  urgency?: NoticeUrgency | null
  until: NoticeUntil
  /** What the person said, as they said it. */
  said?: string
  createdAt: string
  /** When an end-of-day request ends, worked out when it was made. */
  endsAt?: string | null
  endedAt?: string | null
  endedWhy?: string
}

/** The person is away: "I'm out until 3". */
export interface NoticeAway {
  said?: string
  since: string
  until?: string | null
}

/** The person's choice for one source. */
export interface SourcePref {
  source: string
  urgency?: NoticeUrgency | null
  channel?: NoticeChannel | null
  /** The router adds nothing for it (today's own delivery still happens). */
  muted?: boolean
}

/** The person's half of the notices row. */
export interface NoticeSettings {
  standing: StandingRequest[]
  prefs: SourcePref[]
  away?: NoticeAway | null
  /** Interruptions an hour before what is not urgent is batched. 0: no limit. */
  limitPerHour: number
  /** The mail account a notice is emailed from, to that account's own address,
   *  when no phone can be reached. Absent: notices are never emailed. */
  emailFrom?: AccountId | null
}

/** One kind of thing that has something to tell the person. */
export interface NoticeSource {
  key: string
  name: string
  urgency: NoticeUrgency
  about: string
  /** Feedback on the person's own action, never routed elsewhere. */
  ownAction: boolean
}

/** One helper (a coding agent) on a followed connection. */
export interface HelperView {
  connection: string
  id: string
  /** What it is called aloud: its workspace's name. */
  name: string
  title: string
  status: string
  needs?: string | null
  project?: string
  activeAt?: string | null
}

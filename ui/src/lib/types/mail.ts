import type { AccountId, BlobId, NewsSourceId } from './ids'

// ── Mail ──────────────────────────────────────────────────────────────────
//
// Mailboxes, threads and the messages in them -- storage only, read-only,
// for now. Mirrors `jatayu_core::mail` and `jatayu_core::store::mail`;
// see those for the two-views-of-a-thread design (a thread's own aggregates
// versus its per-mailbox row in `thread_mailboxes`) and for which columns
// stay sealed. `list_mailboxes`, `list_threads` and `get_thread` are the
// only commands that read any of this so far -- the sync engine, the outbox
// and the interface that writes to it all arrive later.

export type MailboxId = string
export type ThreadId = string
export type MailMessageId = string
export type PackId = string

export type MailboxRole =
  'inbox' | 'sent' | 'drafts' | 'archive' | 'trash' | 'spam' | 'all' | 'other'

export interface Mailbox {
  id: MailboxId
  accountId: AccountId
  remoteName: string
  role: MailboxRole
  uidvalidity: number
  uidnext: number
  highestModseq: number
  /**
   * Set only on the mock's "Starred" and "Snoozed" views, which are not
   * folders on any server, and on the "All accounts" rows `mail.ts`'s
   * `unifiedMailboxes` builds, which gather one role across every account.
   * Never sent by the backend, so a real folder that happens to be called
   * "Snoozed" -- Spark makes one -- stays a folder.
   */
  pseudo?: 'starred' | 'snoozed' | 'unified'
}

/** A closed, small set -- see `crate::mail::Category` for why a user-named
 * category (phase 7) cannot be one of these without leaking its name. */
export type MailCategory =
  'priority' | 'important' | 'other' | 'newsletter' | 'promotion' | 'notification'

/** One reply `suggest_replies` offers under an open thread -- `label` for
 *  the chip, the body in both forms. */
export interface ReplySuggestion {
  label: string
  bodyText: string
  bodyHtml: string
}

export interface ReplySuggestions {
  suggestions: ReplySuggestion[]
}

/** What `needs_reply` answers: whether the thread's newest message waits on
 *  the person's reply, so replies are worth writing for it. */
export interface NeedsReply {
  needed: boolean
}

/** What `draft_with_ai` and `improve_writing` answer. */
export interface WrittenText {
  bodyText: string
  bodyHtml: string
  /** A subject for the message, written only when `draft_with_ai` started a
   *  new message (never a reply, never `improve_writing`): the compose sheet
   *  fills its subject with it only if that is still empty. Absent otherwise. */
  subject?: string
}

/** What `improve_writing` is asked to do. */
export type ImproveMode = 'polish' | 'shorter' | 'longer' | 'friendlier' | 'formal' | 'fix'

/** A draft queued to send at a later moment -- `scheduled_sends`. */
export interface ScheduledSend {
  draft: Draft
  sendAt: string
}

/** A message in the Outbox: asked to be sent, not gone, because the server
 *  would not take it. `draft.sendError` says why. */
export interface OutboxItem {
  draft: Draft
  /** When it is tried again; absent once it has failed for good and is back
   *  to being written, waiting for the person. */
  nextAttempt?: string | null
  /** Failed attempts so far, for one still being retried. */
  attempts: number
  /** Past due and never tried: say "Waiting to send", not an error. */
  waiting?: boolean
}

export interface MailAddress {
  name: string
  email: string
}

export interface MessageFlags {
  seen: boolean
  answered: boolean
  flagged: boolean
  draft: boolean
  deleted: boolean
}

export interface GmailMeta {
  threadId?: string | null
  messageId?: string | null
}

/** Where one message's raw bytes live in the pack store. */
export interface PackRef {
  account: string
  pack: PackId
  offset: number
  len: number
}

/**
 * A calendar invitation carried by one message -- a `text/calendar` part
 * parsed at sync. TODO(i): mirrors the contract calendar-invitations-in-mail
 * agent is landing (`docs/plans/mail.md` phase 6, "Invitations in mail");
 * `respond_to_invite` is this build's own stand-in for the command that
 * sends the iMIP reply -- see `mail-api.ts`.
 */
export interface MailInvite {
  uid: string
  method: 'request' | 'cancel' | 'reply' | 'counter'
  summary: string
  start: string
  end: string
  allDay: boolean
  location?: string | null
  organizer: MailAddress
  attendees: {
    address: MailAddress
    response: 'accepted' | 'tentative' | 'declined' | 'needsAction'
  }[]
  /** This vault's own reply, once one has been sent. */
  myResponse?: 'accepted' | 'tentative' | 'declined' | 'needsAction' | null
  recurrence?: string | null
}

/**
 * The invitation a thread is about: the newest message in it carrying a
 * request or a cancellation. Mirrors `jatayu_core::mail::ThreadInvite`.
 */
export interface ThreadInvite {
  /** The message carrying the invitation. */
  message: MailMessageId
  /** A request or a cancellation, never a reply or a counter. */
  method: 'request' | 'cancel'
  start: string
  end: string
  allDay: boolean
  /** This vault's own reply, when one has been sent. */
  myResponse?: 'accepted' | 'tentative' | 'declined' | 'needsAction' | null
}

export interface MailMessage {
  id: MailMessageId
  accountId: AccountId
  threadId: ThreadId
  messageIdHeader: string
  date: string
  from: MailAddress
  to: MailAddress[]
  cc: MailAddress[]
  bcc: MailAddress[]
  replyTo: MailAddress[]
  subject: string
  snippet: string
  flags: MessageFlags
  labels: string[]
  hasAttachments: boolean
  size: number
  category?: MailCategory | null
  pack: PackRef
  gmail?: GmailMeta | null
  /** TODO(i): see [[MailInvite]]. `undefined`/`null` for every message that
   *  is not an invitation. */
  invite?: MailInvite | null
  /** What the message's `List-Unsubscribe` header offered -- see
   *  [[ListUnsubscribe]]. Absent when it carried none, or arrived before
   *  headers were kept (ask `unsubscribe_offer` rather than read this). */
  unsubscribe?: ListUnsubscribe | null
  /** Whether the message's own mail server said it passed authentication
   *  (DMARC, DKIM or SPF); absent when it said nothing. Only `false` stops
   *  its pictures loading by themselves. */
  authenticated?: boolean | null
}

/**
 * What a message's `List-Unsubscribe` header offered, as
 * `jatayu_core::mail::ListUnsubscribe` keeps it: the header's links in the
 * sender's order, whether RFC 8058's one-click POST was offered, and when
 * this person last asked to be taken off the list from this message.
 */
export interface ListUnsubscribe {
  links?: string[]
  oneClick?: boolean
  askedAt?: string | null
}

/** Which way out a sender offers first: an RFC 8058 POST, an email to the
 *  list, or a page to finish in the browser. */
export type UnsubscribeVia = 'oneClick' | 'mail' | 'web'

/** What `unsubscribe_offer` says unsubscribing from a conversation's sender
 *  would do, before anybody is asked. `to` is where it goes: the host a POST
 *  or page is on, or the address an email goes to. */
export interface UnsubscribeOffer {
  message: MailMessageId
  account: AccountId
  email: string
  name: string
  via: UnsubscribeVia
  to: string
  askedAt?: string | null
}

/** How unsubscribing from one sender went (`unsubscribe`,
 *  `unsubscribe_news_sources`). `done` means the sender has been asked; a
 *  `url` is a page left for the person to open, with `via: 'web'` (or after
 *  a refused one-click POST); no `via` means their mail named no way out. */
export interface UnsubscribeOutcome {
  account: AccountId
  email: string
  name: string
  via?: UnsubscribeVia | null
  done: boolean
  /**
   * The sender is left by an email from your address, and in a press over
   * several senders none was sent: it waits for a press of its own. `done`
   * is false. Absent unless true.
   */
  needsConfirmation?: boolean
  url?: string | null
  error?: string | null
}

/** What `mark_not_newsletters` did: newsletters taken out of the Feed, their
 *  messages moved in Mail, and those whose mail stayed because another
 *  newsletter that stays comes from the same address. */
export interface NotNewslettersReport {
  removed: number
  moved: number
  shared: number
}

/** What `delete_stories` and `clear_news_stories` did: how many stories went. */
export interface DeletedStories {
  deleted: number
}

/** One newsletter's sampled issues counted by the category the model put each in. */
export interface CategoryVote {
  category: MailCategory
  count: number
}

/** What `suggest_news_categories` makes of one source from a sample of its
 *  issues: the category most of them were put in, or why there is none. */
export interface NewsCategorySuggestion {
  id: NewsSourceId
  category: MailCategory | null
  sampled: number
  votes: CategoryVote[]
  reason?: string | null
}

/** One sender of one account, as `set_sender_category` takes them. */
export interface SenderRef {
  account: AccountId
  email: string
}

/**
 * One sender's mail in one account, as `sender_mail` finds it for "Remove all
 * from …": every thread some non-draft message of theirs is in, in every folder
 * except Trash and Spam, split into what would move and what stays.
 */
export interface SenderMail {
  account: AccountId
  /** Lower-cased and trimmed. */
  email: string
  /** Their display name on their newest message that carried one, if any. */
  name?: string | null
  /** Conversations to move to Trash, newest first. */
  threads: ThreadId[]
  /** Conversations left alone: you wrote in them, or starred them. */
  kept: number
  /** All of theirs still in the Inbox, newest first, those included. */
  inbox: ThreadId[]
  /** How unsubscribing from them would go; absent when their mail names no
   *  way out. */
  unsubscribe?: UnsubscribeVia | null
}

/**
 * A thread, exactly as `jatayu_core::mail::Thread` carries it.
 *
 * `snippet`, `starred` and `hasAttachments` are aggregates
 * `jatayu_store_sql::mail::write::recompute_thread` keeps in step with the
 * thread's own messages on every ingest, flag change and removal -- see that
 * function's own docs. They are what let a list row show a preview line, a
 * star and a paperclip without opening the thread first.
 */
export interface Thread {
  id: ThreadId
  accountId: AccountId
  subject: string
  participants: MailAddress[]
  /** The newest message in the thread, or for a row in a list or a search, the
   *  date that list runs by. */
  lastDate: string
  messageCount: number
  unreadCount: number
  category?: MailCategory | null
  snoozedUntil?: string | null
  /** The newest message's own snippet. */
  snippet: string
  /** True when any message in the thread is flagged. */
  starred: boolean
  /** True when any message in the thread has at least one attachment. */
  hasAttachments: boolean
  /** The invite this thread is about, from the newest message carrying a
   *  request or a cancellation. Absent when it has none. */
  invite?: ThreadInvite | null
  /** Which Mail sorting category a decision model sorted it into, if any. */
  sortedAs?: SortedAs | null
  /** When a decision model was last asked about it -- `SortMark`. */
  aiSorted?: SortMark | null
  /** Somebody waiting on the person, or the person waiting on somebody --
   *  `jatayu_core::mail::FollowUp`. Absent for a thread that is neither. */
  followUp?: FollowUp | null
  /** When the follow-up pass last asked about it. */
  followUpAsked?: FollowUpMark | null
  /** When the deadline pass last asked whether it wants something done by a date. */
  deadlineAsked?: FollowUpMark | null
}

/** `jatayu_core::mail::FollowUpKind`: `reply`, somebody is waiting on your
 *  answer; `nudge`, you are waiting on theirs. */
export type FollowUpKind = 'reply' | 'nudge'

/** `jatayu_core::mail::FollowUp`. */
export interface FollowUp {
  kind: FollowUpKind
  /** The message it was decided about: theirs for `reply`, yours for `nudge`. */
  message: MailMessageId
  /** When that message was sent -- how long it has been waiting. */
  since: string
}

/** `jatayu_core::mail::FollowUpMark`. */
export interface FollowUpMark {
  message: MailMessageId
  messageCount: number
  at: string
}

/** `mail_follow_ups`: threads waiting, for the top of the Inbox. */
export interface FollowUpList {
  /** Each with `followUp` set: `reply` ones first, newest first. */
  threads: Thread[]
}

/** `mail_invites`: unanswered invitations in the Inbox. */
export interface InviteList {
  /** Each with `invite` set: newest first. */
  threads: Thread[]
}

/** `jatayu_core::mail::SortMark`. */
export interface SortMark {
  messageCount: number
  at: string
}

/** Who settled which of the person's categories a thread is in. */
export type SortedBy = 'model' | 'rules' | 'person'

/** `jatayu_core::mail::SortedAs`. */
export interface SortedAs {
  /** A `SortCategory.id`. One no longer in the list names nothing. */
  category: string
  /** The message it was decided for -- the thread's newest at the time. */
  message: MailMessageId
  /** Who settled it. */
  by: SortedBy
  /** How sure the model was, when it said. */
  probability?: number | null
}

/** Whether mail in a category is announced: as the account is set, always
 *  unless the account turns notifications off, or never. */
export type CategoryNotify = 'account' | 'always' | 'never'

/** What a category does when mail is filed into it or grows old in it --
 *  `jatayu_core::mail::CategorySettings`. */
export interface CategorySettings {
  /** Shown as a tab; `null` when it is the fallback for its kind. */
  tab?: boolean | null
  /** Mail filed here is archived as soon as it is filed. */
  skipInbox?: boolean
  /** Whether mail in this category is announced. */
  notify?: CategoryNotify
  /** `null`: on except for categories that work like Notification. */
  screenNewSenders?: boolean | null
  /** Inbox threads older than this are archived, 1..=3650 days. */
  archiveAfterDays?: number | null
  /** Threads older than this are moved to Trash, 1..=3650 days. */
  trashAfterDays?: number | null
  /** In the Inbox, keep only the newest N from each sender, 1..=50. */
  keepNewest?: number | null
}

/** One of the categories mail is sorted into -- `jatayu_core::mail::SortCategory`. */
export interface SortCategory {
  /** Stable across renames. */
  id: string
  /** The option's name, as the model sees it. */
  name: string
  /** What belongs here and what does not; the model sees it too. */
  description: string
  /** The inbox tab mail sorted here files under. */
  treatAs: MailCategory
  /** What the category does when mail is filed into it or grows old. */
  settings?: CategorySettings
}

/** Settings → Mail -- `jatayu_core::mail::MailSorting`. */
export interface MailSorting {
  categories: SortCategory[]
  /** How many days back mail is sorted without being asked. */
  windowDays: number
  /** Follow-ups at the top of the Inbox. Absent from a record saved before
   *  they existed; the backend reads that as the defaults. */
  followUp?: FollowUpSettings
  /** How invitations are treated in the Inbox. */
  invites?: InviteSettings
  /** Starting categories already offered, so a deleted one is not put back. */
  offered?: string[]
}

/** `jatayu_core::mail::InviteSettings`. */
export interface InviteSettings {
  /** Archive an invite once the person has answered it here. On by default. */
  archiveAnswered: boolean
}

/** Settings → Mail, "Follow-ups" -- `jatayu_core::mail::FollowUpSettings`. */
export interface FollowUpSettings {
  on: boolean
  /** How many days back threads are looked at (2-60, 14 to start). */
  windowDays: number
  /** How long your own message waits for an answer before it is offered as a
   *  nudge (at least 1, under `windowDays`; 3 to start). */
  nudgeAfterDays: number
  /** Make mail asking for something by a date that cannot move into a
   *  time-sensitive task. On to start. */
  deadlines?: boolean
}

/** Settings → Mail writing -- `jatayu_core::mail::MailWriting`. */
export interface MailWriting {
  /** How they want to sound, in their own words. */
  instructions: string
  /** Whether writing help is given the next four weeks of calendar. */
  useCalendar: boolean
  /** Whether it is given the few of their notes and tasks a message is about.
   *  Absent until they choose: then only a model on this computer is. */
  useNotes?: boolean | null
  /** Whether writing help learns from the replies they send. On unless
   *  switched off; absent reads as on. */
  learn?: boolean
  /** What every message is checked for when Send is pressed. Absent when
   *  empty. At most 12, each one line under 200 characters. */
  sendChecks?: SendCheck[]
}

/** One check before sending -- `jatayu_core::mail::SendCheck`. */
export interface SendCheck {
  /** What the message should be: "The tone is friendly". */
  text: string
  /** Off keeps it in the list without running it. Absent reads as on. */
  on?: boolean
}

/** Which model ran the checks before sending. */
export type CheckModel = 'decision' | 'small'

/** One check before sending, as it came back --
 *  `jatayu_service::mailcheck::DraftCheckResult`. */
export interface DraftCheckResult {
  check: string
  passed: boolean
  /** What to change, when the model said (the Small model does). */
  note?: string | null
}

/** What `checkDraft` answers -- `jatayu_service::mailcheck::DraftCheckReport`.
 *  Empty `results` and no `skipped`: nothing to check, send at once. */
export interface DraftCheckReport {
  /** One per check switched on, in Settings' order. */
  results: DraftCheckResult[]
  /** Why the checks did not run this time (the model failing or slow), as a
   *  sentence. Warn with it before sending, and still let the message go. */
  skipped?: string | null
  /** Why the checks cannot run at all as things are set up (writing help off
   *  for the account, no model switched on), naming the fix. Not a reason to
   *  stop every message: send at once and say this alongside. */
  off?: string | null
  model?: CheckModel | null
}

/** What writing help has learned from the replies they sent --
 *  `jatayu_service::mailvoicelearn::VoiceLearningView`. */
export interface VoiceLearningView {
  /** One rule a line. Empty until the first pass, or once forgotten. */
  notes: string
  /** When the notes were last written, by a pass or by them. */
  learnedAt: string | null
  /** How many of their replies it has learned from, all told. */
  repliesRead: number
  /** They edited the notes since the last pass. */
  edited: boolean
}

/** An asked-for sort of older mail, while it runs. */
export interface OlderSortView {
  accountId: AccountId
  /** How far back; `null` is everything. */
  since: string | null
  again: boolean
  asked: number
  started: string
}

/** Which model answers the follow-up questions: the decision model when one
 *  is switched on, otherwise the Small model. */
export type FollowUpModel = 'decision' | 'small'

/** How far one account's follow-ups got this session --
 *  `jatayu_service::mailfollowup::FollowUpAccountStatus`. */
export interface FollowUpAccountStatus {
  accountId: AccountId
  /** Why this account is not looked at -- its sorting switch is off, or the
   *  assistant has not been told it may reach its mail -- as a sentence
   *  naming the fix. `null` when it is looked at. */
  blocked: string | null
  /** When it was last looked at, this session. */
  lookedAt: string | null
  /** When it was last read all the way back to the window. */
  fullLookAt: string | null
  /** This session: threads the model was asked about. */
  asked: number
  /** This session: of those, how many came back waiting on somebody. */
  found: number
  /** This session: threads set aside by the rules alone, without asking --
   *  newsletters, notifications, mail not addressed to you by name. */
  marked: number
  /** On the last look: Inbox threads left until sorting has seen them. */
  waitingForSorting: number
  /** On the last look: threads that needed a question but were left for a
   *  later look -- the account's share of the look, or the minute's budget
   *  of requests, was spent. */
  waitingForTurn: number
  /** What went wrong on the last look, if it failed. */
  error: string | null
}

/** Whether follow-ups can run, on what, and how far each account got --
 *  `jatayu_service::mailfollowup::FollowUpStatus`. Session state for the
 *  counts: a restart starts them afresh. */
export interface FollowUpStatus {
  /** `null` when no model can be asked; see `blocked`. */
  model: FollowUpModel | null
  /** Why no account is looked at at all -- follow-ups off, no model to ask,
   *  a decision model that cannot answer yet -- as a sentence naming the
   *  fix. `null` when they run. */
  blocked: string | null
  /** Every mail account, in the order `accounts()` lists them. */
  accounts: FollowUpAccountStatus[]
}

/** What every mail sorting command answers. */
export interface MailSortingView {
  sorting: MailSorting
  /** `model at address`, or `null` when no decision model is switched on. */
  decisionModel: string | null
  older: OlderSortView[]
  followUps: FollowUpStatus
}

/** Every field ANDed; `null`/absent means "do not filter on this." */
export interface ThreadFilter {
  unread?: boolean | null
  category?: MailCategory | null
  snoozed?: boolean | null
  /** Only threads whose newest message, wherever it is filed, is before
   *  this ISO instant. */
  lastBefore?: string | null
  /** Only threads with a starred message, or with none. */
  starred?: boolean | null
  /** Only threads with an attachment, or with none. */
  hasAttachments?: boolean | null
  /** Only threads in one of the person's own categories. */
  sort?: SortFilter | null
}

/** Which of the person's categories a list is filtered to, and whether a
 *  thread with no sorted category of its own falls in it by kind. */
export interface SortFilter {
  category: string
  orKind?: MailCategory | null
}

/** `sort_counts`: how many of one mailbox's threads are in a category of
 *  the person's own list -- `CategoryTabCount` in Rust. */
export interface CategoryTabCount {
  category: string
  threads: number
  unread: number
}

/** `preview_category`: what one category's settings would do now. */
export interface PreviewCounts {
  archive: number
  trash: number
  keepNewest: number
  /** More than one pass moves in some account: the tidy pass works through
   *  it a few hundred an hour. */
  spread: boolean
}

/** One logged tidy pass run -- `jatayu_core::mail::TidyRun` as `tidy_runs`
 *  answers it. */
export interface TidyRunView {
  id: string
  at: string
  account: AccountId
  category?: string | null
  categoryName?: string | null
  action: 'archive' | 'trash'
  count: number
  undone: boolean
}

/** `category_counts`: how many of one mailbox's threads carry `category`
 *  (`null` for the uncategorised), and how many of those are unread there.
 *  A snoozed thread is counted nowhere, as its list leaves it out. */
export interface CategoryCount {
  category: MailCategory | null
  threads: number
  unread: number
}

/** One badge `mail_unread_badges` is asked for: the unread total of
 *  `mailboxes`' threads that are not snoozed (`snoozed: false`), or only of
 *  the snoozed ones (`snoozed: true`). `key` comes back unchanged. */
export interface UnreadTarget {
  key: string
  mailboxes: MailboxId[]
  snoozed: boolean
}

/** What one `UnreadTarget` counts: the sum of `unreadCount` over the newest
 *  200 threads each member mailbox lists (filtered by `snoozed` as
 *  `list_threads` filters), a thread listed by two members counted once. */
export interface UnreadBadge {
  key: string
  unread: number
}

/** One keyset-paged page of threads. `nextCursor` is opaque: hand it back as
 * `cursor` for the next page, and never inspect it. */
export interface ThreadPage {
  threads: Thread[]
  nextCursor?: string | null
}

/** `search_mail`'s answer: the same `Thread` shape `list_threads` and
 *  `get_thread` use, one row per matching thread (first hit only, in the
 *  index's own ranked order). `next` is opaque, like `ThreadPage.nextCursor`
 *  -- hand it back as `cursor` for the next page. */
export interface SearchMailResult {
  threads: Thread[]
  /** Where each of `threads` is filed, by role. Trash and Spam are only
   *  searched when the query asks with `in:`. */
  places: Record<ThreadId, MailboxRole[]>
  next?: string | null
}

/**
 * One part of a message, named the way `mailview::part`'s `find_part`
 * addresses it -- `contentId` when the part has one, `index` otherwise.
 * Exactly the identifier `partUrl(messageId, identifier)` wants.
 */
export interface MailAttachment {
  index: number
  filename?: string | null
  mimeType: string
  size: number
  contentId?: string | null
  /** Has a `Content-ID`, as a part meant for the body does. A part the body
   *  really draws is not listed at all -- see `domains::mail::is_attachment`. */
  inline: boolean
  /** `false` when this part is over the account's attachment cap and has not
   *  been fetched yet -- what `fetchAttachment` turns `true`. */
  available: boolean
  /** How the part can be looked at without saving it -- see
   *  `mailpreview::kind_of`. Absent for one that can only be saved. */
  preview?: AttachmentPreviewKind | null
  /** For a film or a recording, the type its bytes are played as -- see
   *  `mailpreview::media_type`. */
  previewType?: string | null
}

/** `image`, `video`, `audio` and `pdf` are drawn by the window from the
 *  part's own bytes; a `page` is drawn by `previewAttachment` into a
 *  sandboxed frame -- a web page, Markdown, a CSV, a forwarded message,
 *  text or an SVG. */
export type AttachmentPreviewKind = 'image' | 'video' | 'audio' | 'pdf' | 'page'

/** `preview_attachment`'s answer: a complete document under the same CSP a
 *  rendered message carries. */
export interface AttachmentPreview {
  html: string
}

/** One message, plus the attachments its body names -- metadata only, never
 *  bytes. */
export type MailMessageDetail = MailMessage & { attachments: MailAttachment[] }

/** One of a thread's own recent ops, for the "recent actions" line under the
 *  subject -- "archived by the assistant", "moved by an MCP client",
 *  "Couldn't archive: {error}". */
export interface RecentAction {
  kind: OpKind
  origin: MailOrigin
  at: string
  state: OpState
}

/** A thread and every message in it -- what opening one reads. Bodies'
 *  *text* is not included; each message's `attachments` and the thread's own
 *  `recentActions` are. */
export interface ThreadDetail {
  thread: Thread
  /** Every message but drafts, which are in `drafts`. */
  messages: MailMessageDetail[]
  recentActions: RecentAction[]
  drafts: ThreadDraft[]
  /** Replies to this thread queued or sent from here whose sent copy has not
   *  been stored yet, oldest first -- drawn as the messages they will be. */
  sending?: Draft[]
}

/** A draft in a thread, drawn as one card rather than as mail: the draft this
 *  app keeps, its copies on the server (each autosave uploads one, another
 *  device saves its own), or both. */
export interface ThreadDraft {
  /** What Edit opens, when this app has the draft. `null` for one another
   *  device saved, or old copies nothing here claims. */
  draft: Draft | null
  /** Its copies on the server, oldest first. Deleting the draft takes all of
   *  them away; with no `draft`, the newest not `deleted` is what is shown. */
  copies: MailMessageDetail[]
  /** Which of `copies` is `draft`'s own last upload; the rest, with a
   *  `draft`, are older copies autosave left behind. */
  ownCopy: MailMessageId | null
}

/** `summarize_thread`'s answer. `summary` is empty when there was nothing
 *  worth saying, or when the thread had no text to read at all. */
export interface ThreadSummary {
  summary: string
}

/** `recategorize_mail`'s answer: how many messages' category actually
 *  changed. */
export interface RecategorizeResult {
  changed: number
}

/** The standing, per-sender/per-domain allow-list a remote image is checked
 * against -- mirrors `jatayu_core::mail::RemoteImageSettings`. The
 * per-message one-off grant `allowRemoteImages` can also express is
 * deliberately not part of this: it lives in memory on the side that holds
 * the vault, for the one session that granted it, and this record never
 * carries it. */
export interface RemoteImageSettings {
  senders: string[]
  domains: string[]
  /** Whether pictures from established companies load without asking. */
  automatic: boolean
}

/** What `listRemoteImageAllowances` answers: the standing list, the person's
 * switch, and the companies a model recognised for them (registered domains,
 * sorted), each of which they can take back. Mirrors
 * `jatayu_service::mail::view::RemoteImageAllowances`. */
export interface RemoteImageAllowances extends RemoteImageSettings {
  companies: string[]
}

/** `vouchForSender`'s answer: whether the message's pictures may load now. */
export interface Vouched {
  allowed: boolean
}

/** Which part of the sync an account's task is doing right now. Mirrors
 * `jatayu_service::mailsync::status::Phase`. */
// No `attachments` phase: extracting them is folded into the bodies pass
// rather than walking the mailbox again, so `Phase` in `mailsync/status.rs`
// has nothing beyond `bodies` to report and this union must not offer a
// value that can never arrive.
export type MailSyncPhase = 'idle' | 'connecting' | 'headers' | 'bodies' | 'idling'

/** One account's sync progress, as `sync_status` reports it. `total` is `0`
 * when it is not yet known, which reads as "in progress, indeterminate"
 * rather than "nothing to do". */
export interface MailSyncProgress {
  accountId: AccountId
  phase: MailSyncPhase
  done: number
  total: number
  lastError?: string | null
  /** When the account's last complete pass finished, this session -- absent
   *  until one has. */
  lastSyncedAt?: string
}

/**
 * What `inbox_senders` counts. Every filter is optional and they all apply
 * together; `category` and `sortedAs` pick conversations, so a sender who
 * sends several kinds of mail is counted -- and cleared out -- only for the
 * kind asked for. `query` picks senders, by every word being in their name
 * or address (`senderMatches`), before `limit` cuts the list.
 */
export interface InboxSendersArgs {
  /** Days back, 1..365; `null` for everything still in the Inbox. */
  days: number | null
  /** `null` or absent for every mail account. */
  accounts?: AccountId[] | null
  /** 20 when absent; at most 20,000 -- as many as one Inbox can hold. */
  limit?: number | null
  /** Only conversations in this inbox tab. */
  category?: MailCategory | null
  /** Only conversations a decision model sorted into this one of your own
   *  categories, by its `SortCategory.id`. */
  sortedAs?: string | null
  query?: string | null
  /** Only conversations with nothing newer than this many days, 1..3650 --
   *  every message in them, however recent its first. With `days` too, the
   *  window runs from `days` ago to this, so `days` must be the larger. */
  olderThanDays?: number | null
  /** Wait for every sender's whole history to be counted, which reads every
   *  message there is. Without, rows have `history` only when it was counted
   *  in the last few minutes. */
  history?: boolean | null
}

/** One sender's mail in every folder, over all time and every account. */
export interface SenderHistory {
  received: number
  read: number
  /** You wrote in a conversation they did. */
  answered: boolean
  /** Their first message, as an ISO instant. */
  first: string
  inSpam: boolean
  unsubscribedAt?: string | null
}

/** What gives a sender away as spam, heaviest first. */
export type SpamSign =
  | 'ignoredUnsubscribe'
  | 'inSpam'
  | 'notVerified'
  | 'borrowedName'
  | 'unusualDomain'
  | 'neverRead'
  | 'generatedAddress'

/**
 * One sender `inbox_senders` ranks for Quick cleanup: who sent the most
 * messages in the window that are still sitting in the Inbox (not snoozed),
 * your own addresses left out. `threads` is exactly the Inbox conversations
 * those messages are in -- of the kind asked for, when one was -- newest
 * first: what archiving or trashing "everything from them" acts on.
 */
export interface InboxSender {
  email: string
  name: string
  messages: number
  unread: number
  threads: ThreadId[]
  accounts: AccountId[]
  /** The newest of those messages, as an ISO instant. */
  latest: string
  /** The oldest of them. */
  oldest: string
  /** How much space they take. */
  bytes: number
  /** The newest message's id. */
  newest: MailMessageId
  /** How unsubscribing from them would go; absent when their mail names no
   *  way out. */
  unsubscribe?: UnsubscribeVia | null
  /** When you last asked them to take you off their list. */
  unsubscribedAt?: string | null
  /** Their organisation's domain, when everybody at it can be blocked: not a
   *  public mail provider, and not yours. */
  domain?: string | null
  /** You have written to somebody at `domain`, or keep them in Contacts. */
  domainKnown: boolean
  /** At a domain mail rarely comes from (`.top`, `.click`). */
  unusualDomain: boolean
  /** You have written to them, or keep them in Contacts. */
  answered: boolean
  /** They wrote again days after being asked to stop. */
  ignoredUnsubscribe: boolean
  /** Blocked, by address or by domain. */
  blocked: boolean
  /** Absent until it has been counted: see `InboxSendersArgs.history`. */
  history?: SenderHistory | null
  spamSigns?: SpamSign[]
  /** Never before `history` is known. */
  likelySpam: boolean
}

/** What `undo_moves` did with each conversation. */
export interface UndoneMoves {
  /** Back where it was: the server never heard of the move. */
  undone: ThreadId[]
  /** Already moved, so it has to be moved back. */
  late: ThreadId[]
}

/** `block_senders` and `unblock_senders`: addresses, and whole domains. */
export interface BlockSendersArgs {
  addresses: string[]
  domains: string[]
  /** Marked as spam: their mail goes to Spam rather than Trash. */
  spam?: boolean
}

// ── Drafts and the outbox (phase 3) ─────────────────────────────────────
//
// Mirrors `jatayu_core::mail`'s `Draft`, `Op` and the small enums either
// carries. Who asked for an `Op` -- a person, the assistant in a named
// conversation, a routine run, or an MCP client -- is `MailOrigin`, prefixed
// the way `MailAddress` and `MailCategory` are to keep the word "origin"
// unambiguous next to every other domain's own use of it.

export type DraftId = string
export type OpId = string

export type MailOrigin =
  | { type: 'person' }
  | { type: 'assistant'; conversation: string }
  | { type: 'routine'; run: string }
  | { type: 'mcp'; client: string }
  | { type: 'rule'; rule: string }

/** Where a [[Draft]] is in its life. `queued` carries the [[Op]] sending it,
 * so the compose window can show "sending…" and still be the same record if
 * the send fails and reverts to `editing`. */
export type DraftState =
  { type: 'editing' } | { type: 'queued'; op: OpId } | { type: 'sent' } | { type: 'discarded' }

/** One attachment on a [[Draft]] -- a blob already uploaded through the same
 *  path notes and journal entries use (`api.putBlob`), plus what a compose
 *  window needs to draw a chip for it before it has been sent. */
export interface DraftAttachment {
  blob: BlobId
  filename: string
  mimeType: string
}

export interface Draft {
  id: DraftId
  accountId: AccountId
  /** Which of the account's identities this is sent as -- an address. */
  identity: string
  inReplyTo?: MailMessageId | null
  to: MailAddress[]
  cc: MailAddress[]
  bcc: MailAddress[]
  subject: string
  bodyHtml: string
  attachments: DraftAttachment[]
  origin: MailOrigin
  state: DraftState
  createdAt: string
  updatedAt: string
  /**
   * Who last changed `to`, `cc` or `bcc` without the person seeing it
   * through compose -- set by the assistant's or MCP's own `update_draft`,
   * cleared the moment the person saves from compose. `null` (or absent)
   * means the person's own recipients, unchanged since they last looked.
   */
  recipientsChangedBy?: MailOrigin | null
  /** Why the last attempt to send this did not go out: set when a send failed
   *  for good and it came back to being written, and while a queued one is
   *  being tried again. Cleared when it is queued again or sent. */
  sendError?: string | null
  /** The message whose list this asks to be taken off -- set on the email an
   *  unsubscribe queues. */
  unsubscribes?: MailMessageId | null
}

/** What an [[Op]] asks the account task to do. */
export type OpKind =
  | { type: 'markRead' }
  | { type: 'markUnread' }
  | { type: 'star' }
  | { type: 'unstar' }
  | { type: 'archive' }
  | { type: 'trash' }
  | { type: 'move'; to: MailboxId }
  | { type: 'label'; label: string }
  | { type: 'unlabel'; label: string }
  | { type: 'snooze'; until: string }
  | { type: 'send' }
  | { type: 'appendDraft' }
  | { type: 'deleteForever'; from: MailboxId; messages: MailMessageId[] }

export type OpTarget =
  | { type: 'thread'; id: ThreadId }
  | { type: 'message'; id: MailMessageId }
  | { type: 'draft'; id: DraftId }

export type OpState =
  | { type: 'pending' }
  | { type: 'inFlight' }
  | { type: 'done' }
  | { type: 'failed'; permanent: boolean; message: string }
  | { type: 'cancelled' }

/** One entry in the outbox: the local write already happened; this is what
 * still has to reach the server. See `crate::mail::outbox` for the state
 * machine and `crates/jatayu-mail/src/outbox.rs` for what runs it. */
export interface Op {
  id: OpId
  accountId: AccountId
  kind: OpKind
  target: OpTarget
  notBefore: string
  attempts: number
  lastError?: string | null
  state: OpState
  origin: MailOrigin
  createdAt: string
  updatedAt: string
}

/** `mail_actions_by_origin`'s own `kind` argument and each row's own `kind`
 *  field: which sort of non-person caller this is about. Never `'person'` --
 *  see `AgentOriginKind` in the Rust command. */
export type MailAgentOriginKind = 'mcp' | 'assistant' | 'routine'

/** One [[Op]] `mail_actions_by_origin` found for one kind of caller,
 *  resolved into what a person recognises -- an account's address, a
 *  thread's subject -- rather than the bare ids [[Op]] itself carries. At
 *  most one of `client`, `conversation` or `run` is set, matching which
 *  `kind` this row is. */
export interface MailActionByOrigin {
  opId: OpId
  kind: MailAgentOriginKind
  state: string
  at: string
  account: string
  threadId?: ThreadId | null
  subject?: string | null
  client?: string | null
  conversation?: string | null
  run?: string | null
  lastError?: string | null
}

// ── The Screener ─────────────────────────────────────────────────────────

/** Why a sender is waiting in the Screener -- `jatayu_core::mail::WaitReason`. */
export type ScreenerWaitReason = 'new' | { faded: FadedStats }

/** `jatayu_core::mail::engagement::FadedStats`: what the weekly look saw. */
export interface FadedStats {
  received: number
  opened: number
  days: number
  spike: boolean
  unopenedIssues: number
}

/** Who a Screener decision is about -- `jatayu_core::mail::SenderKey`. */
export type ScreenerSenderKey =
  { type: 'address'; value: string } | { type: 'organisation'; value: string }

/** `jatayu_core::mail::Verdict`. */
export type ScreenerVerdict =
  | { type: 'allow'; value: { category: string | null } }
  | { type: 'block' }
  | { type: 'keep'; value: { until: string } }

/** One standing decision -- `jatayu_core::mail::ScreenDecision`. */
export interface ScreenDecision {
  key: ScreenerSenderKey
  verdict: ScreenerVerdict
  at: string
}

/** One sender waiting -- `jatayu_core::mail::WaitingSender`. */
export interface WaitingSender {
  account: AccountId
  email: string
  name?: string | null
  reason: ScreenerWaitReason
  since: string
  letThrough: boolean
}

/** `jatayu_core::mail::Screener`, the sealed settings record. */
export interface Screener {
  on: boolean
  letUrgentThrough: boolean
  publicDomainsAdded: string[]
  publicDomainsRemoved: string[]
  decisions: ScreenDecision[]
  waiting: WaitingSender[]
  fadedCheckedAt?: string | null
  since?: string | null
}

/** One held thread as the Screener card shows it. */
export interface ScreenerWaitingThread {
  id: ThreadId
  subject: string
  snippet: string
  date: string
}

/** One waiting sender, as `screener` answers it. */
export interface ScreenerWaiting {
  account: AccountId
  email: string
  name: string | null
  organisation: string | null
  reason: ScreenerWaitReason
  since: string
  letThrough: boolean
  threads: ScreenerWaitingThread[]
  count: number
}

export interface ScreenerPublicDomains {
  /** The built-in list; a provider at every country's domain is `brand.*`. */
  builtIn: string[]
  added: string[]
  removed: string[]
}

/** `screener`: the Screener's settings and the senders waiting in it. */
export interface ScreenerView {
  on: boolean
  letUrgentThrough: boolean
  publicDomains: ScreenerPublicDomains
  waiting: ScreenerWaiting[]
  /** Who is blocked, the latest first. */
  blocked: BlockedSender[]
}

/** One standing block, by address or by domain. */
export interface BlockedSender {
  kind: 'address' | 'domain'
  value: string
  at: string
  /** Their mail goes to Spam rather than Trash. */
  spam: boolean
}

/** `set_screener`: only the fields given change. */
export interface SetScreenerArgs {
  on?: boolean | null
  letUrgentThrough?: boolean | null
  publicDomainsAdded?: string[] | null
  publicDomainsRemoved?: string[] | null
}

/** `screen_sender`'s verdict. */
export type ScreenSenderVerdict = 'allow' | 'allowOrganisation' | 'block' | 'keep'

/** `screen_sender`: the person's decision about one sender. */
export interface ScreenSenderArgs {
  account: AccountId
  email: string
  verdict: ScreenSenderVerdict
  category?: string | null
  removeAll?: boolean | null
  unsubscribe?: boolean | null
}

// ── The mail home ────────────────────────────────────────────────────────

/** `mail_home`: what the reading pane shows when nothing is open. */
export interface MailHome {
  counts: HomeCounts
  days: HomeDay[]
  noisy: NoisySender[]
  tidied: TidySummary
  recommendations: MailRecommendation[]
  /** Unread recent threads worth a look, newest first. Empty when none. */
  worthALook?: MailHomeThread[]
}

/** `jatayu_service::mail::home::HomeCounts`. */
export interface HomeCounts {
  replies: number
  nudges: number
  invites: number
  screener: number
  inboxThreads: number
  inboxUnread: number
}

/** One day of the fortnight's arrivals in the Inbox. */
export interface HomeDay {
  /** `YYYY-MM-DD`, in the person's time zone. */
  date: string
  personal: number
  bulk: number
}

/** One noisy sender this week, by what of theirs is still in the Inbox.
 *  Nobody blocked, just asked to stop, or put away since is among them. */
export interface NoisySender {
  account: AccountId
  email: string
  name: string
  count: number
  opened: number
  unsubscribe?: UnsubscribeVia | null
  /** The conversations counted. */
  threads: ThreadId[]
  /** Asked to stop, and still writing after they had time to. */
  ignoredUnsubscribe?: boolean
}

/** What the tidy pass did today, and the run Undo takes back. */
export interface TidySummary {
  today: number
  lastRun?: string | null
}

/** One suggestion from `mail_home`, mapped to actions by its typed kind. */
export interface MailRecommendation {
  id: string
  kind: MailRecommendationKind
}

/** `jatayu_service::mail::home::MailRecommendationKind`. */
export type MailRecommendationKind =
  | { type: 'archiveOld'; category: string; name: string; count: number; days: number }
  | {
      type: 'archiveAutomatically'
      category: string
      name: string
      byHand: number
      days: number
    }
  | {
      type: 'unsubscribe'
      account: AccountId
      email: string
      name?: string | null
      unopened: number
    }
  | { type: 'clearCodes'; category: string; count: number }
  | { type: 'archiveInvites'; count: number }
  | { type: 'turnOnScreener' }

/** One unread thread in "Worth a look". */
export interface MailHomeThread {
  id: ThreadId
  account: AccountId
  subject: string
  from: MailAddress
  date: string
}

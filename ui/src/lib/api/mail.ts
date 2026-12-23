import type {
  AccountId,
  BlockSendersArgs,
  CategoryTabCount,
  Draft,
  DraftId,
  InboxSendersArgs,
  MailCategory,
  MailHome,
  MailMessageId,
  MailSorting,
  MailWriting,
  MailboxId,
  Op,
  OpId,
  PreviewCounts,
  ScreenSenderArgs,
  ScreenerView,
  SenderRef,
  SetScreenerArgs,
  SortCategory,
  ThreadFilter,
  ThreadId,
  TidyRunView,
  UndoneMoves,
  UnreadTarget,
} from '../types'
import { call } from './transport'

export const mailApi = {
  // ── Mail: mailboxes and threads ───────────────────────────────────────
  //
  // See `mail-api.ts` for the domain-shaped wrapper every Mail component
  // actually calls -- singular thread ids where this is the plural `threads`
  // the real commands take, and a couple of names (`respond_to_invite`,
  // `set_thread_category`, `summarize_thread`) that are not in
  // `surface.json` yet and so are not here either; see that file's own
  // TODOs for the two contracts they belong to.

  mailboxes: (account: AccountId) => call('listMailboxes', { account }),
  threads: (
    mailbox: MailboxId,
    filter?: ThreadFilter,
    cursor?: string | null,
    limit?: number | null,
  ) => call('listThreads', { mailbox, filter, cursor, limit }),
  /** `threads`, across several mailboxes at once -- the "All accounts"
   *  rows' one list -- newest activity first. A thread filed in two of them
   *  can come back on two different pages, so an appending caller dedupes. */
  threadsAcross: (
    mailboxes: MailboxId[],
    filter?: ThreadFilter,
    cursor?: string | null,
    limit?: number | null,
  ) => call('listThreadsAcross', { mailboxes, filter, cursor, limit }),
  threadsListed: (mailboxes: MailboxId[], filter: ThreadFilter, threads: ThreadId[]) =>
    call('threadsListed', { mailboxes, filter, threads }),
  thread: (id: ThreadId) => call('getThread', { id }),
  /** `mailbox`'s threads counted by category -- the inbox tabs' badges. */
  categoryCounts: (mailbox: MailboxId) => call('categoryCounts', { mailbox }),
  /** `mailbox`'s threads counted under the person's own categories. */
  sortCounts: (mailbox: MailboxId): Promise<CategoryTabCount[]> => call('sortCounts', { mailbox }),
  /** Every unread badge the mail sidebar shows, in one call. */
  mailUnreadBadges: (targets: UnreadTarget[]) => call('mailUnreadBadges', { targets }),

  // ── Mail writing: what writing help is told ──────────────────────────

  mailWriting: () => call('mailWriting', {}),
  saveMailWriting: (writing: MailWriting) => call('saveMailWriting', { writing }),
  /** What writing help has learned from the replies they sent. */
  voiceLearning: () => call('voiceLearning', {}),
  /** The notes as the person left them; empty forgets everything learned. */
  saveVoiceLearning: (notes: string) => call('saveVoiceLearning', { notes }),
  /** A learning pass now, on the medium model -- several seconds, and refused,
   *  saying why, when there is nothing it may read. */
  learnFromReplies: () => call('learnFromReplies', {}),

  // ── Follow-ups: the top of the Inbox ─────────────────────────────────

  /** Threads waiting on a reply, and threads to nudge: one account's, or
   *  every mail account's when `account` is omitted. */
  mailFollowUps: (account?: AccountId | null) =>
    call('mailFollowUps', { account: account ?? null }),
  /** Unanswered invitations in the Inbox. */
  mailInvites: (account?: AccountId | null) => call('mailInvites', { account: account ?? null }),
  dismissFollowUp: (id: ThreadId) => call('dismissFollowUp', { id }),

  // ── Mail sorting: the categories a decision model sorts into ─────────

  mailSorting: () => call('mailSorting', {}),
  saveMailSorting: (sorting: MailSorting) => call('saveMailSorting', { sorting }),
  fileThreads: (
    threads: ThreadId[],
    category: string,
    scope: 'thread' | 'sender',
    senders: string[] = [],
  ): Promise<void> => call('fileThreads', { threads, category, scope, senders }),
  tidyRuns: (since?: string | null): Promise<TidyRunView[]> =>
    call('tidyRuns', { since: since ?? null }),
  undoTidy: (run: string): Promise<void> => call('undoTidy', { run }),
  previewCategory: (category: SortCategory): Promise<PreviewCounts> =>
    call('previewCategory', { category }),
  /** Sort older mail too, `days` back (`null`: all of it), in the background.
   *  `again` re-asks about threads already sorted. */
  sortOlderMail: (days: number | null, again: boolean, account?: AccountId | null) =>
    call('sortOlderMail', { account: account ?? null, days, again }),
  stopSortingOlderMail: (account?: AccountId | null) =>
    call('stopSortingOlderMail', { account: account ?? null }),

  // ── The mail home: what the reading pane shows when nothing is open ──
  mailHome: (accounts?: AccountId[] | null): Promise<MailHome> =>
    call('mailHome', { accounts: accounts ?? null }),
  dismissMailRecommendation: (id: string): Promise<void> =>
    call('dismissMailRecommendation', { id }),

  // ── The Screener: new senders waiting for a decision ─────────────────
  screener: (): Promise<ScreenerView> => call('screener', {}),
  screenerCount: (): Promise<number> => call('screenerCount', {}),
  setScreener: (args: SetScreenerArgs): Promise<void> => call('setScreener', args),
  screenSender: (args: ScreenSenderArgs): Promise<void> => call('screenSender', args),
  /** Answers the moves of whatever the Screener was holding from them. */
  blockSenders: (who: BlockSendersArgs, undoSeconds: number | null = null): Promise<Op[]> =>
    call('blockSenders', { ...who, undoSeconds }),
  unblockSenders: ({ addresses, domains }: BlockSendersArgs, undo = false): Promise<void> =>
    call('unblockSenders', { addresses, domains, undo }),
  /** A part left `available: false` on a `MailMessageDetail` -- over the
   *  attachment cap, with no blob yet. */
  fetchAttachment: (messageId: MailMessageId, index: number) =>
    call('fetchAttachment', { messageId, index }),
  /** A part whose `preview` is `page`, drawn as a document for a sandboxed
   *  frame. */
  previewAttachment: (messageId: MailMessageId, index: number) =>
    call('previewAttachment', { messageId, index }),

  // ── Mail: batch thread actions ──────────────────────────────────────
  //
  // Each is one outbox op per thread -- see `docs/plans/mail.md`'s "What an
  // action does" -- and answers with the `Op[]` it enqueued, which the
  // interface does not currently read back (the row already changed
  // optimistically); kept typed rather than `void` because that is what the
  // command answers.

  markRead: (threads: ThreadId[]) => call('markRead', { threads }),
  markUnread: (threads: ThreadId[]) => call('markUnread', { threads }),
  star: (threads: ThreadId[]) => call('star', { threads }),
  unstar: (threads: ThreadId[]) => call('unstar', { threads }),
  /** `undoSeconds`: how long `undoMoves` can take it back exactly. */
  archive: (threads: ThreadId[], undoSeconds: number | null = null) =>
    call('archive', { threads, undoSeconds }),
  trash: (threads: ThreadId[], undoSeconds: number | null = null) =>
    call('trash', { threads, undoSeconds }),
  /** To each account's Spam folder, or Trash where there is none. */
  markSpam: (threads: ThreadId[], undoSeconds: number | null = null) =>
    call('markSpam', { threads, undoSeconds }),
  /** Back to the Inbox, their senders blocked no longer. */
  notSpam: (threads: ThreadId[]) => call('notSpam', { threads }),
  undoMoves: (ops: OpId[]): Promise<UndoneMoves> => call('undoMoves', { ops }),
  /** For good, and only what each thread has in `from` -- Trash or Spam
   *  mailboxes, which the backend checks -- nothing it has anywhere else. */
  deleteForever: (threads: ThreadId[], from: MailboxId[]) =>
    call('deleteForever', { threads, from }),
  /** Every thread in one Trash or Spam, for good. Answers how many. */
  emptyMailbox: (mailbox: MailboxId) => call('emptyMailbox', { mailbox }),
  moveToMailbox: (threads: ThreadId[], to: MailboxId) => call('moveToMailbox', { threads, to }),
  label: (threads: ThreadId[], label: string) => call('label', { threads, label }),
  unlabel: (threads: ThreadId[], label: string) => call('unlabel', { threads, label }),
  /** `until` is an ISO instant -- when the thread reappears. */
  snooze: (threads: ThreadId[], until: string) => call('snooze', { threads, until }),
  /** No outbox op -- see `Vault::release_snooze`'s own docs: snooze never
   *  told the server anything, so there is nothing to tell it is over. */
  unsnooze: (threads: ThreadId[]) => call('unsnooze', { threads }),

  // ── Mail: drafts and sending ────────────────────────────────────────

  /** Mints a blank draft, prefilled for a reply, a reply-all or a forward. */
  newDraft: (opts: {
    account: AccountId
    inReplyTo?: MailMessageId | null
    forwardOf?: MailMessageId | null
    replyAll?: boolean | null
  }) => call('newDraft', opts),
  saveDraft: (draft: Draft) => call('saveDraft', { draft }),
  discardDraft: (id: DraftId) => call('discardDraft', { id }),
  restoreDraft: (id: DraftId) => call('restoreDraft', { id }),
  editThreadDraft: (copies: MailMessageId[]) => call('editThreadDraft', { copies }),
  moveDraft: (draft: Draft, account: AccountId, identity: string) =>
    call('moveDraft', { draft, account, identity }),
  deleteThreadDraft: (draft: DraftId | null, copies: MailMessageId[]) =>
    call('deleteThreadDraft', { draft: draft ?? undefined, copies }),
  /** `delaySeconds` is the undo window (5-30s, clamped by the backend);
   *  `sendAt` queues for a specific, possibly distant, moment instead --
   *  "send later". Passing neither uses the backend's own default window. */
  sendDraft: (id: DraftId, delaySeconds?: number | null, sendAt?: string | null) =>
    call('sendDraft', { id, delaySeconds, sendAt }),
  /** Only valid inside the undo window `sendDraft` opened. */
  undoSend: (draftId: DraftId) => call('undoSend', { draftId }),
  /** Stops retrying a send that failed and is waiting to be tried again. */
  stopSend: (draftId: DraftId) => call('stopSend', { draftId }),
  drafts: (account: AccountId) => call('listDrafts', { account }),

  // ── Mail: sync ───────────────────────────────────────────────────────

  syncStatus: () => call('syncStatus', {}),
  /** Ask an account's task to sync now, out of its ordinary cadence. */
  syncAccount: (id: AccountId) => call('syncAccount', { id }),
  rebuildMailIndex: (id?: AccountId) => call('rebuildMailIndex', { id }),

  // ── Mail: remote images ─────────────────────────────────────────────
  //
  // Name exactly one of `sender`, `domain` or `messageId` -- the last is a
  // one-off grant kept in memory for this session only, the other two join
  // the standing, sealed allow-list. See `mailview.ts` for how a body's own
  // `X-Mail-Images-Hidden` decides whether to offer this at all.

  allowRemoteImages: (opts: {
    sender?: string | null
    domain?: string | null
    messageId?: MailMessageId | null
  }) => call('allowRemoteImages', opts),
  listRemoteImageAllowances: () => call('listRemoteImageAllowances', {}),
  revokeRemoteImageAllowance: (opts: { sender?: string | null; domain?: string | null }) =>
    call('revokeRemoteImageAllowance', opts),
  setAutomaticRemoteImages: (on: boolean) => call('setAutomaticRemoteImages', { on }),
  // Judges the message's sender if nobody has, and says whether its pictures
  // may load now. Asked when a body came with its pictures hidden.
  vouchForSender: (messageId: MailMessageId) => call('vouchForSender', { messageId }),

  // ── Mail: search and address autocomplete ───────────────────────────

  /** Gmail-style operators (`from:`, `is:unread`, …), keyset-paged. */
  searchMail: (
    query: string,
    accountIds?: AccountId[] | null,
    cursor?: string | null,
    limit?: number | null,
  ) => call('searchMail', { query, accountIds, cursor, limit }),
  suggestAddresses: (prefix: string, limit?: number | null) =>
    call('suggestAddresses', { prefix, limit }),

  // ── Mail: Quick cleanup ─────────────────────────────────────────────

  /** Who sent the most of what is still in the Inbox over the last `days`
   *  (1..365, `null` for all of it), most first -- narrowed by account, by
   *  kind of mail and by name, see `InboxSendersArgs`. */
  inboxSenders: (args: InboxSendersArgs) => call('inboxSenders', args),
  /** Every thread from each sender in their account, in every folder but
   *  Trash and Spam: what "Remove all from …" would move and what it keeps. */
  senderMail: (senders: SenderRef[]) => call('senderMail', { senders }),
  /** File every message from these senders under `category`, and keep
   *  their future mail there. Answers how many messages moved. */
  setSenderCategory: (senders: SenderRef[], category: MailCategory) =>
    call('setSenderCategory', { senders, category }),

  // ── Mail: unsubscribing ─────────────────────────────────────────────

  /** What unsubscribing from a conversation's sender would do, or `null`
   *  when its mail names no way out. Asks nobody anything. */
  unsubscribeOffer: (thread: ThreadId) => call('unsubscribeOffer', { thread }),
  /** Ask the senders of these conversations to take you off their lists --
   *  only `senders`' messages when given (one sender however many threads).
   *  One outcome per sender; never throws for one sender's failure. */
  unsubscribe: (threads: ThreadId[], senders: string[] | null = null) =>
    call('unsubscribe', { threads, senders }),
}

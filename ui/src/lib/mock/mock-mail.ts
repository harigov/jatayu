// Seed mail data for the mock backend, and the pure query and mutation
// helpers behind every mail command, answered at the foot of this file.
//
// About sixty threads, across the two accounts `mock-db.ts` already seeds
// (`acct-google`, `acct-fastmail`), spread over every mailbox role a
// provider offers plus two labels and a snoozed handful -- generated from a
// small set of realistic senders and subjects rather than typed out sixty
// times by hand. The volume is the point here, which is the one place in
// the mock data where a generator earns its keep over prose.
//
// Reconciled against the real command surface: every write below takes the
// same `threads: ThreadId[]` a batch op does and answers `Op[]`, matching
// `crates/jatayu-service/src/domains/mail.rs`; `Draft` is the real,
// tagged-union-shaped record from `types.ts`, not the flat stand-in this
// file used to carry. Two contracts nobody has shipped in Rust yet are
// mocked here too, each marked with the same `TODO(i)`/`TODO(p)` this
// build's other stand-ins carry -- see `mail-api.ts`.

import type {
  ThreadDraft,
  AccountId,
  BlockedSender,
  CategoryCount,
  CategoryTabCount,
  CategorySettings,
  PreviewCounts,
  SortCategory,
  TidyRunView,
  UnreadBadge,
  UnreadTarget,
  Draft,
  DraftId,
  FollowUpKind,
  FollowUpList,
  HomeDay,
  MailHome,
  MailHomeThread,
  MailRecommendation,
  InboxSender,
  InboxSendersArgs,
  InviteList,
  ListUnsubscribe,
  MailActionByOrigin,
  MailAddress,
  MailAgentOriginKind,
  MailAttachment,
  MailActivity,
  MailCategory,
  MailCorrespondent,
  MailInvite,
  MailSender,
  MailSorting,
  MailWriting,
  Mailbox,
  MailboxId,
  MailboxRole,
  MailMessage,
  MailMessageDetail,
  MailMessageId,
  Op,
  OpId,
  OpKind,
  OlderSortView,
  RecentAction,
  RemoteImageSettings,
  Thread,
  ThreadDetail,
  ThreadFilter,
  ThreadInvite,
  ThreadId,
  ThreadPage,
  OutboxItem,
  ScheduledSend,
  SenderMail,
  SenderRef,
  SpamSign,
  ScreenerView,
  SetScreenerArgs,
  ScreenSenderArgs,
  ScreenerWaiting,
  ScreenerWaitReason,
  UnsubscribeOffer,
  UnsubscribeOutcome,
  UndoneMoves,
  UnsubscribeVia,
  MailSortingView,
  FollowUpStatus,
  ImproveMode,
} from '../types'
import { VaultError } from '../types'
import { isUnmonitoredAddress, senderMatches } from '../mail/mail'
import { mockRaiseChange } from './mock-jobs'
import { signatureFor } from '../mail/mailwrite'
import {
  mockCheckDraft,
  mockDraftWithAi,
  mockImproveWriting,
  mockLearnFromReplies,
  mockSaveVoiceLearning,
  mockNeedsReply,
  mockSuggestReplies,
  mockVoiceLearning,
} from './mock-mailwrite'
import {
  str,
  strArray,
  accounts,
  modelSettings,
  mockDecisionEndpoint,
  modelSettingsView,
} from './mock-db'

const GOOGLE: AccountId = 'acct-google'
const FASTMAIL: AccountId = 'acct-fastmail'
const ME: MailAddress = { name: 'Me', email: 'me@gmail.com' }

let seq = 0
function nextId(prefix: string): string {
  seq += 1
  return `${prefix}-${seq}`
}

function iso(hoursAgo: number): string {
  return new Date(Date.now() - hoursAgo * 3_600_000).toISOString()
}

function addr(name: string, email: string): MailAddress {
  return { name, email }
}

// ── Mailboxes ──────────────────────────────────────────────────────────
//
// One row per role IMAP gives every account, plus two labels per account so
// `MailNav` has folders to draw under the fixed rows, and a "Starred" and
// "Snoozed" pseudo-mailbox each. Those two are not a real IMAP mailbox --
// nothing in `docs/plans/mail.md`'s data model gives a thread a
// mailbox-independent "starred" view -- so they are a mock-only affordance
// that lets `MailNav` and `mail.svelte.ts` reach them through the ordinary
// `listMailboxes`/`listThreads` pair rather than a third code path. `role`
// is `'other'`, matching what a real cross-folder saved search would be.

function mailboxSet(account: AccountId, prefix: string): Mailbox[] {
  const fixed: [MailboxRole, string][] = [
    ['inbox', 'Inbox'],
    ['sent', 'Sent'],
    ['drafts', 'Drafts'],
    ['archive', 'Archive'],
    ['spam', 'Spam'],
    ['trash', 'Trash'],
  ]
  const boxes: Mailbox[] = fixed.map(([role, name]) => ({
    id: `mb-${prefix}-${role}`,
    accountId: account,
    remoteName: name,
    role,
    uidvalidity: 1,
    uidnext: 1000,
    highestModseq: 1,
  }))
  const folders = prefix === 'g' ? ['Receipts', 'Team'] : ['Boat club']
  for (const name of folders) {
    boxes.push({
      id: `mb-${prefix}-${name.toLowerCase().replace(/\s+/g, '-')}`,
      accountId: account,
      remoteName: name,
      role: 'other',
      uidvalidity: 1,
      uidnext: 1000,
      highestModseq: 1,
    })
  }
  // The two pseudo-mailboxes -- see the module doc above.
  boxes.push(
    {
      id: `mb-${prefix}-starred`,
      accountId: account,
      remoteName: 'Starred',
      role: 'other',
      pseudo: 'starred',
      uidvalidity: 1,
      uidnext: 1000,
      highestModseq: 1,
    },
    {
      id: `mb-${prefix}-snoozed`,
      accountId: account,
      remoteName: 'Snoozed',
      role: 'other',
      pseudo: 'snoozed',
      uidvalidity: 1,
      uidnext: 1000,
      highestModseq: 1,
    },
  )
  return boxes
}

const mailboxes: Mailbox[] = [...mailboxSet(GOOGLE, 'g'), ...mailboxSet(FASTMAIL, 'f')]

function mailboxId(account: AccountId, role: MailboxRole): MailboxId {
  const prefix = account === GOOGLE ? 'g' : 'f'
  return `mb-${prefix}-${role}`
}

/** True for the two mailboxes that read across every real one. */
function isPseudo(id: MailboxId): 'starred' | 'snoozed' | null {
  if (id.endsWith('-starred')) return 'starred'
  if (id.endsWith('-snoozed')) return 'snoozed'
  return null
}

// ── Senders, subjects and bodies ──────────────────────────────────────

const PEOPLE: MailAddress[] = [
  addr('Petra Raman', 'petra@example.com'),
  addr('Marcus Webb', 'marcus.webb@example.com'),
  addr('Sofia Alonso', 'sofia@example.com'),
  addr('Tom Fenwick', 'tom.fenwick@example.com'),
  addr('Nadia Osei', 'nadia@example.com'),
  addr('Ben Carrow', 'ben@example.com'),
  addr('Yuki Tanaka', 'yuki.tanaka@example.com'),
  addr('Dad', 'dad@example.com'),
  addr('Ana Ferreira', 'ana@example.com'),
  addr('Harold at the boat club', 'harold@boatclub.example.com'),
]

const AUTOMATED: MailAddress[] = [
  addr('GitHub', 'notifications@github.com'),
  addr('Figma', 'notify@figma.com'),
  addr('Amazon', 'shipment-tracking@amazon.example.com'),
  addr('Stripe', 'receipts@stripe.example.com'),
  addr('The Economist', 'newsletter@economist.example.com'),
  addr('Linear', 'notify@linear.app'),
  addr('National Rail', 'noreply@nationalrail.example.com'),
  addr('Companies House', 'no-reply@companieshouse.example.com'),
]

/**
 * Who sends the seed's newsletters, and what their `List-Unsubscribe`
 * header offers: one of each way out `jatayu_core::mail::unsubscribe`
 * chooses between -- one click (with an email beside it, as most lists
 * have), an email only, a page only -- and a shop's shipping notices with
 * no header at all, filed under Newsletters by mistake, which is what Quick
 * Cleanup's "Move to…" is for. So the thread's Unsubscribe and every row of
 * Quick Cleanup's Newsletters have something different to say.
 */
const NEWSLETTERS: { from: MailAddress; subject: string; list: ListUnsubscribe | null }[] = [
  {
    from: addr('The Economist', 'newsletter@economist.example.com'),
    subject: 'The week in five stories',
    list: {
      links: [
        'mailto:unsubscribe@economist.example.com?subject=unsubscribe',
        'https://economist.example.com/unsubscribe?u=8f2c41',
      ],
      oneClick: true,
    },
  },
  {
    from: addr('The Morning Edition', 'hello@morning-edition.example.com'),
    subject: 'Your weekday briefing',
    list: { links: ['mailto:leave-8f2c41@lists.morning-edition.example.com?subject=unsubscribe'] },
  },
  {
    from: addr('Northwind Outfitters', 'offers@northwind.example.com'),
    subject: 'Up to 40% off, this weekend only',
    list: { links: ['https://northwind.example.com/email-preferences?u=8f2c41'] },
  },
  {
    from: addr('Amazon', 'shipment-tracking@amazon.example.com'),
    subject: 'Your order has shipped',
    list: null,
  },
]

/** Which of `NEWSLETTERS` sends each newsletter thread, in the order the
 *  generator makes them (every eighth thread from the fifth). The Inbox gets
 *  one from each of the four, and a second from The Economist that is
 *  snoozed; the rest land in Spam and Sent. */
const NEWSLETTER_RUN = [0, 1, 2, 0, 1, 3, 0]

/** GitHub's header, on every other notification thread: one click, and an
 *  email beside it. The rest carry none, so GitHub -- who writes to both
 *  accounts -- can be asked from one and not the other. */
const GITHUB_LIST: ListUnsubscribe = {
  links: [
    'mailto:unsub-8f2c41@reply.github.com',
    'https://github.com/notifications/unsubscribe-auth/8f2c41',
  ],
  oneClick: true,
}

/** A message's own copy of a sender's header, so stamping one message's
 *  `askedAt` leaves every other message's alone. */
function listHeader(list: ListUnsubscribe): ListUnsubscribe {
  return { ...list, links: [...(list.links ?? [])] }
}

const WORK_SUBJECTS = [
  'Re: Q3 numbers — one more pass',
  'Design review moved to Thursday',
  'Can you look at the deploy before I do',
  'Notes from the client call',
  'Re: the migration plan',
  'Quick one before you go',
  'Onboarding doc needs a second pair of eyes',
  'Re: renewal — a few questions',
  'Interview debrief: the 2pm candidate',
]

const PERSONAL_SUBJECTS = [
  'Re: Saturday',
  'Photos from the weekend',
  'Flights for the wedding',
  'Re: are you free next week',
  'Boat club AGM — Thursday 8pm',
  'Recipe you asked about',
  "Ana's birthday — thoughts?",
  'Re: the leak in the utility room',
]

const AUTOMATED_SUBJECTS = [
  'Your weekly digest',
  'A new pull request needs your review',
  'Your order has shipped',
  'Receipt for your payment',
  'The week in five stories',
  'Issue assigned to you',
  'Your train is on time',
  'Confirmation statement due',
]

const SNIPPETS = [
  'Thanks for sending this over — a couple of thoughts before we finalise it,',
  'Just circling back on this, did you get a chance to',
  'Attaching the file we talked about. Let me know if',
  'Quick update: this is now scheduled for',
  'No rush on this, but wanted to flag it before',
  "Here's what I've got so far. Happy to walk through",
]

function pick<T>(arr: T[], i: number): T {
  return arr[i % arr.length]!
}

function paragraph(seed: number): string {
  return `<p>${pick(SNIPPETS, seed)} next week. ${pick(SNIPPETS, seed + 3)} then.</p>`
}

function bodyHtmlFor(from: MailAddress, subject: string, seed: number): string {
  return (
    `<p>Hi,</p>` +
    paragraph(seed) +
    `<p>Best,<br>${from.name.split(' ')[0]}</p>` +
    `<blockquote>On ${new Date(iso(seed * 5 + 48)).toDateString()}, someone wrote:<br>` +
    `&gt; ${subject}</blockquote>`
  )
}

/**
 * A reply with what it replied over still under it, the way each of the big
 * clients writes one -- `mailbody.ts` is what folds that away and takes the
 * black off it, and it has nothing to do in a preview where every message is
 * only the sender's own words.
 */
function replyHtmlFor(from: MailAddress, subject: string, seed: number, quotes: boolean): string {
  const own = bodyHtmlFor(from, subject, seed)
  if (!quotes) return own
  const earlier = pick(SNIPPETS, seed + 3)
  switch (seed % 3) {
    case 0:
      // Outlook on the desktop: black on every span, in a Word style sheet.
      return (
        `<style>p.MsoNormal{margin:0in;font-size:11.0pt;font-family:"Calibri",sans-serif}` +
        `a:link,span.MsoHyperlink{color:#0563C1}</style><div class="WordSection1">` +
        `<p class="MsoNormal"><span style="color:black">${pick(SNIPPETS, seed)} next week.</span></p>` +
        `<p class="MsoNormal"><span style="color:#1F497D">${from.name.split(' ')[0]}</span></p>` +
        `<p class="MsoNormal">&nbsp;</p>` +
        `<div style="border:none;border-top:solid #E1E1E1 1.0pt;padding:3.0pt 0in 0in 0in">` +
        `<p class="MsoNormal"><b>From: </b>${ME.name} &lt;${ME.email}&gt;<br><b>Sent: </b>` +
        `Friday, October 30, 2026 4:14 PM<br><b>To: </b>${from.name} &lt;${from.email}&gt;<br>` +
        `<b>Subject: </b>${subject}</p></div>` +
        `<p class="MsoNormal"><span style="color:black">${earlier} then.</span></p></div>`
      )
    case 1:
      return (
        `<div dir="ltr">${own}</div><br><div class="gmail_quote"><div dir="ltr" class="gmail_attr">` +
        `On Thu, Oct 29, 2026 at 9:00 AM ${ME.name} &lt;${ME.email}&gt; wrote:<br></div>` +
        `<blockquote class="gmail_quote" style="margin:0 0 0 .8ex;border-left:1px solid #ccc;` +
        `padding-left:1ex"><div dir="ltr">${earlier} then.</div></blockquote></div>`
      )
    default:
      return (
        `${own}<div id="appendonsend"></div><hr style="display:inline-block;width:98%">` +
        `<div id="divRplyFwdMsg" dir="ltr"><b>From:</b> ${ME.name}<br><b>Sent:</b> Monday<br>` +
        `<b>To:</b> ${from.name}<br><b>Subject:</b> ${subject}</div>` +
        `<div style="color:rgb(0,0,0);background-color:rgb(255,255,255)">${earlier} then.</div>`
      )
  }
}

/**
 * A newsletter as one really arrives: laid out in tables and set in the
 * dark grey its sender chose for a white page, with no page colour of its
 * own -- the shape that vanished into the dark theme before
 * `mailview.ts`'s `applyBodyTheme` gave such mail a white page.
 */
function newsletterHtmlFor(from: MailAddress, subject: string, seed: number): string {
  const ink = 'color:#363737'
  return (
    `<table role="presentation" width="100%" style="max-width:560px;margin:0 auto"><tr><td>` +
    `<h1 style="${ink};font-size:30px;line-height:1.2;margin:0 0 12px">${subject}</h1>` +
    `<table role="presentation" width="100%"><tr>` +
    `<td style="color:#757575;font-size:13px">${from.name.toUpperCase()}</td>` +
    `<td align="right"><a href="https://example.com/app" style="${ink};font-size:13px;` +
    `border:1px solid #e0e0e0;border-radius:4px;padding:8px 14px;text-decoration:none">` +
    `READ IN APP</a></td></tr></table>` +
    `<img alt="" width="300" style="display:block;height:60px;margin:0 0 12px;background:#3aa0d8" ` +
    // A fragment is all that marks this as a picture waiting on permission:
    // `mailview.ts` looks for the address a real one would have.
    `src="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==#/mail/img/">` +
    `<p style="${ink};font-size:17px;line-height:1.6">${pick(SNIPPETS, seed)} next week. ` +
    `${pick(SNIPPETS, seed + 1)} then.</p>` +
    `<blockquote style="border-left:4px solid #3aa0d8;margin:0;padding-left:20px;` +
    `${ink};font-style:italic">${pick(SNIPPETS, seed + 2)} the end of the month.</blockquote>` +
    `<p style="${ink};font-size:17px;line-height:1.6">${pick(SNIPPETS, seed + 4)} soon.</p>` +
    `</td></tr></table>`
  )
}

/** (i) TODO: a plausible calendar invitation for every seventh message
 *  from a person (never from an automated sender) -- see `types.ts`'s
 *  `MailInvite` for the contract this stands in for until the calendars
 *  agent lands `respond_to_invite` for real. */
function inviteFor(seed: number, organizer: MailAddress): MailInvite | null {
  if (seed % 7 !== 0) return null
  const startHoursFromNow = -((seed % 5) - 2) * 24
  const start = new Date(Date.now() + startHoursFromNow * 3_600_000)
  start.setHours(14, 0, 0, 0)
  const end = new Date(start.getTime() + 45 * 60_000)
  const method = seed % 21 === 0 ? 'cancel' : 'request'
  return {
    uid: `invite-${seed}`,
    method,
    summary: pick(
      ['Design review', 'Boat club committee', '1:1', 'Client call', 'Interview debrief'],
      seed,
    ),
    start: start.toISOString(),
    end: end.toISOString(),
    allDay: false,
    location: seed % 2 === 0 ? 'Meeting room 2' : null,
    organizer,
    attendees: [
      { address: organizer, response: 'accepted' },
      { address: ME, response: 'needsAction' },
    ],
    myResponse: null,
    recurrence: null,
  }
}

// ── The generator ────────────────────────────────────────────────────

interface Seeded {
  threads: Thread[]
  messages: Map<MailMessageId, MailMessage>
  bodies: Map<MailMessageId, string>
  /** Which mailbox(es) each thread sits in -- `message_mailboxes` stands in
   *  for the many-to-many a Gmail label needs. */
  threadMailboxes: Map<ThreadId, MailboxId[]>
  /** Every message's own `Body.parts`, turned into the chips
   *  `MailThread.svelte` draws -- see `attachmentsFor`. */
  attachments: Map<MailMessageId, MailAttachment[]>
  /** A thread's own outbox history, for the "recent actions" line -- see
   *  `seedRecentActions`. */
  recentActions: Map<ThreadId, RecentAction[]>
}

/** A handful of attachments for a message flagged `hasAttachments` -- an
 *  image (for the thumbnail) and, every third time, a PDF too (for the
 *  preview), one of them left `available: false` every fifth time so the
 *  "Download" path and `mockFetchAttachment` have something to demonstrate.
 *  Every fourth, the pages and the file that only saves; every seventh, a
 *  recording and a film, which the mock has no bytes for. */
function attachmentsFor(seed: number): MailAttachment[] {
  const unavailable = seed % 5 === 0
  const out: MailAttachment[] = []
  const add = (
    filename: string,
    mimeType: string,
    size: number,
    preview: MailAttachment['preview'],
  ) =>
    out.push({
      index: out.length,
      filename,
      mimeType,
      size,
      contentId: null,
      inline: false,
      available: !unavailable,
      ...(preview ? { preview } : {}),
      ...(preview === 'video' || preview === 'audio' ? { previewType: mimeType } : {}),
    })
  add(`photo-${1 + (seed % 12)}.jpg`, 'image/jpeg', 180_000 + seed * 1_200, 'image')
  if (seed % 3 === 0) add('report.pdf', 'application/pdf', 640_000 + seed * 3_000, 'pdf')
  if (seed % 4 === 1) {
    add('notes.md', 'text/markdown', 2_400, 'page')
    add('figures.csv', 'text/csv', 1_100, 'page')
    add(
      'budget.xlsx',
      'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
      48_000,
      null,
    )
  }
  if (seed % 7 === 2) {
    add('voice-memo.m4a', 'audio/mp4', 820_000, 'audio')
    add('clip.mp4', 'video/mp4', 4_200_000, 'video')
  }
  return out
}

function buildSeed(): Seeded {
  const threads: Thread[] = []
  const messages = new Map<MailMessageId, MailMessage>()
  const bodies = new Map<MailMessageId, string>()
  const threadMailboxes = new Map<ThreadId, MailboxId[]>()
  const attachments = new Map<MailMessageId, MailAttachment[]>()
  const recentActions = new Map<ThreadId, RecentAction[]>()

  let hoursAgo = 1
  const N = 60
  for (let i = 0; i < N; i++) {
    const account = i % 3 === 0 ? FASTMAIL : GOOGLE
    // Roughly: half inbox, then a spread across the other mailboxes so every
    // one of them has something in it worth looking at.
    const bucket = i % 10
    const role: MailboxRole =
      bucket < 5
        ? 'inbox'
        : bucket < 7
          ? 'sent'
          : bucket === 7
            ? 'archive'
            : bucket === 8
              ? 'spam'
              : 'trash'
    const automated = i % 4 === 0
    const category: MailCategory = automated
      ? i % 8 === 0
        ? 'notification'
        : 'newsletter'
      : i % 5 === 0
        ? 'other'
        : 'important'
    // Which newsletter, or notification, this is among its own kind.
    const nth = Math.floor(i / 8)
    const letter = category === 'newsletter' ? NEWSLETTERS[pick(NEWSLETTER_RUN, nth)] : undefined
    const from = letter
      ? letter.from
      : automated
        ? pick(AUTOMATED, i)
        : role === 'sent'
          ? ME
          : pick(PEOPLE, i)
    const subject = letter
      ? letter.subject
      : automated
        ? pick(AUTOMATED_SUBJECTS, i)
        : i % 3 === 0
          ? pick(PERSONAL_SUBJECTS, i)
          : pick(WORK_SUBJECTS, i)
    // What every message of the thread says about leaving the list: the
    // newsletter's own header, GitHub's on every other notification, and
    // nothing from a person.
    const list = letter
      ? letter.list
      : category === 'notification' && nth % 2 === 0
        ? GITHUB_LIST
        : null

    const threadId: ThreadId = nextId('th')
    const messageCount = 1 + (i % 3)
    const msgIds: MailMessageId[] = []
    const participants: MailAddress[] = [from]
    for (let m = 0; m < messageCount; m++) {
      hoursAgo += 2 + (i % 5)
      const msgId: MailMessageId = nextId('msg')
      // Nobody writes back to a newsletter: an automated thread is all theirs.
      const sender = automated || m === 0 ? from : m % 2 === 0 ? from : ME
      if (!participants.some((p) => p.email === sender.email)) participants.push(sender)
      const flagged = automated ? false : i % 11 === 0
      const message: MailMessage = {
        id: msgId,
        accountId: account,
        threadId,
        messageIdHeader: `${msgId}@example.com`,
        date: iso(hoursAgo),
        from: sender,
        // What you sent went to the other side of the thread -- or, in a
        // thread you started, to somebody -- so the Overview's "who you
        // write to" has somebody to count.
        to: [
          sender.email === ME.email ? (from.email === ME.email ? pick(PEOPLE, i + 3) : from) : ME,
        ],
        cc: [],
        bcc: [],
        replyTo: [],
        subject: m === 0 ? subject : `Re: ${subject.replace(/^Re: /, '')}`,
        snippet: pick(SNIPPETS, i + m).slice(0, 120),
        flags: {
          seen: role === 'sent' || i % 3 !== 0 || m < messageCount - 1,
          answered: m > 0,
          flagged,
          draft: false,
          deleted: role === 'trash',
        },
        labels: [],
        hasAttachments: i % 9 === 0 && m === messageCount - 1,
        size: 4200 + i * 37,
        category,
        pack: { account: account, pack: `pack-${account}`, offset: 0, len: 0 },
        // `m === 0` here, not `messageCount - 1`: this generator's `hoursAgo`
        // only ever grows, so the *first* message pushed for a thread is
        // its most recent -- the one `messagesOf`'s ascending sort puts
        // last, and the one a thread opens with expanded. An invite on any
        // other message would be real, but collapsed and unseen until
        // clicked open, which is a poor thing for seed data whose whole job
        // is to make the feature visible.
        invite: !automated && m === 0 ? inviteFor(i, sender) : null,
        ...(list ? { unsubscribe: listHeader(list) } : {}),
      }
      messages.set(msgId, message)
      bodies.set(
        msgId,
        category === 'newsletter'
          ? newsletterHtmlFor(sender, message.subject, i + m)
          : replyHtmlFor(sender, message.subject, i + m, m < messageCount - 1),
      )
      if (message.hasAttachments) attachments.set(msgId, attachmentsFor(i))
      msgIds.push(msgId)
    }
    const last = messages.get(msgIds[msgIds.length - 1]!)!
    const unreadCount = msgIds.filter((id) => !messages.get(id)!.flags.seen).length
    const snoozedUntil = i % 13 === 0 ? iso(-24) : null // a small handful, due back tomorrow
    const starred = msgIds.some((id) => messages.get(id)!.flags.flagged)
    const hasAttachments = msgIds.some((id) => messages.get(id)!.hasAttachments)
    const inviteMessage = msgIds
      .map((id) => messages.get(id)!)
      .filter((m) => m.invite)
      .sort((a, b) => a.date.localeCompare(b.date))
      .at(-1)
    const threadInvite: ThreadInvite | null =
      inviteMessage?.invite &&
      (inviteMessage.invite.method === 'request' || inviteMessage.invite.method === 'cancel')
        ? {
            message: inviteMessage.id,
            method: inviteMessage.invite.method,
            start: inviteMessage.invite.start,
            end: inviteMessage.invite.end,
            allDay: inviteMessage.invite.allDay,
            myResponse: inviteMessage.invite.myResponse ?? null,
          }
        : null
    const thread: Thread = {
      id: threadId,
      accountId: account,
      subject,
      participants,
      lastDate: last.date,
      messageCount,
      unreadCount,
      category,
      snoozedUntil,
      snippet: last.snippet,
      starred,
      hasAttachments,
      invite: threadInvite,
      // Half the inbox has been through the decision model, so the label a
      // sorted row carries is there to look at.
      sortedAs:
        role === 'inbox' && i % 2 === 0
          ? {
              category: mockSortedCategoryFor(category, i),
              message: last.id,
              by: 'model',
              probability: null,
            }
          : null,
    }
    threads.push(thread)
    threadMailboxes.set(threadId, [mailboxId(account, role)])

    // A small, deterministic slice of threads get a "recent actions" line,
    // to demonstrate every mark the plan's phase 5 asks a thread to be able
    // to show -- an assistant's own action, an MCP client's, and a failure.
    if (i % 15 === 1) {
      recentActions.set(threadId, [
        {
          kind: { type: 'archive' },
          origin: { type: 'assistant', conversation: 'demo-conversation' },
          at: iso(2),
          state: { type: 'done' },
        },
      ])
    } else if (i % 15 === 6) {
      recentActions.set(threadId, [
        {
          kind: { type: 'move', to: mailboxId(account, 'archive') },
          origin: { type: 'mcp', client: 'Claude Desktop' },
          at: iso(5),
          state: { type: 'done' },
        },
      ])
    } else if (i % 15 === 11) {
      recentActions.set(threadId, [
        {
          kind: { type: 'archive' },
          origin: { type: 'assistant', conversation: 'demo-conversation' },
          at: iso(1),
          state: {
            type: 'failed',
            permanent: true,
            message: 'the server refused: over quota',
          },
        },
      ])
    }
  }

  return { threads, messages, bodies, threadMailboxes, attachments, recentActions }
}

const seed = buildSeed()

/**
 * Mail nobody wants, for Quick cleanup's filters to find: a sender for each
 * way of being told apart -- a throwaway domain never read, a list that went
 * on writing after being asked to stop, a name borrowed from a bank -- and
 * one at a domain just as unusual who is not spam, since you answered them.
 * Older than the rest of the seed, so they sit under it.
 */
function seedSpam(s: Seeded): void {
  const crypto: ListUnsubscribe = {
    links: ['https://crypto-daily.xyz/stop?u=1'],
    askedAt: iso(24 * 24),
  }
  const senders: {
    from: MailAddress
    subjects: string[]
    days: number
    list?: ListUnsubscribe
    answered?: boolean
  }[] = [
    {
      from: addr('Prize Centre', 'winner-88213@prizes-now.top'),
      subjects: ['You have been selected', 'Final notice: claim your prize', 'Last chance today'],
      days: 21,
    },
    {
      from: addr('Crypto Daily', 'signals@alerts.crypto-daily.xyz'),
      subjects: ['This coin is about to move', '10x before Friday?'],
      days: 18,
      list: crypto,
    },
    {
      from: addr('billing@northbank.example.com', 'notice@account-check.click'),
      subjects: ['Your account is on hold'],
      days: 23,
    },
    {
      from: addr('Padaria do Bairro', 'ola@padaria-do-bairro.menu'),
      subjects: ['Encomenda de sábado'],
      days: 25,
      answered: true,
    },
  ]
  for (const { from, subjects, days, list, answered } of senders) {
    subjects.forEach((subject, n) => {
      const threadId: ThreadId = nextId('th')
      const people = answered ? [from, ME] : [from]
      people.forEach((sender, m) => {
        const id: MailMessageId = nextId('msg')
        s.messages.set(id, {
          id,
          accountId: GOOGLE,
          threadId,
          messageIdHeader: `${id}@example.com`,
          date: iso((days + n * 3) * 24 - m),
          from: sender,
          to: [sender === ME ? from : ME],
          cc: [],
          bcc: [],
          replyTo: [],
          subject,
          snippet: subject,
          flags: {
            seen: !!answered,
            answered: false,
            flagged: false,
            draft: false,
            deleted: false,
          },
          labels: [],
          hasAttachments: false,
          size: 48_000,
          category: 'other',
          pack: { account: GOOGLE, pack: `pack-${GOOGLE}`, offset: 0, len: 0 },
          invite: null,
          ...(list ? { unsubscribe: listHeader(list) } : {}),
        })
        s.bodies.set(id, bodyHtmlFor(sender, subject, n))
      })
      s.threads.push({
        id: threadId,
        accountId: GOOGLE,
        subject,
        participants: people,
        lastDate: iso((days + n * 3) * 24 - (people.length - 1)),
        messageCount: people.length,
        unreadCount: answered ? 0 : 1,
        category: 'other',
        snoozedUntil: null,
        snippet: subject,
        starred: false,
        hasAttachments: false,
        invite: null,
        sortedAs: null,
      })
      s.threadMailboxes.set(threadId, [mailboxId(GOOGLE, 'inbox')])
    })
  }
}
seedSpam(seed)

// ── Priority: a VIP-flagged handful ────────────────────────────────────
//
// Picked after the generator runs rather than folded into its loop: a
// handful of ordinary inbox threads from a person -- never an automated
// sender, which `category === 'important'` already rules out -- each
// rewritten to ask the reader something concrete. That is the shape a real
// "priority" thread actually has, rather than a random subject promoted
// into the tab with nothing in it worth the promotion.
function seedPriorityThreads(s: Seeded): void {
  const asks: [string, string][] = [
    [
      'Can you confirm the Saturday booking by tonight?',
      'Just need a yes or no so I can tell the venue —',
    ],
    [
      'Need your sign-off on the renewal before Friday',
      'Legal are waiting on this one, sorry to chase —',
    ],
    [
      'Are you free to look at this before the call?',
      "Won't take long, but I'd rather not wing it —",
    ],
  ]
  let n = 0
  for (const t of s.threads) {
    if (n >= asks.length) break
    if (t.category !== 'important') continue
    if (!(s.threadMailboxes.get(t.id) ?? []).some((id) => id.endsWith('-inbox'))) continue
    const [subject, snippet] = asks[n]!
    n += 1
    t.category = 'priority'
    t.subject = subject
    t.snippet = snippet
    const last = [...s.messages.values()]
      .filter((m) => m.threadId === t.id)
      .sort((a, b) => a.date.localeCompare(b.date))
      .at(-1)
    if (last) {
      last.subject = subject
      last.snippet = snippet
      s.bodies.set(last.id, bodyHtmlFor(last.from, subject, n))
    }
  }
}
seedPriorityThreads(seed)

// ── Follow-ups: two waiting on a reply, one to nudge ───────────────────
//
// Marked on the seed the way the follow-up pass marks a thread
// (`Thread.followUp`, naming the newest message and when it was sent), so
// `mail_follow_ups` below has the backend's own shape to read back. Picked by
// what they are rather than by index, so a change to the generator above
// moves which threads they are without leaving them pointing at nothing:
//
//   - waiting on a reply: the first ordinary conversation in each account's
//     Inbox -- past the newest few, which the store's own tests take as the
//     top of the list, and not an invitation, which is answered, not
//     replied to;
//   - to nudge: the first message Google sent to a person, at least three
//     days ago, that nobody has answered.
function seedFollowUps(s: Seeded): void {
  const filedIn = (t: Thread, role: MailboxRole) =>
    (s.threadMailboxes.get(t.id) ?? []).includes(mailboxId(t.accountId, role))
  const newest = (t: Thread) =>
    [...s.messages.values()]
      .filter((m) => m.threadId === t.id)
      .sort((a, b) => a.date.localeCompare(b.date))
      .at(-1)
  const mark = (t: Thread | undefined, kind: FollowUpKind) => {
    const last = t && newest(t)
    if (t && last) t.followUp = { kind, message: last.id, since: last.date }
  }
  for (const account of [GOOGLE, FASTMAIL]) {
    mark(
      s.threads.find(
        (t) =>
          t.accountId === account &&
          t.category === 'important' &&
          !t.snoozedUntil &&
          !t.invite &&
          filedIn(t, 'inbox') &&
          newest(t)?.from.email !== ME.email,
      ),
      'reply',
    )
  }
  const threeDaysAgo = new Date(Date.now() - 3 * 86_400_000).toISOString()
  mark(
    s.threads.find((t) => {
      const last = newest(t)
      return (
        t.accountId === GOOGLE &&
        !t.snoozedUntil &&
        filedIn(t, 'sent') &&
        last?.from.email === ME.email &&
        PEOPLE.some((p) => last.to.some((r) => r.email === p.email)) &&
        last.date <= threeDaysAgo
      )
    }),
    'nudge',
  )
}
seedFollowUps(seed)

// ── The Overview's mail cards ────────────────────────────────────────

/** Every address the mock's accounts send as. */
const OWN = new Set(['me@gmail.com', 'me@fastmail.com'])

/**
 * `mail_activity`, over the seed: the rules `jatayu_core::insights`
 * counts by, close enough for a page to be looked at -- received and sent
 * told apart by address, spam and drafts left out, days in local time.
 */
export function mockMailActivity(from: string, to: string): MailActivity {
  const local = (iso: string) => {
    const d = new Date(iso)
    const pad = (n: number) => String(n).padStart(2, '0')
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
  }
  const days = new Map<string, { received: number; sent: number }>()
  for (
    const d = new Date(`${from}T00:00:00`);
    local(d.toISOString()) <= to;
    d.setDate(d.getDate() + 1)
  ) {
    days.set(local(d.toISOString()), { received: 0, sent: 0 })
  }
  const spam = new Set(mailboxes.filter((m) => m.role === 'spam').map((m) => m.id))
  const kinds = new Map<MailCategory | null, number>()
  const people = new Map<
    string,
    {
      name: string
      received: number
      unread: number
      sent: number
      last: string
      kinds: Map<MailCategory | null, number>
    }
  >()
  const tally = (email: string, name: string, at: string) => {
    const key = email.toLowerCase()
    const p = people.get(key) ?? {
      name: '',
      received: 0,
      unread: 0,
      sent: 0,
      last: at,
      kinds: new Map(),
    }
    // The latest name wins, the way the Rust side keeps it.
    if (name && (at >= p.last || !p.name)) p.name = name
    if (at > p.last) p.last = at
    people.set(key, p)
    return p
  }

  let received = 0
  let sent = 0
  let unread = 0
  for (const m of seed.messages.values()) {
    const day = days.get(local(m.date))
    if (!day || m.flags.draft) continue
    if ((seed.threadMailboxes.get(m.threadId) ?? []).some((id) => spam.has(id))) continue
    if (OWN.has(m.from.email.toLowerCase())) {
      sent += 1
      day.sent += 1
      for (const r of [...m.to, ...m.cc, ...m.bcc]) {
        if (!OWN.has(r.email.toLowerCase())) tally(r.email, r.name, m.date).sent += 1
      }
      continue
    }
    received += 1
    day.received += 1
    const category = m.category ?? null
    kinds.set(category, (kinds.get(category) ?? 0) + 1)
    const p = tally(m.from.email, m.from.name, m.date)
    p.received += 1
    p.kinds.set(category, (p.kinds.get(category) ?? 0) + 1)
    if (!m.flags.seen) {
      unread += 1
      p.unread += 1
    }
  }

  const order: (MailCategory | null)[] = [
    'important',
    'other',
    'newsletter',
    'promotion',
    'notification',
    null,
  ]
  const mostly = (k: Map<MailCategory | null, number>) =>
    order.reduce((best, c) => ((k.get(c) ?? 0) > (k.get(best) ?? 0) ? c : best), order[0]!)
  const senders: MailSender[] = [...people]
    .filter(([, p]) => p.received > 0)
    .map(([email, p]) => ({
      email,
      name: p.name,
      messages: p.received,
      unread: p.unread,
      category: mostly(p.kinds),
    }))
    .sort(
      (a, b) => b.messages - a.messages || b.unread - a.unread || a.email.localeCompare(b.email),
    )
    .slice(0, 30)
  const correspondents: MailCorrespondent[] = [...people]
    .filter(
      ([, p]) =>
        p.sent > 0 || !['newsletter', 'promotion', 'notification'].includes(mostly(p.kinds) ?? ''),
    )
    .map(([email, p]) => ({
      email,
      name: p.name,
      received: p.received,
      sent: p.sent,
      last: p.last,
    }))
    .sort((a, b) => b.received + b.sent - (a.received + a.sent) || b.sent - a.sent)
    .slice(0, 100)

  return {
    received,
    sent,
    unread,
    days: [...days].map(([date, d]) => ({ date, ...d })),
    categories: order.map((category) => ({ category, messages: kinds.get(category) ?? 0 })),
    senders,
    correspondents,
  }
}

/** Every message in `threadId`, oldest first -- the shape `mockGetThread`
 *  already builds; pulled out because several write handlers below need it
 *  too (starring and marking read/unread touch every message in a thread,
 *  not just the thread's own aggregate row). */
function messagesOf(threadId: ThreadId): MailMessage[] {
  return [...seed.messages.values()]
    .filter((m) => m.threadId === threadId)
    .sort((a, b) => a.date.localeCompare(b.date))
}

/** Recomputes `thread(id)`'s own `starred`/`hasAttachments` aggregates from
 *  its current messages -- the mock's stand-in for
 *  `jatayu_store_sql::mail::write::recompute_thread`, called after
 *  anything that could have changed either (starring, unstarring). */
function recomputeThreadAggregates(id: ThreadId): void {
  const t = thread(id)
  const msgs = messagesOf(id)
  t.starred = msgs.some((m) => m.flags.flagged)
  t.hasAttachments = msgs.some((m) => m.hasAttachments)
}

// ── Drafts ───────────────────────────────────────────────────────────

const drafts: Draft[] = [
  {
    id: 'draft-1',
    accountId: GOOGLE,
    identity: 'me@gmail.com',
    inReplyTo: null,
    to: [addr('Petra Raman', 'petra@example.com')],
    cc: [],
    bcc: [],
    subject: 'Re: Q3 numbers — one more pass',
    bodyHtml: '<p>Looks right to me, one small note on the second table —</p>',
    attachments: [],
    origin: { type: 'person' },
    state: { type: 'editing' },
    createdAt: iso(6),
    updatedAt: iso(1),
  },
  {
    id: 'draft-2',
    accountId: GOOGLE,
    identity: 'me@gmail.com',
    // TODO(p): an auto-draft, in reply to the first message of thread 6 --
    // see `mail.svelte.ts`'s `#openAutoDraftIfAny`. `th-6`/`msg-…` are the
    // ids `buildSeed` mints deterministically from `nextId`'s counter, which
    // this file is the only writer of, so the reference below holds as long
    // as `buildSeed`'s loop shape does not change above it.
    inReplyTo: messagesOf('th-6')[0]?.id ?? null,
    to: [addr('Ana Ferreira', 'ana@example.com')],
    cc: [],
    bcc: [],
    subject: "Re: Ana's birthday — thoughts?",
    bodyHtml:
      '<p>Drafted a reply — the bookshop on the corner does gift wrapping, might be easiest.</p>',
    attachments: [],
    origin: { type: 'assistant', conversation: 'demo-conversation' },
    state: { type: 'editing' },
    createdAt: iso(3),
    updatedAt: iso(3),
  },
]

// ── Queries ──────────────────────────────────────────────────────────

export function mockListMailboxes(account: AccountId): Mailbox[] {
  return mailboxes.filter((m) => m.accountId === account)
}

const PAGE = 50

export function mockListThreads(
  mailbox: MailboxId,
  filter: ThreadFilter | undefined,
  cursor: string | null | undefined,
  limit: number | null | undefined,
): ThreadPage {
  const pseudo = isPseudo(mailbox)
  const account = mailboxes.find((m) => m.id === mailbox)?.accountId
  let rows = seed.threads.filter((t) => {
    if (account && t.accountId !== account) return false
    if (pseudo === 'starred') return t.starred
    if (pseudo === 'snoozed') return t.snoozedUntil != null
    return (seed.threadMailboxes.get(t.id) ?? []).includes(mailbox)
  })
  if (filter?.unread != null) rows = rows.filter((t) => t.unreadCount > 0 === filter.unread)
  if (filter?.category != null) rows = rows.filter((t) => t.category === filter.category)
  if (filter?.snoozed != null)
    rows = rows.filter((t) => (t.snoozedUntil != null) === filter.snoozed)
  if (filter?.starred != null) rows = rows.filter((t) => t.starred === filter.starred)
  if (filter?.hasAttachments != null)
    rows = rows.filter((t) => t.hasAttachments === filter.hasAttachments)
  if (filter?.lastBefore != null) rows = rows.filter((t) => t.lastDate < filter.lastBefore!)
  if (filter?.sort != null) {
    const sort = filter.sort
    rows = rows.filter((t) => {
      const category = t.sortedAs?.category ?? null
      if (category === sort.category) return true
      return category == null && sort.orKind != null && t.category === sort.orKind
    })
  }
  rows = rows.slice().sort((a, b) => b.lastDate.localeCompare(a.lastDate))

  const start = cursor ? Number(cursor) : 0
  const take = limit ?? PAGE
  const page = rows.slice(start, start + take)
  const nextCursor = start + take < rows.length ? String(start + take) : null
  return { threads: page, nextCursor }
}

/** `threads_listed`: which of `threads` `mockListThreadsAcross` would find,
 *  on whichever page. */
export function mockThreadsListed(
  mailboxIds: MailboxId[],
  filter: ThreadFilter | undefined,
  threads: ThreadId[],
): ThreadId[] {
  const wanted = new Set(threads)
  return mockListThreadsAcross(mailboxIds, filter, null, seed.threads.length)
    .threads.map((t) => t.id)
    .filter((id) => wanted.has(id))
}

/** `category_counts`: `mailbox`'s threads by category, snoozed ones left
 *  out -- the same rows `mockListThreads` would list with `snoozed: false`. */
export function mockCategoryCounts(mailbox: MailboxId): CategoryCount[] {
  const rows = mockListThreads(mailbox, { snoozed: false }, null, Number.MAX_SAFE_INTEGER).threads
  const counts = new Map<MailCategory | null, CategoryCount>()
  for (const t of rows) {
    const key = t.category ?? null
    const row = counts.get(key) ?? { category: key, threads: 0, unread: 0 }
    row.threads += 1
    if (t.unreadCount > 0) row.unread += 1
    counts.set(key, row)
  }
  return [...counts.values()]
}

/** `mail_unread_badges`: per target, the newest 200 threads each member
 *  lists (filtered by `snoozed`), a thread in two members counted once,
 *  their `unreadCount`s added up -- what the sidebar always counted. */
export function mockUnreadBadges(targets: UnreadTarget[]): UnreadBadge[] {
  return targets.map((target) => {
    const seen = new Set<ThreadId>()
    let unread = 0
    for (const id of target.mailboxes) {
      for (const t of mockListThreads(id, { snoozed: target.snoozed }, null, 200).threads) {
        if (seen.has(t.id)) continue
        seen.add(t.id)
        unread += t.unreadCount
      }
    }
    return { key: target.key, unread }
  })
}

/**
 * `mail_follow_ups`: every thread the seed marks as waiting, `account`'s or
 * every account's -- reply ones from an Inbox, nudge ones from Sent, none
 * snoozed, reply first and newest first within each kind, as
 * `jatayu_service::mailfollowup::follow_ups` answers. A thread archived or
 * answered since has left the mailbox it was waiting in, and so the list.
 * Nothing at all with follow-ups switched off.
 */
export function mockFollowUps(account: AccountId | null): FollowUpList {
  if (mockSorting.followUp?.on === false) return { threads: [] }
  const from = (t: Thread, role: MailboxRole) =>
    (seed.threadMailboxes.get(t.id) ?? []).includes(mailboxId(t.accountId, role))
  const waiting = seed.threads.filter((t) => {
    if (!t.followUp || t.snoozedUntil != null) return false
    // As the service: an invitation is never a reply waiting to be written.
    if (t.followUp.kind === 'reply' && t.invite) return false
    if (account && t.accountId !== account) return false
    return from(t, t.followUp.kind === 'reply' ? 'inbox' : 'sent')
  })
  const order = (kind: FollowUpKind) =>
    waiting
      .filter((t) => t.followUp?.kind === kind)
      .sort((a, b) => b.lastDate.localeCompare(a.lastDate))
  return { threads: [...order('reply'), ...order('nudge')].map((t) => ({ ...t })) }
}

/**
 * `mail_invites`: Inbox threads whose newest invitation is an unanswered
 * request whose event has not ended, `account`'s or every account's, newest
 * first. An all-day event counts until the end of its day.
 */
export function mockMailInvites(account: AccountId | null): InviteList {
  const now = Date.now()
  const from = (t: Thread, role: MailboxRole) =>
    (seed.threadMailboxes.get(t.id) ?? []).includes(mailboxId(t.accountId, role))
  const waiting = seed.threads.filter((t) => {
    if (account && t.accountId !== account) return false
    if (t.snoozedUntil != null || !from(t, 'inbox')) return false
    const invite = t.invite
    if (!invite || invite.method !== 'request') return false
    if (invite.myResponse != null && invite.myResponse !== 'needsAction') return false
    const end = invite.allDay
      ? Math.max(Date.parse(invite.end), Date.parse(invite.start) + 86_400_000)
      : Date.parse(invite.end)
    return now < end
  })
  return {
    threads: waiting
      .sort((a, b) => b.lastDate.localeCompare(a.lastDate))
      .slice(0, 50)
      .map((t) => ({ ...t })),
  }
}

/** `dismiss_follow_up`: gone until something new arrives in the thread. */
export function mockDismissFollowUp(id: ThreadId): void {
  const at = seed.threads.findIndex((t) => t.id === id)
  const t = seed.threads[at]
  if (!t) throw new VaultError('notFound', 'no such thread')
  // A new row, as `mockDeliverToThread` makes, so the list sees a change.
  seed.threads[at] = { ...t, followUp: null }
}

/**
 * `list_threads_across`: what `mockListThreads` answers for each of
 * `mailboxIds`, as one list, newest first, paged by the same offset cursor.
 * Deduped within the mock, which the real command does not promise across
 * pages -- harmless, since the store dedupes what it appends either way.
 */
export function mockListThreadsAcross(
  mailboxIds: MailboxId[],
  filter: ThreadFilter | undefined,
  cursor: string | null | undefined,
  limit: number | null | undefined,
): ThreadPage {
  const byId = new Map<ThreadId, Thread>()
  for (const id of mailboxIds) {
    // Every row of each, not one page: the union is what gets paged.
    for (const t of mockListThreads(id, filter, null, seed.threads.length).threads) {
      byId.set(t.id, t)
    }
  }
  const rows = [...byId.values()].sort((a, b) => b.lastDate.localeCompare(a.lastDate))
  const start = cursor ? Number(cursor) : 0
  const take = limit ?? PAGE
  const nextCursor = start + take < rows.length ? String(start + take) : null
  return { threads: rows.slice(start, start + take), nextCursor }
}

/**
 * `inbox_senders`, over the seed: every message from someone else in the
 * last `days`, in a thread still in an Inbox, not snoozed and of the kind
 * asked for, grouped by the sender's lower-cased address -- most messages
 * first, then most unread -- and narrowed to the senders `query` matches
 * before `limit` cuts it. The seed's automated senders (The Economist,
 * GitHub) and its regular correspondents each have several such messages,
 * so every period has somebody worth cleaning out.
 *
 * `unsubscribe` is how the newest counted message that kept a header would
 * be used, and `unsubscribedAt` the latest `askedAt` on any counted message
 * -- what `jatayu_core::mail::cleanup::inbox_senders` reads them from.
 */
export function mockInboxSenders({
  days,
  accounts,
  limit,
  category,
  sortedAs,
  query,
  olderThanDays,
  history,
}: InboxSendersArgs): InboxSender[] {
  if (history) historyCounted = true
  const take = Math.min(20_000, Math.max(1, limit ?? 20))
  // `null` is all time, as it is to the real command.
  const since =
    days === null
      ? -Infinity
      : Date.now() - Math.min(365, Math.max(1, Math.round(days))) * 86_400_000
  // A conversation is old only if nothing in it is newer than this.
  const before = olderThanDays == null ? Infinity : Date.now() - olderThanDays * 86_400_000
  const inboxes = new Set(
    mailboxes
      .filter((m) => m.role === 'inbox' && (!accounts || accounts.includes(m.accountId)))
      .map((m) => m.id),
  )
  interface Tally {
    name: string
    messages: number
    unread: number
    latest: string
    oldest: string
    bytes: number
    newest: MailMessageId
    /** Thread id to its `lastDate`, for the newest-first order at the end. */
    threads: Map<ThreadId, string>
    accounts: Set<AccountId>
    /** How the newest message with a usable header would be used, and its
     *  date, so a newer one can take its place. */
    unsubscribe: UnsubscribeVia | null
    headerDate: string
    unsubscribedAt: string | null
  }
  const bySender = new Map<string, Tally>()
  for (const t of seed.threads) {
    if (t.snoozedUntil != null) continue
    if (!(seed.threadMailboxes.get(t.id) ?? []).some((id) => inboxes.has(id))) continue
    if (category && t.category !== category) continue
    if (sortedAs && t.sortedAs?.category !== sortedAs) continue
    if (new Date(t.lastDate).getTime() >= before) continue
    for (const m of messagesOf(t.id)) {
      if (new Date(m.date).getTime() < since) continue
      const email = m.from.email.toLowerCase()
      if (OWN.has(email)) continue
      const tally: Tally = bySender.get(email) ?? {
        name: '',
        messages: 0,
        unread: 0,
        latest: m.date,
        oldest: m.date,
        bytes: 0,
        newest: m.id,
        threads: new Map(),
        accounts: new Set(),
        unsubscribe: null,
        headerDate: '',
        unsubscribedAt: null,
      }
      tally.messages += 1
      if (!m.flags.seen) tally.unread += 1
      if (m.date < tally.oldest) tally.oldest = m.date
      tally.bytes += m.size
      // The newest name wins, the way `mockMailActivity` keeps it.
      if (m.from.name && (m.date >= tally.latest || !tally.name)) tally.name = m.from.name
      if (m.date > tally.latest) {
        tally.latest = m.date
        tally.newest = m.id
      }
      const way = unsubscribeWay(m.unsubscribe)
      if (way && m.date > tally.headerDate) {
        tally.unsubscribe = way.via
        tally.headerDate = m.date
      }
      const asked = m.unsubscribe?.askedAt
      if (asked && (!tally.unsubscribedAt || asked > tally.unsubscribedAt)) {
        tally.unsubscribedAt = asked
      }
      tally.threads.set(t.id, t.lastDate)
      tally.accounts.add(t.accountId)
      bySender.set(email, tally)
    }
  }
  return [...bySender]
    .map(([email, tally]): InboxSender => ({
      email,
      name: tally.name,
      messages: tally.messages,
      unread: tally.unread,
      threads: [...tally.threads].sort((a, b) => b[1].localeCompare(a[1])).map(([id]) => id),
      accounts: [...tally.accounts],
      latest: tally.latest,
      oldest: tally.oldest,
      bytes: tally.bytes,
      newest: tally.newest,
      ...describeSender(email, tally.name, tally.latest, tally.unsubscribedAt),
      // Left out when there is nothing to say, as the real answer leaves them.
      ...(tally.unsubscribe ? { unsubscribe: tally.unsubscribe } : {}),
      ...(tally.unsubscribedAt ? { unsubscribedAt: tally.unsubscribedAt } : {}),
    }))
    .sort(
      (a, b) => b.messages - a.messages || b.unread - a.unread || a.email.localeCompare(b.email),
    )
    .filter((s) => senderMatches(s, query ?? ''))
    .slice(0, take)
}

/** Whether any ask has counted the histories yet: the first answer of a run
 *  comes without them, as the real command's does. */
let historyCounted = false

/** The endings mail mostly comes from, enough of them for the seed --
 *  `jatayu_core::mail::spam` has the real list. */
const COMMON_ENDINGS = new Set(['com', 'org', 'net', 'ai', 'app', 'io', 'co', 'uk', 'de'])

/** What `jatayu_core::mail::cleanup::fill_in` adds to a sender's row. */
function describeSender(
  email: string,
  name: string,
  latest: string,
  asked: string | null,
): Pick<
  InboxSender,
  | 'domain'
  | 'domainKnown'
  | 'unusualDomain'
  | 'answered'
  | 'ignoredUnsubscribe'
  | 'blocked'
  | 'history'
  | 'spamSigns'
  | 'likelySpam'
> {
  let received = 0
  let read = 0
  let first = latest
  let inSpam = false
  let answered = false
  for (const t of seed.threads) {
    const theirs = messagesOf(t.id).filter((m) => m.from.email.toLowerCase() === email)
    if (theirs.length === 0) continue
    received += theirs.length
    read += theirs.filter((m) => m.flags.seen).length
    for (const m of theirs) if (m.date < first) first = m.date
    answered ||= messagesOf(t.id).some((m) => OWN.has(m.from.email.toLowerCase()))
    inSpam ||= (seed.threadMailboxes.get(t.id) ?? []).some(
      (id) => mailboxes.find((m) => m.id === id)?.role === 'spam',
    )
  }
  const org = mockOrganisation(email)
  const unusualDomain = !COMMON_ENDINGS.has(email.split('.').at(-1) ?? '')
  const ignoredUnsubscribe =
    asked !== null && Date.parse(latest) - Date.parse(asked) > 3 * 86_400_000
  const known = answered || mockDecided(email) === 'allow'
  const shown = /@([\w.-]+\.\w+)/.exec(name)?.[1]?.toLowerCase()
  const signs: [boolean, SpamSign, number][] = [
    [ignoredUnsubscribe, 'ignoredUnsubscribe', 4],
    [historyCounted && inSpam, 'inSpam', 3],
    [shown !== undefined && !email.endsWith(shown), 'borrowedName', 3],
    [unusualDomain, 'unusualDomain', 3],
    [historyCounted && read === 0, 'neverRead', 1],
  ]
  const held = known ? [] : signs.filter(([holds]) => holds)
  return {
    domain: org,
    domainKnown: org !== null && mockKnownOrganisations().has(org),
    unusualDomain,
    answered: historyCounted && answered,
    ignoredUnsubscribe,
    blocked: mockDecided(email) === 'block',
    ...(historyCounted ? { history: { received, read, answered, first, inSpam } } : {}),
    ...(held.length > 0 ? { spamSigns: held.map(([, sign]) => sign) } : {}),
    likelySpam: historyCounted && held.reduce((n, [, , weight]) => n + weight, 0) >= 4,
  }
}

export function mockGetThread(id: ThreadId): ThreadDetail {
  const thread = seed.threads.find((t) => t.id === id)
  if (!thread) throw new VaultError('not_found', 'no such thread')
  const all: MailMessageDetail[] = messagesOf(id).map((message) => ({
    ...message,
    attachments: seed.attachments.get(message.id) ?? [],
  }))
  // As the real command: a draft's copies on the server are a card, not mail.
  const messages = all.filter((m) => !m.flags.draft)
  const copies = all.filter((m) => m.flags.draft)
  const ids = new Set(messages.map((m) => m.id))
  const threadDrafts: ThreadDraft[] = drafts
    .filter((d) => d.state.type === 'editing' && d.inReplyTo && ids.has(d.inReplyTo))
    .map((draft) => ({ draft, copies: [], ownCopy: null }))
  if (copies.length > 0) threadDrafts.push({ draft: null, copies, ownCopy: null })
  // As `sending_replies`: on its way, or sent and its copy not synced yet.
  const sending = drafts.filter(
    (d) =>
      d.inReplyTo &&
      ids.has(d.inReplyTo) &&
      ((d.state.type === 'queued' && !sendTimers.get(d.id)?.scheduled) ||
        (d.state.type === 'sent' && undelivered.has(d.id))),
  )
  return {
    thread,
    messages,
    recentActions: seed.recentActions.get(id) ?? [],
    drafts: threadDrafts,
    sending,
  }
}

/** The mock keeps no server copies, so there is never one to adopt. */
export function mockEditThreadDraft(): Draft {
  throw new VaultError('notFound', 'that draft has been deleted')
}

export function mockDeleteThreadDraft(draft: DraftId | null): void {
  if (draft) mockDiscardDraft(draft)
}

/** Fetches one part left `available: false` -- the mock's stand-in for
 *  extracting bytes from the raw message on demand. Flips `available` on
 *  the seeded attachment and hands it back, same as the real command. */
export function mockFetchAttachment(messageId: MailMessageId, index: number): MailAttachment {
  const list = seed.attachments.get(messageId)
  const part = list?.[index]
  if (!part) throw new VaultError('notFound', 'no such part of this message')
  part.available = true
  return part
}

/** `preview_attachment`, mocked: a small document per kind of page, close
 *  enough to what `mailpreview::page` draws to work on the viewer with. */
export function mockPreviewAttachment(messageId: MailMessageId, index: number): { html: string } {
  const part = seed.attachments.get(messageId)?.[index]
  if (!part) throw new VaultError('notFound', 'no such part of this message')
  if (part.preview !== 'page') {
    throw new VaultError('invalid', 'this attachment cannot be shown as a page')
  }
  const inner = part.filename?.endsWith('.csv')
    ? '<table class="sheet"><thead><tr><th>Month</th><th>Visits</th><th>Note</th></tr></thead>' +
      '<tbody><tr><td>January</td><td>1,204</td><td>New site</td></tr>' +
      '<tr><td>February</td><td>1,388</td><td>Newsletter, "spring"</td></tr>' +
      '<tr><td>March</td><td>1,921</td><td></td></tr></tbody></table>'
    : '<div class="doc"><h1>Meeting notes</h1><p>Agreed to move the launch to <strong>May</strong>.</p>' +
      '<ul><li>Ann drafts the announcement</li><li>Bob checks the budget</li></ul>' +
      '<pre><code>launch: 2026-05-04</code></pre></div>'
  const style =
    'body{margin:0;padding:16px;font-family:sans-serif;font-size:15px;line-height:1.6}' +
    '.doc{max-width:46em;margin:0 auto}table{border-collapse:collapse;font-size:13px}' +
    'th,td{border:1px solid rgba(128,128,128,.35);padding:4px 8px;text-align:left}' +
    'th{background:rgba(128,128,128,.14)}pre{background:rgba(128,128,128,.14);padding:10px 12px}'
  return {
    html:
      `<!DOCTYPE html><html><head><meta charset="utf-8">` +
      `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">` +
      `<base target="_blank"><style>${style}</style></head><body>${inner}</body></html>`,
  }
}

export function mockMessageBodyHtml(messageId: MailMessageId): string {
  return seed.bodies.get(messageId) ?? '<p><em>No body.</em></p>'
}

// ── Actions ──────────────────────────────────────────────────────────
//
// Every real write command takes `threads: ThreadId[]` and answers `Op[]` --
// see `crates/jatayu-service/src/domains/mail.rs`'s `batch_op`. Mocked
// the same shape here, one op per thread, already `done`: nothing in this
// build reads the returned ops back, but the shape is worth keeping honest.

function thread(id: ThreadId): Thread {
  const t = seed.threads.find((x) => x.id === id)
  if (!t) throw new VaultError('notFound', 'no such thread')
  return t
}

function opsFor(ids: ThreadId[], kind: OpKind): Op[] {
  const now = new Date().toISOString()
  return ids.map((id) => ({
    id: nextId('op'),
    accountId: thread(id).accountId,
    kind,
    target: { type: 'thread', id },
    notBefore: now,
    attempts: 0,
    lastError: null,
    state: { type: 'done' },
    origin: { type: 'person' },
    createdAt: now,
    updatedAt: now,
  }))
}

export function mockMarkRead(ids: ThreadId[]): Op[] {
  for (const id of ids) {
    thread(id).unreadCount = 0
    for (const m of messagesOf(id)) m.flags.seen = true
  }
  return opsFor(ids, { type: 'markRead' })
}

export function mockMarkUnread(ids: ThreadId[]): Op[] {
  for (const id of ids) {
    const t = thread(id)
    t.unreadCount = Math.max(1, t.unreadCount)
    const last = messagesOf(id).at(-1)
    if (last) last.flags.seen = false
  }
  return opsFor(ids, { type: 'markUnread' })
}

export function mockStar(ids: ThreadId[]): Op[] {
  for (const id of ids) {
    for (const m of messagesOf(id)) m.flags.flagged = true
    recomputeThreadAggregates(id)
  }
  return opsFor(ids, { type: 'star' })
}
export function mockUnstar(ids: ThreadId[]): Op[] {
  for (const id of ids) {
    for (const m of messagesOf(id)) m.flags.flagged = false
    recomputeThreadAggregates(id)
  }
  return opsFor(ids, { type: 'unstar' })
}

/** Where each op's thread was before it, for `undo_moves`. */
const movedFrom = new Map<OpId, { thread: ThreadId; filed: MailboxId[] }>()

function moveOut(ids: ThreadId[], to: 'archive' | 'trash' | 'spam'): Op[] {
  const before = ids.map((id) => [...(seed.threadMailboxes.get(id) ?? [])])
  for (const id of ids) {
    const t = thread(id)
    seed.threadMailboxes.set(t.id, [mailboxId(t.accountId, to)])
  }
  const ops =
    to === 'spam'
      ? ids.flatMap((id) => opsFor([id], { type: 'move', to: mailboxId(thread(id).accountId, to) }))
      : opsFor(ids, { type: to })
  ops.forEach((op, i) => movedFrom.set(op.id, { thread: ids[i]!, filed: before[i]! }))
  return ops
}

export function mockArchive(ids: ThreadId[]): Op[] {
  return moveOut(ids, 'archive')
}

export function mockTrash(ids: ThreadId[]): Op[] {
  return moveOut(ids, 'trash')
}

export function mockMarkSpam(ids: ThreadId[]): Op[] {
  return moveOut(ids, 'spam')
}

/** `not_spam`: back to the Inbox, their senders let in again. */
export function mockNotSpam(ids: ThreadId[]): Op[] {
  for (const id of ids) {
    for (const m of messagesOf(id)) {
      const email = m.from.email.toLowerCase()
      if (OWN.has(email)) continue
      mockUnblockSenders([email], [])
      if (mockDecided(email) === 'block') mockScreenerState.allowed.add(email)
    }
    seed.threadMailboxes.set(id, [mailboxId(thread(id).accountId, 'inbox')])
  }
  return ids.flatMap((id) =>
    opsFor([id], { type: 'move', to: mailboxId(thread(id).accountId, 'inbox') }),
  )
}

/** `undo_moves`: nothing here is ever too late. */
export function mockUndoMoves(ops: OpId[]): UndoneMoves {
  const undone: ThreadId[] = []
  for (const id of ops) {
    const was = movedFrom.get(id)
    if (!was) continue
    movedFrom.delete(id)
    seed.threadMailboxes.set(was.thread, was.filed)
    undone.push(was.thread)
  }
  return { undone, late: [] }
}

/** `mailbox`, when its mail may be deleted for good -- what the real
 *  backend refuses everything else with. */
function emptiableMailbox(mailbox: MailboxId): Mailbox {
  const box = mailboxes.find((m) => m.id === mailbox)
  if (!box || (box.role !== 'trash' && box.role !== 'spam')) {
    throw new VaultError(
      'invalid',
      `mail in ${box?.role ?? 'that mailbox'} cannot be deleted forever`,
    )
  }
  return box
}

/** Out of each of `from` the thread is filed in -- `delete_forever`. */
export function mockDeleteForever(ids: ThreadId[], from: MailboxId[]): Op[] {
  for (const id of from) emptiableMailbox(id)
  const ops: Op[] = []
  for (const id of ids) {
    for (const box of from) {
      const filed = seed.threadMailboxes.get(id) ?? []
      if (!filed.includes(box)) continue
      seed.threadMailboxes.set(
        id,
        filed.filter((m) => m !== box),
      )
      ops.push(...opsFor([id], { type: 'deleteForever', from: box, messages: [] }))
    }
  }
  return ops
}

/** Every thread filed in `mailbox` -- `empty_mailbox`. */
export function mockEmptyMailbox(mailbox: MailboxId): number {
  emptiableMailbox(mailbox)
  let count = 0
  for (const [id, filed] of seed.threadMailboxes) {
    if (!filed.includes(mailbox)) continue
    seed.threadMailboxes.set(
      id,
      filed.filter((m) => m !== mailbox),
    )
    count++
  }
  return count
}

export function mockMoveToMailbox(ids: ThreadId[], mailbox: MailboxId): Op[] {
  for (const id of ids) seed.threadMailboxes.set(id, [mailbox])
  return opsFor(ids, { type: 'move', to: mailbox })
}

const threadLabels = new Map<ThreadId, Set<string>>()
export function mockLabel(ids: ThreadId[], label: string): Op[] {
  for (const id of ids) {
    const set = threadLabels.get(id) ?? new Set<string>()
    set.add(label)
    threadLabels.set(id, set)
  }
  return opsFor(ids, { type: 'label', label })
}
export function mockUnlabel(ids: ThreadId[], label: string): Op[] {
  for (const id of ids) threadLabels.get(id)?.delete(label)
  return opsFor(ids, { type: 'unlabel', label })
}

export function mockSnooze(ids: ThreadId[], until: string): Op[] {
  for (const id of ids) thread(id).snoozedUntil = until
  return opsFor(ids, { type: 'snooze', until })
}
export function mockUnsnooze(ids: ThreadId[]): void {
  for (const id of ids) thread(id).snoozedUntil = null
}

// ── The split inbox's category rules and summaries (phase 7) ───────────

export function mockSetThreadCategory(ids: ThreadId[], category: MailCategory): void {
  // A person filed it: the model's label is not theirs, as the store drops it.
  for (const id of ids) Object.assign(thread(id), { category, sortedAs: null })
}

/** `set_thread_priority` -- this thread only, never the standing per-sender
 *  rule `mockSetThreadCategory(ids, 'priority')` already is. Unflagging
 *  always lands on `important` rather than whatever it was before: the same
 *  simplification `mail.setPriority`'s own optimistic patch makes, so the
 *  mock and the store never disagree about what the toggle's other side is. */
export function mockSetThreadPriority(ids: ThreadId[], priority: boolean): void {
  for (const id of ids) {
    Object.assign(thread(id), { category: priority ? 'priority' : 'important', sortedAs: null })
  }
}

// ── Mail writing (what writing help is told) ───────────────────────────

/** `MailWriting::default()`: learning from sent replies is on from the start. */
let mockWriting: MailWriting = { instructions: '', useCalendar: false, learn: true }

export function mockMailWriting(): MailWriting {
  return structuredClone(mockWriting)
}

export function mockSaveMailWriting(writing: MailWriting): void {
  // The check `MailWriting::validate` makes, so the pane's error is real.
  if (writing.instructions.length > 4_000) {
    throw new VaultError(
      'invalid',
      'that is too long to go with every reply; keep it under 4000 characters',
    )
  }
  // And its checks before sending: at most 12, each one short line.
  const checks = writing.sendChecks ?? []
  if (checks.length > 12) {
    throw new VaultError('invalid', 'there can be 12 checks before sending at most')
  }
  for (const check of checks) {
    const text = check.text.trim()
    if (!text) throw new VaultError('invalid', 'a check before sending needs some words')
    if (/[\r\n]/.test(text)) throw new VaultError('invalid', 'a check before sending is one line')
    if ([...text].length > 200) {
      throw new VaultError(
        'invalid',
        'a check before sending is a short line; keep it under 200 characters',
      )
    }
  }
  mockWriting = structuredClone(writing)
}

// ── Mail sorting (a decision model's categories) ───────────────────────

/** Which of `MOCK_SORTING`'s categories a seeded thread was "sorted" into. */
function mockSortedCategoryFor(category: MailCategory, i: number): string {
  switch (category) {
    case 'priority':
      return 'needs-you'
    case 'important':
      return i % 4 === 2 ? 'needs-you' : 'people'
    case 'newsletter':
      return 'newsletters'
    case 'promotion':
      return 'promotions'
    case 'notification':
      return i % 3 === 0 ? 'receipts' : 'notifications'
    default:
      return 'other'
  }
}

/** `MailSorting::default()` in `crates/jatayu-core/src/mail/sorting.rs`. */
export function mockDefaultSorting(): MailSorting {
  const settings = (extra: Partial<CategorySettings> = {}): CategorySettings => ({
    tab: null,
    skipInbox: false,
    notify: 'account',
    screenNewSenders: null,
    archiveAfterDays: null,
    trashAfterDays: null,
    keepNewest: null,
    ...extra,
  })
  const c = (id: string, name: string, description: string, treatAs: MailCategory) => ({
    id,
    name,
    description,
    treatAs,
    settings: settings(),
  })
  return {
    categories: [
      c(
        'needs-you',
        'Priority',
        "A real person directly asks you to do, answer or decide something; a deadline or a time-sensitive matter involves you; or someone is waiting on you. Not: FYI updates, anything automated, threads you are only cc'd on, or a pitch from somebody you have never written to, however personal or urgent it sounds.",
        'priority',
      ),
      c(
        'people',
        'People',
        'Written by a real person, to you, and worth reading: conversations, replies, introductions and updates from people you know or work with, that do not need anything from you soon. Not: sales, recruiting or partnership pitches from people you have never written to.',
        'important',
      ),
      c(
        'newsletters',
        'Newsletters',
        "Writing you subscribed to read: newsletters, digests, blog posts, columns, and updates from publications, writers, communities and organizations you follow. Not: a shop's or a brand's sales, offers and product announcements, which are Promotions.",
        'newsletter',
      ),
      c(
        'promotions',
        'Promotions',
        'Marketing from shops, brands and services: sales, offers, discounts, coupons and deals, product launches and new arrivals, loyalty and reward programs, and invitations to buy, book, upgrade or come back.',
        'promotion',
      ),
      c(
        'receipts',
        'Receipts',
        'Orders, receipts, invoices, payment confirmations, bills and shipping or delivery updates.',
        'notification',
      ),
      c(
        'notifications',
        'Notifications',
        'Automated messages from apps and services: alerts, account and security notices, sign-in codes, calendar notices, comments and mentions.',
        'notification',
      ),
      c(
        'calendar',
        'Calendar',
        'Invitations to meetings and events, their updates and cancellations, and replies to them.',
        'notification',
      ),
      c(
        'codes',
        'Sign-in codes',
        'Verification, sign-in and one-time codes, password resets and two-step login messages.',
        'notification',
      ),
      c(
        'pitches',
        'Pitches',
        'Unsolicited mail from somebody you have never written to who wants something from you: sales, partnerships, investment or advertising offers, recruiting, link building, PR, podcast or event pitches, requests for a demo or a quick call, and their "just following up" emails.',
        'other',
      ),
      c('other', 'Other', 'Anything that fits none of the other categories.', 'other'),
    ],
    windowDays: 30,
    followUp: { on: true, windowDays: 14, nudgeAfterDays: 3 },
    invites: { archiveAnswered: true },
    offered: [],
  }
}

let mockSorting: MailSorting = mockDefaultSorting()
const mockOlderSorts = new Map<AccountId, OlderSortView>()

export function mockMailSorting(): MailSorting {
  return structuredClone(mockSorting)
}

export function mockSaveMailSorting(sorting: MailSorting): void {
  // The checks `MailSorting::validate` makes, so the pane's errors are real.
  if (sorting.categories.length === 0) {
    throw new VaultError('invalid', 'mail sorting needs at least one category')
  }
  const names = new Set<string>()
  for (const [i, c] of sorting.categories.entries()) {
    const name = c.name.trim()
    if (!name) throw new VaultError('invalid', `category ${i + 1} needs a name`)
    if (names.has(name.toLowerCase())) {
      throw new VaultError('invalid', `there are two categories called ${name}`)
    }
    names.add(name.toLowerCase())
    const s = c.settings ?? {}
    const days = (value: number | null | undefined, what: string) => {
      if (value == null) return
      if (!Number.isInteger(value) || value < 1 || value > 3650) {
        throw new VaultError('invalid', `${name}: ${what} must be between 1 and 3650 days`)
      }
    }
    days(s.archiveAfterDays, 'archive after')
    days(s.trashAfterDays, 'move to Trash after')
    if (
      s.archiveAfterDays != null &&
      s.trashAfterDays != null &&
      s.archiveAfterDays >= s.trashAfterDays
    ) {
      throw new VaultError(
        'invalid',
        `${name}: archive after must be less than moving to Trash after`,
      )
    }
    if (
      s.keepNewest != null &&
      (!Number.isInteger(s.keepNewest) || s.keepNewest < 1 || s.keepNewest > 50)
    ) {
      throw new VaultError('invalid', `${name}: keep newest must be between 1 and 50 threads`)
    }
  }
  for (const kind of [
    'priority',
    'important',
    'newsletter',
    'promotion',
    'notification',
    'other',
  ] as MailCategory[]) {
    // `MailSorting::keeps_every_kind_of`: only a removal is refused.
    const had = mockSorting.categories.some((c) => c.treatAs === kind)
    if (had && !sorting.categories.some((c) => c.treatAs === kind)) {
      throw new VaultError('invalid', 'Every kind of mail needs a category')
    }
  }
  if (sorting.windowDays < 1 || sorting.windowDays > 90) {
    throw new VaultError('invalid', 'mail is sorted unasked for between 1 and 90 days back')
  }
  // `FollowUpSettings::validate`; absent reads as the defaults, as serde has it.
  const followUp = { on: true, windowDays: 14, nudgeAfterDays: 3, ...sorting.followUp }
  const { windowDays, nudgeAfterDays } = followUp
  if (!Number.isInteger(windowDays) || windowDays < 1 || windowDays > 60) {
    throw new VaultError('invalid', 'follow-ups look back between 1 and 60 days')
  }
  if (!Number.isInteger(nudgeAfterDays) || nudgeAfterDays < 1 || nudgeAfterDays >= windowDays) {
    throw new VaultError(
      'invalid',
      `a nudge waits at least a day, and less than the ${windowDays} days follow-ups look back`,
    )
  }
  const invites = { archiveAnswered: true, ...sorting.invites }
  mockSorting = structuredClone({ ...sorting, followUp, invites, offered: sorting.offered ?? [] })
}

export function mockOlderSortViews(): OlderSortView[] {
  return [...mockOlderSorts.values()].map((v) => ({ ...v }))
}

export function mockSortOlderMail(
  accounts: AccountId[],
  days: number | null,
  again: boolean,
): void {
  const since = days == null ? null : new Date(Date.now() - days * 86_400_000).toISOString()
  for (const accountId of accounts) {
    mockOlderSorts.set(accountId, {
      accountId,
      since,
      again,
      asked: 0,
      started: new Date().toISOString(),
    })
  }
}

export function mockStopSortingOlderMail(account?: AccountId | null): void {
  if (account) mockOlderSorts.delete(account)
  else mockOlderSorts.clear()
}

/** Which of the person's categories `t` falls in, as `sort_counts` folds it. */
function mockCategoryOf(t: Thread): string {
  if (t.sortedAs && mockSorting.categories.some((c) => c.id === t.sortedAs!.category)) {
    return t.sortedAs.category
  }
  const kind = t.category
  const starting: Record<string, string> = {
    priority: 'needs-you',
    important: 'people',
    newsletter: 'newsletters',
    promotion: 'promotions',
    notification: 'notifications',
    other: 'other',
  }
  if (kind && mockSorting.categories.some((c) => c.id === starting[kind])) return starting[kind]!
  const fallback = kind && mockSorting.categories.find((c) => c.treatAs === kind)
  return fallback?.id ?? 'other'
}

/** `sort_counts`: one mailbox's threads counted under the person's own
 *  categories, folded by the fallback rule. */
export function mockSortCounts(mailbox: MailboxId): CategoryTabCount[] {
  const rows = mockListThreads(mailbox, { snoozed: false }, null, Number.MAX_SAFE_INTEGER).threads
  const counts = new Map<string, CategoryTabCount>()
  for (const t of rows) {
    const category = mockCategoryOf(t)
    const row = counts.get(category) ?? { category, threads: 0, unread: 0 }
    row.threads += 1
    if (t.unreadCount > 0) row.unread += 1
    counts.set(category, row)
  }
  const order = (id: string) => {
    const at = mockSorting.categories.findIndex((c) => c.id === id)
    return at < 0 ? Number.MAX_SAFE_INTEGER : at
  }
  return [...counts.values()].sort((a, b) => order(a.category) - order(b.category))
}

/** `file_threads {threads, category, scope}`: the newest non-draft, non-own
 *  message of each picked thread (and with `sender`, every other thread from
 *  the same sender) filed under one of the person's categories. */
export function mockFileThreads(
  ids: ThreadId[],
  categoryId: string,
  scope: 'thread' | 'sender',
  named: string[] = [],
): void {
  const chosen = mockSorting.categories.find((c) => c.id === categoryId)
  if (!chosen) throw new VaultError('invalid', `no category called ${categoryId}`)
  const who = new Set(scope === 'sender' ? named.map((email) => email.toLowerCase()) : [])
  const senders = new Set<string>(who)
  const file = (t: Thread, only?: Set<string>) => {
    const msgs = messagesOf(t.id)
    const newest = msgs.at(-1)
    const target = [...msgs]
      .reverse()
      .find(
        (m) =>
          !m.flags.draft &&
          !OWN.has(m.from.email.toLowerCase()) &&
          (!only || only.has(m.from.email.trim().toLowerCase())),
      )
    if (!target) return
    target.category = chosen.treatAs
    t.sortedAs = {
      category: chosen.id,
      message: target.id,
      by: 'person',
      probability: null,
    }
    if (newest && target.id === newest.id) t.category = chosen.treatAs
    if (scope === 'sender') senders.add(target.from.email.trim().toLowerCase())
  }
  for (const id of new Set(ids)) {
    const t = thread(id)
    if (scope === 'sender' && who.size === 0) {
      const newest = [...messagesOf(t.id)]
        .reverse()
        .find((m) => !m.flags.draft && !OWN.has(m.from.email.toLowerCase()))
      if (newest) senders.add(newest.from.email.trim().toLowerCase())
    }
    file(t, who.size > 0 ? who : undefined)
  }
  if (scope === 'sender' && senders.size > 0) {
    for (const t of seed.threads) file(t, senders)
  }
}

// Keep the logged runs' threads out of the answer's type by storing them
// beside the view -- the command only answers the view.
interface MockTidyRun extends TidyRunView {
  threads: ThreadId[]
}
const mockTidies: MockTidyRun[] = []

/** `tidy_runs`: the logged tidy runs, newest first. */
export function mockTidyRuns(since?: string | null): TidyRunView[] {
  return structuredClone(
    mockTidies
      .filter((r) => !since || r.at >= since)
      .slice()
      .sort((a, b) => b.at.localeCompare(a.at))
      .map(({ threads: _threads, ...view }) => view),
  )
}

/** `undo_tidy`: put a run's threads back in the Inbox. */
export function mockUndoTidy(run: string): void {
  const found = mockTidies.find((r) => r.id === run)
  if (!found) throw new VaultError('invalid', `there is no tidy run called ${run}`)
  if (!found.undone) found.undone = true
  for (const t of seed.threads) {
    if (!found.threads.includes(t.id)) continue
    seed.threadMailboxes.set(t.id, [mailboxId(t.accountId, 'inbox')])
  }
}

/** `preview_category`: what one category's settings would do now, across
 *  every mail account, using the same kind of selection the pass uses. */
export function mockPreviewCategory(category: SortCategory): PreviewCounts {
  const settings = category.settings ?? {}
  const now = Date.now()
  const daysAgo = (days: number) => new Date(now - days * 86_400_000).toISOString()
  const inCategory = (t: Thread) => mockCategoryOf(t) === category.id
  const filedIn = (t: Thread, role: MailboxRole) =>
    (seed.threadMailboxes.get(t.id) ?? []).includes(mailboxId(t.accountId, role))
  const protectedThread = (t: Thread) =>
    t.starred ||
    t.followUp != null ||
    t.snoozedUntil != null ||
    messagesOf(t.id).some((m) => !m.flags.draft && OWN.has(m.from.email.toLowerCase()))
  const out: PreviewCounts = { archive: 0, trash: 0, keepNewest: 0, spread: false }
  for (const t of seed.threads) {
    if (!inCategory(t) || protectedThread(t)) continue
    if (
      settings.archiveAfterDays != null &&
      filedIn(t, 'inbox') &&
      t.lastDate < daysAgo(settings.archiveAfterDays)
    ) {
      out.archive += 1
    }
    if (
      settings.trashAfterDays != null &&
      !filedIn(t, 'trash') &&
      !filedIn(t, 'spam') &&
      !filedIn(t, 'sent') &&
      !filedIn(t, 'drafts') &&
      t.lastDate < daysAgo(settings.trashAfterDays)
    ) {
      out.trash += 1
    }
  }
  if (settings.keepNewest != null) {
    const bySender = new Map<string, Thread[]>()
    for (const t of seed.threads) {
      if (!inCategory(t) || !filedIn(t, 'inbox')) continue
      const newest = [...messagesOf(t.id)]
        .reverse()
        .find((m) => !m.flags.draft && !OWN.has(m.from.email.toLowerCase()))
      if (!newest) continue
      const key = newest.from.email.trim().toLowerCase()
      bySender.set(key, [...(bySender.get(key) ?? []), t])
    }
    for (const group of bySender.values()) {
      group.sort((a, b) => b.lastDate.localeCompare(a.lastDate))
      out.keepNewest += group.slice(settings.keepNewest).filter((t) => !protectedThread(t)).length
    }
  }
  return out
}

/** `scheduled_sends` -- every draft `mockSendDraft` queued far enough out
 *  to be a "send later" rather than an ordinary send's own brief undo
 *  window (`QueuedSend.scheduled`), and that has not since been undone,
 *  sent or discarded -- soonest first, filtered by account when given. */
export function mockScheduledSends(account?: AccountId | null): ScheduledSend[] {
  const out: ScheduledSend[] = []
  for (const [draftId, queued] of sendTimers) {
    if (!queued.scheduled) continue
    const d = drafts.find((x) => x.id === draftId)
    if (!d || d.state.type !== 'queued') continue
    if (account && d.accountId !== account) continue
    out.push({ draft: d, sendAt: queued.at })
  }
  return out.sort((a, b) => a.sendAt.localeCompare(b.sendAt))
}

/** `outbox` -- the mock never retries a send, so its Outbox is what a server
 *  refused (`mockSendDraft`'s `refused.example`), newest first. */
export function mockOutbox(account?: AccountId | null): OutboxItem[] {
  return drafts
    .filter(
      (d) =>
        d.sendError &&
        (d.state.type === 'editing' || d.state.type === 'queued') &&
        (!account || d.accountId === account),
    )
    .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt))
    .map((draft) =>
      // A recipient at `stuck.example` stays queued, failing -- the retried
      // send the real Outbox lists, with its next try.
      draft.state.type === 'queued'
        ? { draft, attempts: 3, nextAttempt: new Date(Date.now() + 10 * 60_000).toISOString() }
        : { draft, attempts: 0 },
    )
}

export function mockRecategorizeMail(account?: AccountId | null): { changed: number } {
  let changed = 0
  for (const t of seed.threads) {
    if (account && t.accountId !== account) continue
    if (t.category == null) {
      t.category = 'other'
      changed++
    }
  }
  return { changed }
}

export function mockSummarizeThread(id: ThreadId): { summary: string } {
  const messages = messagesOf(id)
  const t = thread(id)
  return {
    summary:
      `${messages.length} message${messages.length === 1 ? '' : 's'} between ` +
      `${[...new Set(t.participants.map((p) => p.name || p.email))].join(', ')}. ` +
      `${messages[0]?.snippet ?? ''}`.trim(),
  }
}

// ── Invitations ─────────────────────────────────────────────────────

export function mockRespondToInvite(
  messageId: MailMessageId,
  response: string,
  _comment?: string,
): void {
  if (response !== 'accepted' && response !== 'tentative' && response !== 'declined') {
    throw new VaultError('invalid', 'answer accepted, tentative or declined')
  }
  const message = seed.messages.get(messageId)
  if (!message?.invite) throw new VaultError('notFound', 'no invitation on that message')
  message.invite = {
    ...message.invite,
    myResponse: response,
    attendees: message.invite.attendees.map((a) =>
      a.address.email === ME.email ? { ...a, response } : a,
    ),
  }
  const at = seed.threads.findIndex((t) => t.invite?.message === messageId)
  const thread = seed.threads[at]
  if (thread?.invite) {
    seed.threads[at] = {
      ...thread,
      invite: { ...thread.invite, myResponse: response },
    }
  }
}

// ── What an agent did with mail ─────────────────────────────────────
//
// `mail_actions_by_origin`'s mock: a handful of the seeded threads above,
// replayed as if one kind of caller had acted on them, so Settings →
// Activity's lists have real threads to name
// and open rather than a second, disconnected set of ids.

const ACCOUNT_ADDRESS: Record<AccountId, string> = {
  [GOOGLE]: 'me@gmail.com',
  [FASTMAIL]: 'me@fastmail.com',
}

/** Two named MCP clients, so the mock's own "grouped by client" list has
 *  more than one group to draw -- a settings panel built against only one
 *  would not catch the grouping breaking. */
const MCP_CLIENTS = ['Claude Code', 'Claude Desktop']

export function mockMailActionsByOrigin(
  kind: MailAgentOriginKind,
  limit?: number | null,
  cursor?: string | null,
): MailActionByOrigin[] {
  const take = limit ?? 50
  const states = ['done', 'done', 'done', 'failed']
  const rows: MailActionByOrigin[] = seed.threads.slice(0, 10).map((thread, i) => {
    const state = states[i % states.length]!
    const row: MailActionByOrigin = {
      opId: `op-${kind}-${thread.id}`,
      kind,
      state,
      at: iso(i * 3),
      account: ACCOUNT_ADDRESS[thread.accountId] ?? thread.accountId,
      threadId: thread.id,
      subject: thread.subject,
      lastError: state === 'failed' ? 'the server refused the request' : null,
    }
    if (kind === 'mcp') row.client = MCP_CLIENTS[i % MCP_CLIENTS.length]
    else if (kind === 'assistant') row.conversation = 'conv-mail-demo'
    else row.run = 'run-morning-brief'
    return row
  })

  const after = cursor ? rows.findIndex((r) => r.opId === cursor) + 1 : 0
  return rows.slice(after, after + take)
}

// ── Drafts and sending ───────────────────────────────────────────────

export function mockListDrafts(account: AccountId): Draft[] {
  return drafts.filter(
    (d) => d.accountId === account && d.state.type !== 'discarded' && d.state.type !== 'sent',
  )
}

export function mockNewDraft(opts: {
  account: AccountId
  inReplyTo?: MailMessageId
  forwardOf?: MailMessageId
  replyAll?: boolean
  /** The account's signature, which the account's record holds. */
  signatureHtml?: string
}): Draft {
  const now = new Date().toISOString()
  // The shape `compose::blank_with_signature` writes.
  const signature = opts.signatureHtml?.replace(/<[^>]*>/g, '').trim()
    ? `<div data-signature="">${opts.signatureHtml}</div>`
    : ''
  const source = opts.inReplyTo ?? opts.forwardOf
  const original = source ? seed.messages.get(source) : undefined
  // Only a reply knows who it is to, as `new_draft` has it: a forward starts
  // with nobody.
  const to = original && opts.inReplyTo ? [original.from] : []
  const cc = original && opts.replyAll ? original.to.filter((a) => a.email !== ME.email) : []
  const subjectPrefix = opts.forwardOf ? 'Fwd: ' : opts.inReplyTo ? 'Re: ' : ''
  const draft: Draft = {
    id: nextId('draft'),
    accountId: opts.account,
    identity: opts.account === GOOGLE ? 'me@gmail.com' : 'me@fastmail.com',
    inReplyTo: opts.inReplyTo ?? null,
    to,
    cc,
    bcc: [],
    subject: original ? `${subjectPrefix}${original.subject.replace(/^(Re|Fwd): /, '')}` : '',
    // The shape `quote_html` in `jatayu-mail/src/compose.rs` writes, so
    // `mailwrite.ts`'s `splitQuoted` finds the quote here as it does there.
    bodyHtml: original
      ? `<p></p>${signature}<p>On ${new Date(original.date).toDateString()}, ${original.from.name || original.from.email} wrote:</p>` +
        `<blockquote type="cite">${mockMessageBodyHtml(original.id)}</blockquote>`
      : `<p></p>${signature}`,
    attachments: [],
    origin: { type: 'person' },
    state: { type: 'editing' },
    createdAt: now,
    updatedAt: now,
  }
  // Handed to the composer and not kept, as `new_draft` does: there is no row
  // until the first save, which is the case a blank draft being thrown away
  // has to get right.
  return draft
}

export function mockSaveDraft(draft: Draft): void {
  const at = drafts.findIndex((d) => d.id === draft.id)
  const next = { ...draft, updatedAt: new Date().toISOString() }
  if (at >= 0) drafts[at] = next
  else drafts.push(next)
}

export function mockDiscardDraft(id: DraftId): void {
  const d = drafts.find((x) => x.id === id)
  if (d) d.state = { type: 'discarded' }
}

export function mockRestoreDraft(id: DraftId): void {
  const d = drafts.find((x) => x.id === id)
  if (d?.state.type === 'discarded') d.state = { type: 'editing' }
}

/**
 * One draft `mockSendDraft` is waiting to actually send.
 *
 * `at` is reconstructed from `delaySeconds` rather than carried over from
 * whatever `sendAt` the caller first had in mind: this file's own
 * `send_draft` case already collapses the two into one delay before calling
 * this, the same precedence the real `send_draft` gives them, so there is no
 * `sendAt` left here to read back out. Computed at (almost) the same instant
 * the caller's own delay was, so `at` lands within the same rounded second
 * `delaySeconds` already did -- accurate enough for a list that only ever
 * shows a moment to the nearest minute.
 *
 * `scheduled` is what tells `mockScheduledSends` apart from the ordinary
 * few-second undo window every send -- "now" or "later" alike -- opens: a
 * delay past the backend's own 30s undo-window clamp (`undo_send_delay`
 * in `mail.rs`) is a "send later", never merely the pause before an
 * ordinary send goes out.
 */
interface QueuedSend {
  /** `undefined` for the one seeded at load -- see `seedScheduledSend`. */
  timer: ReturnType<typeof setTimeout> | undefined
  at: string
  scheduled: boolean
}

/** Past this many seconds, a queued send is a "send later", not the
 *  ordinary undo window -- see `QueuedSend.scheduled`. */
const UNDO_WINDOW_MAX_S = 30

const sendTimers = new Map<DraftId, QueuedSend>()

/**
 * A message landing in a thread, as a sync pass stores one -- and, as a sync
 * pass does, saying so with a thread change that names no thread. What sending
 * a reply comes to, a moment later; exported for a test to deliver one itself.
 */
export function mockDeliverToThread(
  threadId: ThreadId,
  from: MailAddress,
  html: string,
  seen: boolean,
): MailMessage {
  const at = seed.threads.findIndex((t) => t.id === threadId)
  const thread = seed.threads[at]
  if (!thread) throw new VaultError('notFound', 'no such thread')
  const last = messagesOf(threadId).at(-1)!
  const id: MailMessageId = nextId('msg')
  const now = new Date().toISOString()
  const message: MailMessage = {
    ...last,
    id,
    messageIdHeader: `${id}@example.com`,
    date: now,
    from,
    to: last.from.email === from.email ? last.to : [last.from],
    subject: thread.subject,
    snippet: html
      .replace(/<[^>]*>/g, ' ')
      .trim()
      .slice(0, 120),
    flags: { ...last.flags, seen, draft: false },
    hasAttachments: false,
    invite: null,
  }
  seed.messages.set(id, message)
  seed.bodies.set(id, html)
  // A new row, not this one changed: the real backend answers with a fresh
  // object every time, and the list only redraws a row it has not seen.
  seed.threads[at] = {
    ...thread,
    messageCount: thread.messageCount + 1,
    lastDate: now,
    snippet: message.snippet,
    unreadCount: thread.unreadCount + (seen ? 0 : 1),
    // Its newest message is another now -- answered, or answered again -- so
    // what it was waiting on is over, as `recompute_thread` has it.
    followUp: null,
  }
  mockRaiseChange({ kind: 'thread', op: 'updated', origin: 'mock-sync' })
  return message
}

/** A delayed message: one that arrives now and is dated long ago. For a test. */
export function mockBackdate(id: MailMessageId, date: string): void {
  const message = seed.messages.get(id)
  if (message) seed.messages.set(id, { ...message, date })
}

/** The server's copy of a draft, as autosave uploads one. For a test. */
export function mockMarkDraft(id: MailMessageId): void {
  const message = seed.messages.get(id)
  if (message) seed.messages.set(id, { ...message, flags: { ...message.flags, draft: true } })
}

/** Sent drafts whose copy has not "synced" yet -- see `mockSendDraft`. */
const undelivered = new Set<DraftId>()
/** How long the mock's server takes to hand a sent message back. */
const SENT_COPY_MS = 4000

function mockDeliverSent(draft: Draft): void {
  const parent = draft.inReplyTo ? seed.messages.get(draft.inReplyTo) : undefined
  if (!parent) return
  mockDeliverToThread(parent.threadId, { name: 'Me', email: draft.identity }, draft.bodyHtml, true)
}

/** `sendAt`, when given, is kept verbatim as the send's moment, the way
 *  `send_draft` in Rust uses it -- not re-derived from `delaySeconds`,
 *  which the mock's own latency would otherwise shift by a second. */
export function mockSendDraft(id: DraftId, delaySeconds: number, sendAt?: string): Draft {
  const d = drafts.find((x) => x.id === id)
  if (!d) throw new VaultError('notFound', 'no such draft')
  const op = nextId('op')
  d.state = { type: 'queued', op }
  d.sendError = null
  const at = sendAt ?? new Date(Date.now() + delaySeconds * 1000).toISOString()
  const timer = setTimeout(() => {
    sendTimers.delete(id)
    if (d.state.type !== 'queued') return
    // A recipient at `refused.example` stands in for a server saying no: the
    // draft comes back, saying why, as the outbox's permanent failure does.
    const refused = [...d.to, ...d.cc, ...d.bcc].find((a) => a.email.endsWith('@refused.example'))
    // One at `stuck.example` is a server that keeps saying "try later": the
    // send stays queued, with why, and shows in the Outbox being retried.
    const stuck = [...d.to, ...d.cc, ...d.bcc].find((a) => a.email.endsWith('@stuck.example'))
    if (stuck) {
      d.sendError = 'Can’t reach the mail server. Connection timed out.'
      mockRaiseChange({ kind: 'draft', op: 'updated', id: d.id, origin: 'mock-outbox' })
      return
    }
    if (refused) {
      d.state = { type: 'editing' }
      d.sendError = `550 5.1.1 <${refused.email}>: Recipient address rejected: User unknown`
      mockRaiseChange({ kind: 'draft', op: 'updated', id: d.id, origin: 'mock-outbox' })
      return
    }
    d.state = { type: 'sent' }
    d.sendError = null
    // Sent now, its copy a sync later -- the gap the thread fills with the
    // draft itself.
    undelivered.add(d.id)
    mockRaiseChange({ kind: 'draft', op: 'updated', id: d.id, origin: 'mock-outbox' })
    setTimeout(() => {
      undelivered.delete(d.id)
      mockDeliverSent(d)
    }, SENT_COPY_MS)
  }, delaySeconds * 1000)
  sendTimers.set(id, { timer, at, scheduled: delaySeconds > UNDO_WINDOW_MAX_S })
  return d
}

/** `move_draft`: a new draft on `account`, with what was written; the old one
 *  thrown away. `identity` is already one of `account`'s addresses. */
export function mockMoveDraft(edited: Draft, account: AccountId, identity: string): Draft {
  // Never saved yet: only what was written moves, as `Vault::move_draft` has it.
  const old = drafts.find((x) => x.id === edited.id) ?? { ...edited }
  if (old.state.type !== 'editing') {
    throw new VaultError('invalid', 'a draft that is not being written cannot move')
  }
  const now = new Date().toISOString()
  const moved: Draft = {
    ...edited,
    id: nextId('draft'),
    accountId: account,
    identity,
    state: { type: 'editing' },
    sendError: null,
    createdAt: old.createdAt,
    updatedAt: now,
  }
  old.state = { type: 'discarded' }
  drafts.push(moved)
  return moved
}

export function mockUndoSend(draftId: DraftId): Draft {
  const queued = sendTimers.get(draftId)
  if (!queued) throw new VaultError('invalid', 'too late to undo this send')
  clearTimeout(queued.timer)
  sendTimers.delete(draftId)
  const d = drafts.find((x) => x.id === draftId)
  if (!d) throw new VaultError('notFound', 'no such draft')
  d.state = { type: 'editing' }
  return d
}

// Seeds one scheduled send -- a draft queued for tomorrow morning -- so
// `scheduled_sends` and the Scheduled nav row have something real to show
// the moment the mock starts, the same reason `drafts` above seeds two
// editing drafts rather than none. No timer: one started at module load
// keeps Node's event loop alive, and every `ui/scripts` test that imports
// this file then never exits. A send due tomorrow morning would not fire
// during a session anyway.
function seedScheduledSend(): void {
  const draft: Draft = {
    id: nextId('draft'),
    accountId: GOOGLE,
    identity: 'me@gmail.com',
    inReplyTo: null,
    to: [addr('Marcus Webb', 'marcus.webb@example.com')],
    cc: [],
    bcc: [],
    subject: 'Notes from the client call',
    bodyHtml: '<p>Sending this over first thing — a few follow-ups inside.</p>',
    attachments: [],
    origin: { type: 'person' },
    state: { type: 'queued', op: nextId('op') },
    createdAt: iso(2),
    updatedAt: iso(2),
  }
  drafts.push(draft)
  const at = new Date()
  at.setDate(at.getDate() + 1)
  at.setHours(8, 0, 0, 0)
  sendTimers.set(draft.id, { timer: undefined, at: at.toISOString(), scheduled: true })
}
seedScheduledSend()

// ── Sync status ──────────────────────────────────────────────────────

export function mockSyncAccount(_id: AccountId): void {
  // A no-op in the mock: every message is already "synced" from the moment
  // the seed builds. Real syncing is `mailsync::wiring`'s task.
}

// ── Search and address autocomplete ─────────────────────────────────

/** A Gmail-style query, split into its operators and what is left over as
 *  plain words -- the same syntax the field's own hint offers
 *  (`MailView.svelte`'s operator hint) and the real `search_mail` is meant
 *  to answer for real once `jatayu-mailindex` lands. */
interface ParsedSearchQuery {
  terms: string[]
  from?: string
  to?: string
  subject?: string
  isUnread?: boolean
  hasAttachment?: boolean
  /** `has:invite`: a thread carrying a calendar invitation, or with `-`, not. */
  hasInvite?: { negate: boolean }
  /** `in:` names, lowercased: a mailbox's role or its own name. */
  inBox?: string
  /** `older_than:` as the instant a thread's last message must precede. */
  olderThan?: string
  /** `category:` names or ids, lowercased, and whether each was negated. */
  categories: { value: string; negate: boolean }[]
}

/** Split on spaces, except inside double quotes, so `category:"Sign-in codes"`
 *  stays one token. */
function searchTokens(query: string): string[] {
  return query.match(/(?:[^\s"]+|"[^"]*")+/g) ?? []
}

/** `7d`, `2m`, `1y` before now, or a plain date, as an ISO instant. */
function searchDateBound(value: string): string | undefined {
  const rel = /^(\d+)([dmy])$/.exec(value)
  if (rel) {
    const days = Number(rel[1]) * (rel[2] === 'd' ? 1 : rel[2] === 'm' ? 30 : 365)
    return new Date(Date.now() - days * 86_400_000).toISOString()
  }
  const at = new Date(value.replace(/\//g, '-'))
  return Number.isNaN(at.getTime()) ? undefined : at.toISOString()
}

function parseSearchQuery(query: string): ParsedSearchQuery {
  const parsed: ParsedSearchQuery = { terms: [], categories: [] }
  for (const raw of searchTokens(query)) {
    const negate = raw.startsWith('-') && raw.length > 1
    const token = negate ? raw.slice(1) : raw
    const m = /^(\w+):(.+)$/.exec(token)
    if (!m) {
      parsed.terms.push(token.toLowerCase().replace(/"/g, ''))
      continue
    }
    const key = m[1]!.toLowerCase()
    const value = m[2]!
      .replace(/^"(.*)"$/, '$1')
      .trim()
      .toLowerCase()
    if (key === 'category') parsed.categories.push({ value, negate })
    else if (key === 'from') parsed.from = value
    else if (key === 'to') parsed.to = value
    else if (key === 'subject') parsed.subject = value
    else if (key === 'in') parsed.inBox = value
    else if (key === 'older_than' && searchDateBound(value))
      parsed.olderThan = searchDateBound(value)
    else if (key === 'is' && value === 'unread') parsed.isUnread = true
    else if (key === 'has' && value === 'attachment') parsed.hasAttachment = true
    else if (key === 'has' && value === 'invite') parsed.hasInvite = { negate }
    else parsed.terms.push(token.toLowerCase())
  }
  return parsed
}

function addressMatches(list: MailAddress[], needle: string): boolean {
  return list.some((a) => `${a.name} ${a.email}`.toLowerCase().includes(needle))
}

export function mockSearchMail(
  query: string,
  cursor: string | null | undefined,
): { threads: Thread[]; places: Record<ThreadId, MailboxRole[]>; next?: string | null } {
  const q = parseSearchQuery(query)
  const empty =
    q.terms.length === 0 &&
    !q.from &&
    !q.to &&
    !q.subject &&
    !q.isUnread &&
    !q.hasAttachment &&
    !q.hasInvite &&
    !q.inBox &&
    !q.olderThan &&
    q.categories.length === 0
  const matches = empty
    ? []
    : seed.threads.filter((t) => {
        const msgs = messagesOf(t.id)
        if (q.from && !msgs.some((m) => addressMatches([m.from], q.from!))) return false
        if (q.to && !msgs.some((m) => addressMatches(m.to, q.to!))) return false
        if (q.subject && !t.subject.toLowerCase().includes(q.subject)) return false
        if (q.isUnread && t.unreadCount === 0) return false
        if (q.hasAttachment && !msgs.some((m) => m.hasAttachments)) return false
        if (q.hasInvite && Boolean(t.invite) === q.hasInvite.negate) return false
        if (q.olderThan && t.lastDate >= q.olderThan) return false
        if (q.inBox) {
          const filed = (seed.threadMailboxes.get(t.id) ?? []).map((id) =>
            mailboxes.find((m) => m.id === id),
          )
          if (
            !filed.some((m) => m && (m.role === q.inBox || m.remoteName.toLowerCase() === q.inBox))
          )
            return false
        }
        // A category is a name or an id of one of the person's own, and a
        // name nobody has matches nothing.
        for (const { value, negate } of q.categories) {
          const ids = mockSorting.categories
            .filter((c) => c.id.toLowerCase() === value || c.name.trim().toLowerCase() === value)
            .map((c) => c.id)
          if (ids.includes(mockCategoryOf(t)) === negate) return false
        }
        if (q.terms.length > 0) {
          const text = (html: string) =>
            html.replace(/<[^>]+>/g, ' ').replace(/&[a-z#0-9]+;/gi, ' ')
          const hay = msgs
            .flatMap((m) => [
              m.subject,
              m.from.name,
              m.from.email,
              ...[m.to, m.cc, m.bcc, m.replyTo].flatMap((list) =>
                list.flatMap((a) => [a.name, a.email]),
              ),
              m.labels.join(' '),
              m.snippet,
              text(seed.bodies.get(m.id) ?? ''),
            ])
            .join(' ')
            .toLowerCase()
          if (!q.terms.every((term) => hay.includes(term))) return false
        }
        return true
      })
  const start = cursor ? Number(cursor) : 0
  const threads = matches.slice(start, start + 20)
  const inbox: MailboxRole[] = ['inbox']
  const places = Object.fromEntries(threads.map((t) => [t.id, inbox]))
  return { threads, places, next: start + 20 < matches.length ? String(start + 20) : null }
}

export function mockSuggestAddresses(prefix: string): MailAddress[] {
  const needle = prefix.trim().toLowerCase()
  if (!needle) return []
  const counts = new Map<string, { addr: MailAddress; count: number; written: boolean }>()
  for (const m of seed.messages.values()) {
    for (const a of [m.from, ...m.to, ...m.cc]) {
      if (!a.name.toLowerCase().startsWith(needle) && !a.email.toLowerCase().startsWith(needle))
        continue
      const entry = counts.get(a.email)
      if (entry) {
        entry.count += 1
        if (m.from.email === ME.email) entry.written = true
      } else {
        counts.set(a.email, { addr: a, count: 1, written: m.from.email === ME.email })
      }
    }
  }
  return [...counts.entries()]
    .filter(([email, entry]) => !isUnmonitoredAddress(email, entry.written))
    .map(([, entry]) => entry)
    .sort((a, b) => Number(b.written) - Number(a.written) || b.count - a.count)
    .slice(0, 8)
    .map((e) => e.addr)
}

// ── Remote images ────────────────────────────────────────────────────

/** The one-off, in-memory grants `allow_remote_images {messageId}` makes --
 *  the standing sender/domain allow-list is `mockRemoteImageSettings`, which
 *  `list_`/`revoke_` read. */
const oneOffImageGrants = new Set<MailMessageId>()

export function mockAllowRemoteImagesOnce(messageId: MailMessageId): void {
  oneOffImageGrants.add(messageId)
}

export function mockRemoteImagesAllowedOnce(messageId: MailMessageId): boolean {
  return oneOffImageGrants.has(messageId)
}

// Established companies. The real thing asks a model once about each sender
// domain and keeps the answer; here the "model" recognises these, so a
// newsletter from one shows its pictures and one from another does not.
const RECOGNISED_COMPANIES = [
  'economist.example.com',
  'amazon.example.com',
  'nationalrail.example.com',
  'stripe.example.com',
]
/** The companies the mock has already recognised, so Settings has one to show
 *  and the Economist's newsletters open with their pictures. */
const companiesKnown = new Set<string>(['economist.example.com'])
/** Companies the person said no to; nothing brings them back. */
const companiesRefused = new Set<string>()
let automaticImages = true

export function mockAutomaticImages(): boolean {
  return automaticImages
}

export function mockSetAutomaticImages(on: boolean): void {
  automaticImages = on
}

export function mockCompanies(): string[] {
  return [...companiesKnown].filter((d) => !companiesRefused.has(d)).sort()
}

/** The person took a company back: a "no" no model replaces. */
export function mockRefuseCompany(domain: string): void {
  companiesKnown.delete(domain)
  companiesRefused.add(domain)
}

/** The person allowed the whole domain again, which clears their "no". */
export function mockForgiveCompany(domain: string): void {
  companiesRefused.delete(domain)
}

/** Whether the pictures of a message from an established company may load:
 *  the same answer `vouch_for_sender` gives, judging the sender on the way. */
export function mockVouchForSender(messageId: MailMessageId): boolean {
  if (!automaticImages) return false
  const from = seed.messages.get(messageId)?.from.email ?? ''
  const domain = from.split('@')[1]?.toLowerCase()
  if (!domain || companiesRefused.has(domain)) return false
  if (RECOGNISED_COMPANIES.includes(domain)) companiesKnown.add(domain)
  return companiesKnown.has(domain)
}

export type { RemoteImageSettings }

// ── Unsubscribing and re-filing senders ──────────────────────────────
//
// The rules `jatayu_core::mail::unsubscribe` and the service's
// `mail::unsubscribe` keep, over the seed's headers (`NEWSLETTERS`,
// `GITHUB_LIST`): one click when offered with an https link, then an email,
// then a page left for the person to open. Nothing is sent anywhere; a
// sender "asked" has `askedAt` stamped on the message used, as the real
// command stamps it, so Quick Cleanup and the thread say so afterwards.

/** One way out of a list, as `ListUnsubscribe::method` would take it: `to`
 *  is where it goes, for a person to read, and `url` the page or POST
 *  address when there is one. */
interface Way {
  via: UnsubscribeVia
  to: string
  url?: string
}

/** The host a link is on, or `''` for one that does not parse. */
function hostOf(link: string): string {
  try {
    return new URL(link).hostname
  } catch {
    return ''
  }
}

/** The first https link, or with `plain` the first http one when there is
 *  no https -- `web_link` in `jatayu_core::mail::unsubscribe`. */
function webLinkOf(header: ListUnsubscribe, plain: boolean): string | undefined {
  const links = header.links ?? []
  const secure = links.find((l) => l.startsWith('https://'))
  return secure ?? (plain ? links.find((l) => l.startsWith('http://')) : undefined)
}

/** The one address a header's first usable `mailto:` link writes to. Any
 *  `to`, `cc` or `bcc` in the link is ignored, as the real reading ignores
 *  them. */
function mailtoOf(header: ListUnsubscribe): string | undefined {
  for (const link of header.links ?? []) {
    if (!link.startsWith('mailto:')) continue
    let to = ''
    try {
      to = decodeURIComponent(link.slice('mailto:'.length).split('?')[0] ?? '')
    } catch {
      continue
    }
    const first = to.split(',')[0]?.trim().toLowerCase()
    if (first && first.includes('@')) return first
  }
  return undefined
}

/** How `header` would be used, best first, or `null` when it names no way
 *  out at all. One click needs an https link to POST to; a page may be
 *  plain http. */
function unsubscribeWay(header: ListUnsubscribe | null | undefined): Way | null {
  if (!header) return null
  const secure = webLinkOf(header, false)
  if (header.oneClick && secure) return { via: 'oneClick', to: hostOf(secure), url: secure }
  const address = mailtoOf(header)
  if (address) return { via: 'mail', to: address }
  const page = webLinkOf(header, true)
  if (page) return { via: 'web', to: hostOf(page), url: page }
  return null
}

/** A message whose header offers a way out, with both to hand. */
interface Usable {
  message: MailMessage
  header: ListUnsubscribe
  way: Way
}

/** `m`, when its header offers a way out. */
function withWay(m: MailMessage): Usable | null {
  const header = m.unsubscribe
  const way = unsubscribeWay(header)
  return header && way ? { message: m, header, way } : null
}

/** `threadId`'s messages from anybody but the person, drafts left out,
 *  newest first: the ones an unsubscribe can be about. */
function othersNewestFirst(threadId: ThreadId): MailMessage[] {
  return messagesOf(threadId)
    .filter((m) => !m.flags.draft && !OWN.has(m.from.email.toLowerCase()))
    .reverse()
}

/** `unsubscribe_offer {thread}`: what unsubscribing from the thread's
 *  sender would do -- the newest message in it, not a draft and not the
 *  person's own, whose header offers a way out -- or `null` when none
 *  does. */
export function mockUnsubscribeOffer(id: ThreadId): UnsubscribeOffer | null {
  // An unknown thread is an error, as it is to every other thread command.
  thread(id)
  for (const m of othersNewestFirst(id)) {
    const found = withWay(m)
    if (!found) continue
    const email = m.from.email.toLowerCase()
    return {
      message: m.id,
      account: m.accountId,
      email,
      name: m.from.name || email,
      via: found.way.via,
      to: found.way.to,
      ...(found.header.askedAt ? { askedAt: found.header.askedAt } : {}),
    }
  }
  return null
}

/**
 * `unsubscribe {threads, senders}`: one outcome per (account, sender), as
 * the service's `targets_in_threads` groups them. With `senders`, only
 * their messages count, each one sender however many threads it wrote in;
 * without, each thread names one sender -- the newest message, not a draft
 * and not the person's own, that offers a way out, or failing that the
 * newest such message at all, which is then told it named none.
 *
 * One click and an email always "work" here, and stamp `askedAt` on the
 * message used; a page is handed back to open, unasked. Senders asked come
 * first and senders who named no way out after, each by name, in the real
 * command's order.
 * No change is raised: the real one is this window's own write, which its
 * live router ignores.
 */
export function mockUnsubscribe(
  threads: ThreadId[],
  senders: string[] | null,
): UnsubscribeOutcome[] {
  const only = senders ? new Set(senders.map((s) => s.trim().toLowerCase())) : null
  /** By account and sender, the messages that might say how to leave. */
  const groups = new Map<string, MailMessage[]>()
  const add = (m: MailMessage) => {
    const key = `${m.accountId}\n${m.from.email.toLowerCase()}`
    groups.set(key, [...(groups.get(key) ?? []), m])
  }
  for (const id of new Set(threads)) {
    const others = othersNewestFirst(id)
    if (only) {
      for (const m of others) if (only.has(m.from.email.toLowerCase())) add(m)
    } else {
      const named = others.find((m) => withWay(m)) ?? others[0]
      if (named) add(named)
    }
  }

  const now = new Date().toISOString()
  const asked: UnsubscribeOutcome[] = []
  const unoffered: UnsubscribeOutcome[] = []
  for (const list of groups.values()) {
    list.sort((a, b) => b.date.localeCompare(a.date))
    const newest = list[0]
    if (!newest) continue
    const email = newest.from.email.toLowerCase()
    const found = list.map(withWay).find((w) => w !== null)
    if (!found) {
      unoffered.push({
        account: newest.accountId,
        email,
        name: newest.from.name || email,
        done: false,
        error: 'their mail names no way to unsubscribe',
      })
      continue
    }
    const { message, header, way } = found
    const who = { account: message.accountId, email, name: message.from.name || email }
    if (way.via === 'web') {
      // Opening a page is not asking: what happens there is the person's.
      asked.push({ ...who, via: 'web', done: false, url: way.url ?? null })
      continue
    }
    message.unsubscribe = { ...header, askedAt: now }
    asked.push({ ...who, via: way.via, done: true })
  }
  const order = (a: UnsubscribeOutcome, b: UnsubscribeOutcome) =>
    a.name.toLowerCase().localeCompare(b.name.toLowerCase()) ||
    a.email.localeCompare(b.email) ||
    a.account.localeCompare(b.account)
  return [...asked.sort(order), ...unoffered.sort(order)]
}

/**
 * `sender_mail {senders}`: every thread from each sender in their account, in
 * every mailbox but Trash and Spam, split into what moves and what stays
 * because the person wrote in it or starred it -- newest threads first, with
 * the newest display name and how unsubscribing would go.
 */
export function mockSenderMail(senders: SenderRef[]): SenderMail[] {
  const excluded = new Set(
    mailboxes.filter((m) => m.role === 'trash' || m.role === 'spam').map((m) => m.id),
  )
  const out: SenderMail[] = []
  const seen = new Set<string>()
  for (const ref of senders) {
    const email = ref.email.trim().toLowerCase()
    const key = `${ref.account}\n${email}`
    if (seen.has(key)) continue
    seen.add(key)
    const theirs: MailMessage[] = []
    const remove: { id: ThreadId; date: string }[] = []
    const inbox: { id: ThreadId; date: string }[] = []
    let kept = 0
    for (const t of seed.threads) {
      if (t.accountId !== ref.account) continue
      const filed = seed.threadMailboxes.get(t.id) ?? []
      if (!filed.some((id) => !excluded.has(id))) continue
      const msgs = messagesOf(t.id)
      const fromThem = msgs.filter(
        (m) =>
          !m.flags.draft &&
          m.from.email.trim().toLowerCase() === email &&
          filed.some((id) => !excluded.has(id)),
      )
      if (fromThem.length === 0) continue
      theirs.push(...fromThem)
      if (homeInRole(t, 'inbox') && t.snoozedUntil == null) {
        inbox.push({ id: t.id, date: t.lastDate })
      }
      const wrote = msgs.some((m) => !m.flags.draft && OWN.has(m.from.email.toLowerCase()))
      if (wrote || t.starred) kept += 1
      else remove.push({ id: t.id, date: t.lastDate })
    }
    theirs.sort((a, b) => b.date.localeCompare(a.date))
    const named = theirs.find((m) => m.from.name.trim())
    let unsubscribe: UnsubscribeVia | null = null
    for (const m of theirs) {
      const way = unsubscribeWay(m.unsubscribe)
      if (way) {
        unsubscribe = way.via
        break
      }
    }
    remove.sort((a, b) => b.date.localeCompare(a.date))
    inbox.sort((a, b) => b.date.localeCompare(a.date))
    out.push({
      account: ref.account,
      email,
      ...(named ? { name: named.from.name.trim() } : {}),
      threads: remove.slice(0, 20_000).map((r) => r.id),
      kept,
      inbox: inbox.map((r) => r.id),
      ...(unsubscribe ? { unsubscribe } : {}),
    })
  }
  return out
}

/**
 * `set_sender_category {senders, category}`: every message from each
 * (account, sender) filed under `category`, and every thread whose newest
 * message from somebody else is theirs moved there with it -- as
 * `mockSetThreadCategory` moves one, the model's own label dropped, since a
 * person filed it. Answers how many messages are from them.
 */
export function mockSetSenderCategory(senders: SenderRef[], category: MailCategory): number {
  const named = new Set(senders.map((s) => `${s.account}\n${s.email.trim().toLowerCase()}`))
  const theirs = (m: MailMessage) => named.has(`${m.accountId}\n${m.from.email.toLowerCase()}`)
  let moved = 0
  for (const m of seed.messages.values()) {
    if (m.flags.draft || !theirs(m)) continue
    m.category = category
    moved += 1
  }
  for (const t of seed.threads) {
    const newest = othersNewestFirst(t.id)[0]
    if (newest && theirs(newest)) Object.assign(t, { category, sortedAs: null })
  }
  return moved
}

// ── The Screener ────────────────────────────────────────────────────────

interface MockWaiting {
  account: AccountId
  email: string
  name: string | null
  reason: ScreenerWaitReason
  since: string
  letThrough: boolean
}

const mockScreenerState: {
  on: boolean
  letUrgentThrough: boolean
  publicDomains: { added: string[]; removed: string[] }
  waiting: MockWaiting[]
  /** By address or domain, as `jatayu_core::mail::Screener::block`. */
  blocked: BlockedSender[]
  allowed: Set<string>
} = {
  on: false,
  letUrgentThrough: true,
  publicDomains: { added: [], removed: [] },
  waiting: [],
  blocked: [{ kind: 'domain', value: 'casino-royal.click', at: iso(24 * 40), spam: true }],
  allowed: new Set(),
}
let mockScreenerSeeded = false

function mockOrganisation(email: string): string | null {
  const domain = email.trim().toLowerCase().split('@')[1] ?? null
  if (!domain) return null
  if (/^(gmail|googlemail|outlook|hotmail|yahoo|icloud)\./.test(domain)) return null
  // The seed's own `x.example.com` are organisations each; anywhere else a
  // subdomain is its domain's.
  return domain.endsWith('.example.com') ? domain : domain.split('.').slice(-2).join('.')
}

function mockDecided(email: string): 'allow' | 'block' | null {
  if (mockScreenerState.allowed.has(email)) return 'allow'
  const org = mockOrganisation(email)
  return mockScreenerState.blocked.some((b) => b.value === (b.kind === 'domain' ? org : email))
    ? 'block'
    : null
}

/** Where the people the person has written to are. */
function mockKnownOrganisations(): Set<string> {
  const known = new Set<string>()
  for (const t of seed.threads) {
    for (const m of messagesOf(t.id)) {
      if (!OWN.has(m.from.email.toLowerCase())) continue
      for (const to of m.to) {
        const org = mockOrganisation(to.email.toLowerCase())
        if (org) known.add(org)
      }
    }
  }
  return known
}

/** The blocks the last ones were made over, for an Undo to put back. */
let mockBlockedBefore: BlockedSender[] = []

/** `block_senders`: the moves of what the Screener held from them. */
export function mockBlockSenders(addresses: string[], domains: string[], spam = false): Op[] {
  const named: BlockedSender[] = [
    ...addresses.map((value) => ({ kind: 'address' as const, value: value.toLowerCase() })),
    ...domains.map((value) => ({ kind: 'domain' as const, value: value.toLowerCase() })),
  ].map((b) => ({ ...b, at: new Date().toISOString(), spam }))
  if (named.some((b) => OWN.has(b.value))) {
    throw new VaultError('invalid', 'that is your own address')
  }
  const again = (b: BlockedSender) => named.some((n) => n.kind === b.kind && n.value === b.value)
  mockBlockedBefore = mockScreenerState.blocked.filter(again)
  mockUnblockSenders(addresses, domains)
  mockScreenerState.blocked = [...named, ...mockScreenerState.blocked]
  return []
}

/** `unblock_senders`: with `undo`, whoever was blocked before still is. */
export function mockUnblockSenders(addresses: string[], domains: string[], undo = false): void {
  const gone = new Set([
    ...addresses.map((a) => `address ${a.toLowerCase()}`),
    ...domains.map((d) => `domain ${d.toLowerCase()}`),
  ])
  mockScreenerState.blocked = mockScreenerState.blocked.filter(
    (b) => !gone.has(`${b.kind} ${b.value}`),
  )
  if (!undo) return
  const back = mockBlockedBefore.filter((b) => gone.has(`${b.kind} ${b.value}`))
  mockScreenerState.blocked = [...back, ...mockScreenerState.blocked]
}

/** Who waits in the Screener, but for whoever was blocked since. */
function mockUndecided(): MockWaiting[] {
  return mockScreenerState.waiting.filter((w) => mockDecided(w.email.toLowerCase()) !== 'block')
}

function seedMockScreenerWaiting(): void {
  mockScreenerSeeded = true
  const seen = new Set<string>()
  for (const t of seed.threads) {
    const filed = seed.threadMailboxes.get(t.id) ?? []
    if (!filed.some((id) => mailboxes.find((m) => m.id === id)?.role === 'inbox')) continue
    const newest = [...messagesOf(t.id)]
      .reverse()
      .find((m) => !m.flags.draft && !OWN.has(m.from.email.toLowerCase()))
    if (!newest) continue
    const email = newest.from.email.trim().toLowerCase()
    const key = `${t.accountId}\n${email}`
    if (seen.has(key)) continue
    seen.add(key)
    const index = mockScreenerState.waiting.length
    mockScreenerState.waiting.push({
      account: t.accountId,
      email,
      name: newest.from.name || null,
      // One of each kind of waiting sender the cards are built for: a new
      // sender, one whose address has an organisation, one let through as
      // urgent, and one the weekly look stopped reading.
      reason:
        index === 3
          ? {
              faded: {
                received: 34,
                opened: 1,
                days: 90,
                spike: false,
                unopenedIssues: 6,
              },
            }
          : 'new',
      since: iso(26 + index * 24),
      letThrough: index === 2,
    })
    if (mockScreenerState.waiting.length >= 4) break
  }
}

function screenerWaiting(email: string, account: AccountId): ThreadId[] {
  const key = email.trim().toLowerCase()
  const matching = seed.threads
    .filter((t) => t.accountId === account)
    .map((t) => ({ t, msgs: messagesOf(t.id) }))
    .filter(({ msgs }) => {
      const newest = [...msgs]
        .reverse()
        .find((m) => !m.flags.draft && !OWN.has(m.from.email.toLowerCase()))
      return newest?.from.email.trim().toLowerCase() === key
    })
  return matching.map(({ t }) => t.id)
}

/** `screener` and `screener_count`: settings and waiting senders. */
export function mockScreener(): ScreenerView {
  if (!mockScreenerSeeded) seedMockScreenerWaiting()
  const waiting: ScreenerWaiting[] = mockUndecided().map((w) => {
    const ids = screenerWaiting(w.email, w.account)
    const threads = ids
      .map((id) => seed.threads.find((t) => t.id === id))
      .filter((t): t is Thread => t !== undefined)
      .sort((a, b) => b.lastDate.localeCompare(a.lastDate))
    const email = w.email.toLowerCase()
    const org = mockOrganisation(email)
    return {
      account: w.account,
      email,
      name: w.name,
      organisation: org,
      reason: w.reason,
      since: w.since,
      letThrough: w.letThrough,
      count: threads.length,
      threads: threads.slice(0, 3).map((t) => ({
        id: t.id,
        subject: t.subject,
        snippet: t.snippet,
        date: t.lastDate,
      })),
    }
  })
  return {
    on: mockScreenerState.on,
    letUrgentThrough: mockScreenerState.letUrgentThrough,
    publicDomains: {
      builtIn: ['gmail.com', 'icloud.com', 'outlook.com', 'yahoo.com', 'yahoo.*'],
      ...structuredClone(mockScreenerState.publicDomains),
    },
    waiting,
    blocked: structuredClone(mockScreenerState.blocked),
  }
}

export function mockScreenerCount(): number {
  if (!mockScreenerSeeded) seedMockScreenerWaiting()
  return mockUndecided().length
}

/** `set_screener`: change the settings given and nothing else. */
export function mockSetScreener(args: SetScreenerArgs): void {
  if (args.on != null) {
    if (args.on && !mockScreenerState.on) {
      mockScreenerState.on = true
    }
    mockScreenerState.on = args.on
  }
  if (args.letUrgentThrough != null) mockScreenerState.letUrgentThrough = args.letUrgentThrough
  if (args.publicDomainsAdded != null) {
    mockScreenerState.publicDomains.added = args.publicDomainsAdded.map((d) =>
      d.trim().replace(/\.$/, '').toLowerCase(),
    )
  }
  if (args.publicDomainsRemoved != null) {
    mockScreenerState.publicDomains.removed = args.publicDomainsRemoved.map((d) =>
      d.trim().replace(/\.$/, '').toLowerCase(),
    )
  }
}

/** `screen_sender`: decide about one waiting sender. */
export function mockScreenSender(args: ScreenSenderArgs): void {
  const email = args.email.trim().toLowerCase()
  const org = mockOrganisation(email)
  mockScreenerState.waiting = mockScreenerState.waiting.filter((w) => {
    if (w.account !== args.account) return true
    if (args.verdict === 'allowOrganisation') {
      return !org || mockOrganisation(w.email) !== org
    }
    return w.email.toLowerCase() !== email
  })
  if (args.verdict === 'block') {
    mockBlockSenders([email], [])
    const ids = screenerWaiting(email, args.account)
    for (const t of seed.threads) {
      if (ids.includes(t.id)) {
        seed.threadMailboxes.set(t.id, [mailboxId(t.accountId, 'trash')])
      }
    }
  }
  if (args.verdict === 'allow' && args.category) {
    const category = args.category
    const ids = new Set(screenerWaiting(email, args.account))
    for (const t of seed.threads) {
      if (ids.has(t.id)) {
        Object.assign(t, { sortedAs: { category, message: '', by: 'person' } })
      }
    }
  }
}

// ── The mail home ───────────────────────────────────────────────────────

const mockHomeDismissed = new Map<string, string>()

function homeDayKey(at: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`
}

function homeDismissed(id: string): boolean {
  const at = mockHomeDismissed.get(id)
  if (!at) return false
  return Date.now() - Date.parse(at) < 30 * 86_400_000
}

/** `dismiss_mail_recommendation`: put one suggestion away for thirty days. */
export function mockDismissMailRecommendation(id: string): void {
  mockHomeDismissed.set(id, new Date().toISOString())
}

function homeInRole(t: Thread, role: MailboxRole): boolean {
  return (seed.threadMailboxes.get(t.id) ?? []).some(
    (id) => mailboxes.find((m) => m.id === id)?.role === role,
  )
}

/** `mail_home`: counts, the last fortnight, noisy senders, suggestions and
 *  what is worth a look -- computed from the mock's seed the way the service
 *  computes it from a vault. */
export function mockMailHome(accounts?: AccountId[] | null): MailHome {
  const scope = accounts && accounts.length > 0 ? new Set(accounts) : null
  const inScope = (id: AccountId) => !scope || scope.has(id)

  const followUps = mockFollowUps(null).threads.filter((t) => inScope(t.accountId))
  const replies = followUps.filter((t) => t.followUp?.kind === 'reply').length
  const nudges = followUps.filter((t) => t.followUp?.kind === 'nudge').length
  const invites = mockMailInvites(null).threads.filter((t) => inScope(t.accountId))
  const screener = mockScreener()
  const screenerCount = screener.waiting.filter((w) => inScope(w.account)).length

  const inbox = seed.threads.filter(
    (t) => inScope(t.accountId) && homeInRole(t, 'inbox') && t.snoozedUntil == null,
  )
  const inboxThreads = inbox.length
  const inboxUnread = inbox.filter((t) => t.unreadCount > 0).length

  const now = new Date()
  const dates: string[] = []
  for (let back = 13; back >= 0; back--) {
    const at = new Date(now)
    at.setDate(now.getDate() - back)
    dates.push(homeDayKey(at))
  }
  const dayIndex = new Map(dates.map((d, i) => [d, i]))
  const days: HomeDay[] = dates.map((date) => ({ date, personal: 0, bulk: 0 }))
  for (const t of inbox) {
    const cat = mockSorting.categories.find((c) => c.id === mockCategoryOf(t))
    const personal = cat?.treatAs === 'priority' || cat?.treatAs === 'important'
    for (const m of messagesOf(t.id)) {
      if (m.flags.draft || OWN.has(m.from.email.toLowerCase())) continue
      const at = dayIndex.get(homeDayKey(new Date(m.date)))
      if (at === undefined) continue
      if (personal) days[at]!.personal += 1
      else days[at]!.bulk += 1
    }
  }

  const weekAgo = new Date(Date.now() - 7 * 86_400_000).toISOString()
  const tallies = new Map<
    string,
    {
      account: AccountId
      email: string
      name: string
      count: number
      opened: number
      threads: Set<ThreadId>
      ignored: boolean
      newest?: MailMessage
    }
  >()
  const inInbox = new Set(inbox.map((t) => t.id))
  for (const m of seed.messages.values()) {
    if (m.date < weekAgo || m.flags.draft || OWN.has(m.from.email.toLowerCase())) continue
    // As the service: what has left the Inbox was dealt with.
    if (!inInbox.has(m.threadId)) continue
    // As the service: personal mail is never noise.
    if (m.category === 'priority' || m.category === 'important') continue
    const email = m.from.email.toLowerCase()
    const key = `${m.accountId}\n${email}`
    if (mockDecided(email) === 'block') continue
    const away = mockHomeDismissed.get(`noisy:${m.accountId}:${email}`)
    if (away && m.date <= away) continue
    const asked = m.unsubscribe?.askedAt
    if (asked && Date.parse(m.date) <= Date.parse(asked) + 3 * 86_400_000) continue
    const row = tallies.get(key) ?? {
      account: m.accountId,
      email,
      name: '',
      count: 0,
      opened: 0,
      threads: new Set<ThreadId>(),
      ignored: !!asked,
    }
    row.count += 1
    row.threads.add(m.threadId)
    if (m.flags.seen) row.opened += 1
    if (m.from.name.trim() && (!row.newest || m.date >= row.newest.date))
      row.name = m.from.name.trim()
    if (!row.newest || m.date >= row.newest.date) row.newest = m
    tallies.set(key, row)
  }
  const noisy = [...tallies.values()]
    .sort((a, b) => b.count - a.count || a.email.localeCompare(b.email))
    .slice(0, 12)
    .map((row) => ({
      account: row.account,
      email: row.email,
      name: row.name || row.email,
      count: row.count,
      opened: row.opened,
      unsubscribe: unsubscribeWay(row.newest?.unsubscribe)?.via ?? null,
      threads: [...row.threads],
      ...(row.ignored ? { ignoredUnsubscribe: true } : {}),
    }))

  const todayKey = homeDayKey(now)
  const runs = mockTidyRuns()
    .filter((r) => !r.undone)
    .sort((a, b) => b.at.localeCompare(a.at))
  const tidiedToday = runs
    .filter((r) => homeDayKey(new Date(r.at)) === todayKey)
    .reduce((sum, r) => sum + r.count, 0)

  const sevenBefore = new Date(Date.now() - 7 * 86_400_000).toISOString()
  const recommendations: MailRecommendation[] = []
  for (const category of mockSorting.categories) {
    if (
      category.treatAs !== 'promotion' &&
      category.treatAs !== 'newsletter' &&
      category.treatAs !== 'notification'
    )
      continue
    if (category.settings?.archiveAfterDays != null) continue
    const count = inbox.filter(
      (t) => mockCategoryOf(t) === category.id && t.lastDate < sevenBefore,
    ).length
    if (count >= 20) {
      recommendations.push({
        id: `archiveOld:${category.id}`,
        kind: { type: 'archiveOld', category: category.id, name: category.name, count, days: 7 },
      })
    }
  }
  const archiveAnswered = mockSorting.invites?.archiveAnswered ?? true
  const inviteCount = inbox.filter((t) => {
    const invite = t.invite
    if (!invite) return false
    if (invite.method === 'cancel') return true
    const end = invite.allDay
      ? Math.max(Date.parse(invite.end), Date.parse(invite.start) + 86_400_000)
      : Date.parse(invite.end)
    if (Date.now() > end + 86_400_000) return true
    const answered =
      invite.myResponse === 'accepted' ||
      invite.myResponse === 'tentative' ||
      invite.myResponse === 'declined'
    return !archiveAnswered && answered
  }).length
  if (inviteCount > 0) {
    recommendations.push({
      id: 'archiveInvites',
      kind: { type: 'archiveInvites', count: inviteCount },
    })
  }
  if (!screener.on) {
    recommendations.push({ id: 'turnOnScreener', kind: { type: 'turnOnScreener' } })
  }
  const shownRecommendations = recommendations.filter((r) => !homeDismissed(r.id)).slice(0, 4)

  const lookBefore = new Date(Date.now() - 3 * 86_400_000).toISOString()
  const waiting = new Set<ThreadId>([
    ...invites.map((t) => t.id),
    ...followUps.filter((t) => t.followUp?.kind === 'reply').map((t) => t.id),
  ])
  const worthALook: MailHomeThread[] = inbox
    .filter((t) => {
      if (t.unreadCount <= 0 || t.lastDate < lookBefore || waiting.has(t.id)) return false
      const cat = mockSorting.categories.find((c) => c.id === mockCategoryOf(t))
      return cat?.treatAs === 'priority' || cat?.treatAs === 'important'
    })
    .sort((a, b) => b.lastDate.localeCompare(a.lastDate))
    .slice(0, 5)
    .map((t) => {
      const newest = [...messagesOf(t.id)]
        .reverse()
        .find((m) => !m.flags.draft && !OWN.has(m.from.email.toLowerCase()))
      return {
        id: t.id,
        account: t.accountId,
        subject: t.subject,
        from: newest?.from ?? t.participants[0] ?? ME,
        date: t.lastDate,
      }
    })

  return {
    counts: {
      replies,
      nudges,
      invites: invites.length,
      screener: screenerCount,
      inboxThreads,
      inboxUnread,
    },
    days,
    noisy,
    tidied: { today: tidiedToday, lastRun: tidiedToday > 0 ? (runs[0]?.id ?? null) : null },
    recommendations: shownRecommendations,
    worthALook,
  }
}

/** What every mail sorting command answers. */
function mailSortingView(): MailSortingView {
  const d = modelSettings.decision
  return {
    sorting: mockMailSorting(),
    decisionModel: !d
      ? null
      : d.api === 'local'
        ? `${d.model.trim().replace(/^d3/, 'd3-').toLowerCase()} on this computer`
        : `${d.model.trim()} at ${mockDecisionEndpoint(d)}`,
    older: mockOlderSortViews(),
    followUps: mockFollowUpStatus(),
  }
}

/** Follow-ups as `mailfollowup::status` reports them: on the decision model
 *  when one is switched on, else on Small, and an account with sorting off
 *  left out by name. */
function mockFollowUpStatus(): FollowUpStatus {
  const model = modelSettings.decision ? 'decision' : modelSettings.small ? 'small' : null
  const lookedAt = new Date(Date.now() - 3 * 60_000).toISOString()
  return {
    model,
    blocked:
      model === null
        ? 'No model can read mail for follow-ups: turn on a Sorting model or the Fast model in Settings → Models.'
        : null,
    accounts: accounts
      .filter((a) => a.services.mail)
      .map((a) =>
        a.mailAi?.categorize
          ? {
              accountId: a.id,
              blocked: null,
              lookedAt: model ? lookedAt : null,
              fullLookAt: model ? lookedAt : null,
              asked: model ? 9 : 0,
              found: model ? 2 : 0,
              marked: model ? 41 : 0,
              waitingForSorting: 0,
              waitingForTurn: 0,
              error: null,
            }
          : {
              accountId: a.id,
              blocked: `${a.address} isn’t sorted by AI. Turn it on in Settings → AI features → Mail.`,
              lookedAt: null,
              fullLookAt: null,
              asked: 0,
              found: 0,
              marked: 0,
              waitingForSorting: 0,
              waitingForTurn: 0,
              error: null,
            },
      ),
  }
}

/** The standing remote-image allow-list -- see `allow_remote_images` and its
 * two siblings, below. The per-message one-off grant those commands can
 * also express is session state on the real backend
 * (`Service::remote_image_once`) and has no mock equivalent to persist: it
 * is accepted and simply not remembered, which is a harmless difference --
 * nothing in the mock UI reopens a "session" to notice. */
const mockRemoteImageSettings: Omit<RemoteImageSettings, 'automatic'> = {
  senders: [],
  domains: [],
}

export const MOCK_MAIL_COMMANDS: ReadonlySet<string> = new Set([
  'mail_activity',
  'list_mailboxes',
  'list_threads',
  'list_threads_across',
  'threads_listed',
  'sender_mail',
  'inbox_senders',
  'get_thread',
  'thread_of_message',
  'category_counts',
  'sort_counts',
  'mail_unread_badges',
  'mail_follow_ups',
  'mail_invites',
  'dismiss_follow_up',
  'mail_home',
  'dismiss_mail_recommendation',
  'fetch_attachment',
  'preview_attachment',
  'mark_read',
  'mark_unread',
  'star',
  'unstar',
  'archive',
  'trash',
  'mark_spam',
  'not_spam',
  'undo_moves',
  'delete_forever',
  'empty_mailbox',
  'move_to_mailbox',
  'label',
  'unlabel',
  'snooze',
  'unsnooze',
  'set_thread_category',
  'file_threads',
  'set_sender_category',
  'unsubscribe_offer',
  'unsubscribe',
  'summarize_thread',
  'set_thread_priority',
  'scheduled_sends',
  'outbox',
  'needs_reply',
  'suggest_replies',
  'draft_with_ai',
  'check_draft',
  'improve_writing',
  'respond_to_invite',
  'recategorize_mail',
  'mail_writing',
  'save_mail_writing',
  'voice_learning',
  'save_voice_learning',
  'learn_from_replies',
  'mail_sorting',
  'save_mail_sorting',
  'tidy_runs',
  'undo_tidy',
  'preview_category',
  'screener',
  'screener_count',
  'set_screener',
  'block_senders',
  'unblock_senders',
  'screen_sender',
  'sort_older_mail',
  'stop_sorting_older_mail',
  'mail_actions_by_origin',
  'list_drafts',
  'new_draft',
  'save_draft',
  'discard_draft',
  'restore_draft',
  'edit_thread_draft',
  'delete_thread_draft',
  'send_draft',
  'undo_send',
  'stop_send',
  'move_draft',
  'allow_remote_images',
  'search_mail',
  'suggest_addresses',
  'list_remote_image_allowances',
  'set_automatic_remote_images',
  'vouch_for_sender',
  'revoke_remote_image_allowance',
])

/** Answers the commands above, as the service would. */
export async function mockMailCommands(
  cmd: string,
  args: Record<string, unknown>,
): Promise<unknown> {
  switch (cmd) {
    case 'mail_activity':
      return mockMailActivity(str(args.from), str(args.to))

    // ── Mail ────────────────────────────────────────────────────────
    //
    // Reconciled against `crates/jatayu-service/src/domains/mail.rs`:
    // every batch action below takes `threads: ThreadId[]`, not a single
    // `id`, and answers the `Op[]` it enqueued. Two names are not in
    // `surface.json` at all -- `respond_to_invite` (i) and
    // `set_thread_category`/`summarize_thread` (p) -- marked the same way
    // `mail-api.ts` marks its own stand-ins for them.

    case 'list_mailboxes':
      return mockListMailboxes(str(args.account))

    case 'list_threads':
      return mockListThreads(
        str(args.mailbox),
        args.filter as ThreadFilter | undefined,
        args.cursor as string | null | undefined,
        args.limit as number | null | undefined,
      )

    case 'list_threads_across':
      return mockListThreadsAcross(
        strArray(args.mailboxes),
        args.filter as ThreadFilter | undefined,
        args.cursor as string | null | undefined,
        args.limit as number | null | undefined,
      )

    case 'threads_listed':
      return mockThreadsListed(
        strArray(args.mailboxes),
        args.filter as ThreadFilter | undefined,
        strArray(args.threads),
      )

    case 'sender_mail':
      return mockSenderMail(Array.isArray(args.senders) ? (args.senders as SenderRef[]) : [])

    case 'inbox_senders':
      return mockInboxSenders({
        days: typeof args.days === 'number' ? args.days : null,
        accounts: Array.isArray(args.accounts) ? strArray(args.accounts) : null,
        limit: typeof args.limit === 'number' ? args.limit : null,
        category: typeof args.category === 'string' ? (args.category as MailCategory) : null,
        sortedAs: typeof args.sortedAs === 'string' ? args.sortedAs : null,
        query: typeof args.query === 'string' ? args.query : null,
        olderThanDays: typeof args.olderThanDays === 'number' ? args.olderThanDays : null,
        history: args.history === true,
      })

    case 'get_thread':
      return mockGetThread(str(args.id))

    case 'thread_of_message': {
      const message = seed.messages.get(str(args.id))
      if (!message) throw new VaultError('not_found', 'no such message')
      return message.threadId
    }

    case 'category_counts':
      return mockCategoryCounts(str(args.mailbox))

    case 'sort_counts':
      return mockSortCounts(str(args.mailbox))

    case 'mail_unread_badges':
      return mockUnreadBadges((args.targets ?? []) as UnreadTarget[])

    // ── Follow-ups at the top of the Inbox ────────────────────────────────

    case 'mail_follow_ups':
      return mockFollowUps(args.account == null ? null : str(args.account))

    case 'mail_invites':
      return mockMailInvites(args.account == null ? null : str(args.account))

    case 'dismiss_follow_up':
      mockDismissFollowUp(str(args.id))
      return undefined

    case 'mail_home':
      return mockMailHome(args.accounts == null ? null : strArray(args.accounts))

    case 'dismiss_mail_recommendation':
      mockDismissMailRecommendation(str(args.id))
      return undefined

    case 'fetch_attachment':
      return mockFetchAttachment(str(args.messageId), Number(args.index))

    case 'preview_attachment':
      return mockPreviewAttachment(str(args.messageId), Number(args.index))

    case 'mark_read':
      return mockMarkRead(strArray(args.threads))

    case 'mark_unread':
      return mockMarkUnread(strArray(args.threads))

    case 'star':
      return mockStar(strArray(args.threads))

    case 'unstar':
      return mockUnstar(strArray(args.threads))

    case 'archive':
      return mockArchive(strArray(args.threads))

    case 'trash':
      return mockTrash(strArray(args.threads))

    case 'mark_spam':
      return mockMarkSpam(strArray(args.threads))

    case 'not_spam':
      return mockNotSpam(strArray(args.threads))

    case 'undo_moves':
      return mockUndoMoves(strArray(args.ops))

    case 'delete_forever':
      return mockDeleteForever(strArray(args.threads), strArray(args.from))

    case 'empty_mailbox':
      return mockEmptyMailbox(str(args.mailbox))

    case 'move_to_mailbox':
      return mockMoveToMailbox(strArray(args.threads), str(args.to))

    case 'label':
      return mockLabel(strArray(args.threads), str(args.label))

    case 'unlabel':
      return mockUnlabel(strArray(args.threads), str(args.label))

    case 'snooze':
      return mockSnooze(strArray(args.threads), str(args.until))

    case 'unsnooze':
      mockUnsnooze(strArray(args.threads))
      return undefined

    // ── The Superhuman layer -- `docs/plans/mail.md` phase 7 ──────────────

    case 'set_thread_category':
      mockSetThreadCategory(strArray(args.threads), args.category as MailCategory)
      return undefined

    case 'file_threads':
      mockFileThreads(
        strArray(args.threads),
        str(args.category),
        str(args.scope) === 'sender' ? 'sender' : 'thread',
        strArray(args.senders),
      )
      return undefined

    case 'set_sender_category':
      return mockSetSenderCategory(
        Array.isArray(args.senders) ? (args.senders as SenderRef[]) : [],
        args.category as MailCategory,
      )

    case 'unsubscribe_offer':
      return mockUnsubscribeOffer(str(args.thread))

    case 'unsubscribe':
      return mockUnsubscribe(
        strArray(args.threads),
        Array.isArray(args.senders) ? strArray(args.senders) : null,
      )

    case 'summarize_thread':
      return mockSummarizeThread(str(args.id))

    // ── Priority, scheduled sends, and writing help ───────────────────────

    case 'set_thread_priority':
      mockSetThreadPriority(strArray(args.threads), Boolean(args.priority))
      return undefined

    case 'scheduled_sends':
      return mockScheduledSends(args.account as string | null | undefined)

    case 'outbox':
      return mockOutbox(args.account as string | null | undefined)

    case 'needs_reply':
      return await mockNeedsReply(str(args.id))

    case 'suggest_replies':
      return await mockSuggestReplies(str(args.id))

    case 'draft_with_ai':
      return await mockDraftWithAi({
        account: str(args.account),
        inReplyTo: args.inReplyTo as string | null | undefined,
        instruction: str(args.instruction),
        currentText: args.currentText as string | null | undefined,
      })

    case 'check_draft':
      return await mockCheckDraft(str(args.id))

    case 'improve_writing':
      return await mockImproveWriting({
        account: str(args.account),
        text: str(args.text),
        mode: str(args.mode) as ImproveMode,
        instruction: args.instruction as string | null | undefined,
      })

    // ── Invitations -- `docs/plans/mail.md` phase 6 ───────────────────────

    case 'respond_to_invite':
      mockRespondToInvite(
        str(args.messageId),
        str(args.response),
        args.comment == null ? undefined : str(args.comment),
      )
      return undefined

    case 'recategorize_mail':
      return mockRecategorizeMail(args.account as string | null | undefined)

    case 'mail_writing':
      return mockMailWriting()

    case 'save_mail_writing':
      mockSaveMailWriting(args.writing as MailWriting)
      return mockMailWriting()

    case 'voice_learning':
      return mockVoiceLearning()

    case 'save_voice_learning':
      return mockSaveVoiceLearning(str(args.notes))

    case 'learn_from_replies': {
      // `learn_now`'s second refusal: nothing it may read.
      if (!accounts.some((a) => a.services.mail && a.mailAi?.writing)) {
        throw new VaultError(
          'forbidden',
          'no account has writing help on, so there are no replies it may read; switch it on under Settings → AI features',
        )
      }
      return await mockLearnFromReplies()
    }

    case 'mail_sorting':
      return mailSortingView()

    case 'save_mail_sorting':
      mockSaveMailSorting(args.sorting as MailSorting)
      return mailSortingView()

    case 'tidy_runs':
      return mockTidyRuns(args.since as string | null | undefined)

    case 'undo_tidy':
      mockUndoTidy(str(args.run))
      return undefined

    case 'preview_category':
      return mockPreviewCategory(args.category as SortCategory)

    case 'screener':
      return mockScreener()

    case 'screener_count':
      return mockScreenerCount()

    case 'set_screener':
      mockSetScreener(args)
      return undefined

    case 'block_senders':
      return mockBlockSenders(strArray(args.addresses), strArray(args.domains), args.spam === true)

    case 'unblock_senders':
      mockUnblockSenders(strArray(args.addresses), strArray(args.domains), args.undo === true)
      return undefined

    case 'screen_sender':
      mockScreenSender({
        account: str(args.account),
        email: str(args.email),
        verdict: str(args.verdict) as ScreenSenderArgs['verdict'],
        category: args.category == null ? null : str(args.category),
        removeAll: args.removeAll === true,
        unsubscribe: args.unsubscribe === true,
      })
      return undefined

    case 'sort_older_mail': {
      if (!modelSettings.decision) {
        throw new VaultError(
          'invalid',
          'Sorting older mail needs a Sorting model. Choose one in Settings → Models.',
        )
      }
      const ack = modelSettingsView().acknowledgement
      const allowed = accounts.filter(
        (a) =>
          a.services.mail &&
          (args.account == null || a.id === args.account) &&
          a.mailAi?.categorize &&
          a.assistantProviderAcknowledged === ack,
      )
      if (allowed.length === 0) {
        throw new VaultError(
          'forbidden',
          'No account lets Jatayu sort its mail. Turn on sorting in Settings → AI features.',
        )
      }
      mockSortOlderMail(
        allowed.map((a) => a.id),
        (args.days as number | null | undefined) ?? null,
        Boolean(args.again),
      )
      return mailSortingView()
    }

    case 'stop_sorting_older_mail':
      mockStopSortingOlderMail(args.account as string | null | undefined)
      return mailSortingView()

    // ── What an agent did with mail -- Settings → Activity and the
    //    assistant's own settings ───────────────────────────────────────

    case 'mail_actions_by_origin':
      return mockMailActionsByOrigin(
        str(args.kind) as MailAgentOriginKind,
        args.limit as number | null | undefined,
        args.cursor as string | null | undefined,
      )

    case 'list_drafts':
      return mockListDrafts(str(args.account))

    case 'new_draft': {
      const account = accounts.find((a) => a.id === args.account)
      const signatureHtml = account ? signatureFor(account, account.address) : ''
      return mockNewDraft({
        ...(args as {
          account: string
          inReplyTo?: string
          forwardOf?: string
          replyAll?: boolean
        }),
        signatureHtml,
      })
    }

    case 'save_draft':
      mockSaveDraft(args.draft as Draft)
      return undefined

    case 'discard_draft':
      mockDiscardDraft(str(args.id))
      return undefined

    case 'restore_draft':
      mockRestoreDraft(str(args.id))
      return undefined

    case 'edit_thread_draft':
      return mockEditThreadDraft()

    case 'delete_thread_draft':
      mockDeleteThreadDraft(args.draft ? str(args.draft) : null)
      return undefined

    case 'send_draft': {
      // `sendAt` (send later) wins over `delaySeconds` (undo send), the same
      // precedence `send_draft` in Rust gives them; neither given falls back
      // to the undo-send window's own default.
      const sendAt = args.sendAt ? new Date(str(args.sendAt)) : null
      const delaySeconds = sendAt
        ? Math.max(1, Math.round((sendAt.getTime() - Date.now()) / 1000))
        : Number(args.delaySeconds ?? 8)
      return mockSendDraft(str(args.id), delaySeconds, sendAt?.toISOString())
    }

    case 'undo_send':
      return mockUndoSend(str(args.draftId))

    case 'stop_send':
      // The mock never retries a send, so there is never one to stop.
      throw new VaultError(
        'invalid',
        'only a send that failed and is waiting to be tried again can be stopped',
      )

    case 'move_draft': {
      const account = accounts.find((a) => a.id === args.account)
      if (!account) throw new VaultError('notFound', 'no such account')
      const wanted = str(args.identity).trim().toLowerCase()
      const identity = [account.address, ...account.identities.map((i) => i.address)].find(
        (a) => a.toLowerCase() === wanted,
      )
      if (!identity) {
        throw new VaultError(
          'invalid',
          `${str(args.identity)} is not an address of ${account.address}`,
        )
      }
      return mockMoveDraft(args.draft as Draft, account.id, identity)
    }

    case 'allow_remote_images': {
      // A one-off grant for one message is the mail view's own affair; a
      // sender or domain joins the standing list. Exactly one of the three
      // is set, per the real command's own contract.
      if (args.messageId) mockAllowRemoteImagesOnce(str(args.messageId))
      if (args.sender) mockRemoteImageSettings.senders.push(str(args.sender))
      if (args.domain) {
        mockRemoteImageSettings.domains.push(str(args.domain))
        mockForgiveCompany(str(args.domain))
      }
      return undefined
    }

    case 'search_mail':
      return mockSearchMail(str(args.query), args.cursor as string | null | undefined)

    case 'suggest_addresses':
      return mockSuggestAddresses(str(args.prefix))

    case 'list_remote_image_allowances': {
      return {
        ...mockRemoteImageSettings,
        automatic: mockAutomaticImages(),
        companies: mockCompanies(),
      }
    }

    case 'set_automatic_remote_images': {
      mockSetAutomaticImages(args.on === true)
      return undefined
    }

    case 'vouch_for_sender': {
      return { allowed: mockVouchForSender(str(args.messageId)) }
    }

    case 'revoke_remote_image_allowance': {
      if (args.sender) {
        mockRemoteImageSettings.senders = mockRemoteImageSettings.senders.filter(
          (s) => s !== args.sender,
        )
      }
      if (args.domain) {
        mockRemoteImageSettings.domains = mockRemoteImageSettings.domains.filter(
          (d) => d !== args.domain,
        )
        mockRefuseCompany(str(args.domain))
      }
      return undefined
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

// State for the Overview: the page you arrange yourself.
//
// The odd one out among the app stores, and more so than it used to be.
// Every other app owns records and shows them. This one owns *no records at
// all* — the areas and goals it used to hold are edited in Settings and in
// the todo app now — and spends its whole life asking the other domains what
// happened, on behalf of whatever widgets somebody has put on the page.
//
// That shapes everything here:
//
//   1. Only what is on the page is fetched. Every widget declares what it
//      needs (`dashboard.ts`), the needs are unioned, and nothing else is
//      asked for. A page of three stat tiles costs three counts; the same
//      page with a heatmap added costs four months of readings, and only
//      then.
//   2. Nothing is cached that a window decides. The balance report is keyed
//      to a week and the readings to a span of days, so both are re-asked
//      when the window moves rather than held and filtered.
//   3. Nothing is written here that another app owns. Ticking a habit goes
//      through `tracking`; opening a task goes to `todo`; a goal is edited
//      in the todo app's goals pane. What this store writes is the layout,
//      and the layout is kept by `boards.svelte.ts`, which saves it to the
//      vault.
//   4. Loads are generation-guarded, because several requests go out at once
//      and a lock in the middle of them must not let one land afterwards.

import { accounts } from '../accounts/accounts.svelte'
import { api } from '../api'
import { byArea, neglected, type AreaTotals } from './balance'
import { boards, PageCards } from '../boards/boards.svelte'
import { cardName } from '../boards/custom-cards.svelte'
import { briefs } from '../brief/brief.svelte'
import { growth } from '../assistant/growth.svelte'
import { calendar } from '../calendar/calendar.svelte'
import {
  activityWindows,
  addWidget,
  dayAgenda,
  defaultLayout,
  importantThreads,
  introduce,
  INTRODUCED,
  MAIL_NEEDS,
  moveWidget,
  needsOf,
  removeWidget,
  reorderWidget,
  SELF_LOADING,
  setDays,
  setSize,
  setSubject,
  soonestBack,
  specOf,
  staleAfter,
  trackerWindow,
  type Need,
  type Widget,
  type WidgetSize,
  type WidgetType,
} from '../boards/dashboard'
import {
  consistency,
  periodStart,
  boundsFor,
  streakTarget,
  summarise,
  type Consistency,
  type HabitSummary,
} from '../trackers/habits'
import { promoteGmailInbox } from '../mail/mail'
import { isMeasured, mainSummaries } from '../trackers/measures'
import type { Showing } from '../shell/onscreen'
import { inShell } from '../platform'
import { purpose } from '../goals/purpose.svelte'
import { proposals } from '../assistant/proposals.svelte'
import { app, errorMessage, handle, isLocked, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { addDays, isoDate, localeWeekStart, minutesBetween, startOfWeek, todayIso } from '../time'
import { todo } from '../todo/todo.svelte'
import { tracking } from '../trackers/tracking.svelte'
import { thisMonth } from '../money/money'
import { localZone } from '../screentime/screentime'
import { isOpen, TASK_STATUSES, VaultError } from '../types'
import type {
  ChangeKind,
  BalanceReport,
  CalendarEvent,
  CalendarInfo,
  CurrentPriorities,
  EntrySummary,
  HealthDay,
  Item,
  KarmaReport,
  KindInfo,
  Project,
  LibraryStats,
  PersonDue,
  MailActivity,
  MailCategory,
  MailboxId,
  MeetingActivity,
  MonthSummary,
  PracticeHome,
  NoteSummary,
  Pause,
  PriorityHorizon,
  ScreenReport,
  SourceSummary,
  Story,
  Task,
  TaskId,
  TaskStats,
  TaskStatus,
  Thread,
  ThreadPage,
  ThreadFilter,
  TrackerDay,
  WeatherReport,
} from '../types'

/** How far back a heatmap looks. Long enough for a streak to mean something. */
const HABIT_DAYS = 120

/** How far back the Karma card reads: a year, the widest its heatmap draws. */
export const KARMA_DAYS = 364

/**
 * How often the Weather widget re-reads the forecast while the Overview is
 * open. A little past the service's own per-place cache window
 * (`weather_cache.rs`'s `TTL`), so a tick almost never pays for two live
 * fetches of the same place in a row, while still reading as "every fifteen
 * minutes" to somebody watching the clock.
 */
const WEATHER_POLL_MS = 15 * 60 * 1000

/** What `fetchWeather` resolves with: a report, or which of the two quiet
 *  states the Weather widget should show instead of one. */
interface WeatherOutcome {
  report: WeatherReport | null
  noLocation: boolean
  error: string | null
}

/** The blank answer `ask` falls back to when nothing on the page needs the
 *  weather, or when `refresh`'s own generation has already moved on. */
const NO_WEATHER: WeatherOutcome = { report: null, noLocation: false, error: null }

/**
 * How long a read is trusted on a later visit when no change has said
 * otherwise. The backstop for what moves with the clock rather than with a
 * write: a snoozed thread coming back, a follow-up falling due, a window
 * that never heard a change because it was not running when it was made.
 */
const FRESH_MS = 5 * 60_000

/** How long the page waits after this window's own write, so that a change
 *  heard twice, or two made together, is one read. */
const WROTE_MS = 150

/**
 * The open tasks just read, in the places they had, with the ones ticked on
 * the page still where they were: a list read again under the pointer that
 * ticked it does not move.
 */
function withTicked(drawn: Task[], open: Task[]): Task[] {
  const read = new Map(open.map((t) => [t.id, t]))
  const kept = drawn.flatMap((t) => read.get(t.id) ?? (t.status === 'done' ? t : []))
  const had = new Set(drawn.map((t) => t.id))
  return [...kept, ...open.filter((t) => !had.has(t.id))]
}

/**
 * The cards a write made from the page moves, for the kinds people write from
 * it: a habit ticked on its card or logged from the bar, a task added there.
 */
const WROTE_MOVES: Partial<Record<ChangeKind, readonly Need[]>> = {
  reading: ['trackerDays', 'karma'],
  tracker: ['trackerDays', 'karma'],
  task: ['todayTasks', 'weekTasks', 'taskStats', 'karma'],
}

/**
 * The same, for a window that is never told of its own writes -- a phone or
 * a browser, whose server leaves them out of its stream, and the preview,
 * which is told of almost nothing. Those read the page again on each visit,
 * as they always did, unless the last read went out moments ago.
 */
const REVISIT_MS = 10_000

/**
 * How stale the mail cards may be before a change elsewhere on the page,
 * landing while it is on screen, reads them again too. A minute: those are
 * the reads that walk every Inbox, and a task ticked in another window is
 * no reason to walk them on each tick.
 */
const MAIL_LIVE_MS = 60_000

/** The reads that depend on which week is on screen. */
const WEEK_NEEDS: ReadonlySet<Need> = new Set<Need>(['balance', 'weekTasks'])

/**
 * Reads a visit makes again on every client, as it always did, past
 * `REVISIT_MS`. The forecast's place is the profile's, which changes with no
 * change event, and the service keeps each place's forecast for a few
 * minutes, so asking again costs a lookup rather than a trip to the network.
 */
const EVERY_VISIT: ReadonlySet<Need> = new Set<Need>(['weather'])

/** Whether the Karma card hides its numbers, kept on this device like the page picked. */
const HIDE_POINTS_KEY = 'jatayu.overview.hidePoints'

function savedHidePoints(): boolean {
  try {
    return localStorage.getItem(HIDE_POINTS_KEY) === 'on'
  } catch {
    return false
  }
}

/** Every status a task is still open in. */
const OPEN_STATUSES = TASK_STATUSES.filter(isOpen)

/**
 * How many threads each Inbox read asks for. Well past the most rows a
 * full-width card draws, so the unread-or-waiting cut `importantThreads`
 * makes after the read still has a page's worth left -- and nowhere near
 * the thousands an "All inboxes" scroll can reach, because every thread
 * listed is a thread decrypted.
 */
const MAIL_ROWS = 50

/**
 * One listing over every Inbox in `ids`, as the Mail app's "All inboxes"
 * asks it: across them at once when there are several, and through the
 * plain one-mailbox read when there is only one, which is the command a
 * single account's Inbox has always been listed with.
 */
function listInboxes(ids: MailboxId[], filter: ThreadFilter): Promise<Thread[]> {
  return inboxPage(ids, filter, null).then((p) => p.threads)
}

function inboxPage(ids: MailboxId[], filter: ThreadFilter, cursor: string | null) {
  return ids.length === 1
    ? api.threads(ids[0]!, filter, cursor, MAIL_ROWS)
    : api.threadsAcross(ids, filter, cursor, MAIL_ROWS)
}

/**
 * The most snoozed threads "Snoozed mail" will page through. The list runs
 * newest first and the card runs soonest back first, so the first page is
 * not enough: the thread coming back this afternoon can be an old one. A
 * snoozed pile is small for almost everybody; this only stops a runaway.
 */
const SNOOZED_LIMIT = 500

/** Every snoozed thread in `ids`, up to `SNOOZED_LIMIT`, every page read. */
async function allSnoozed(ids: MailboxId[]): Promise<Thread[]> {
  const out: Thread[] = []
  let cursor: string | null = null
  do {
    const page: ThreadPage = await inboxPage(ids, { snoozed: true }, cursor)
    out.push(...page.threads)
    cursor = page.nextCursor ?? null
  } while (cursor && out.length < SNOOZED_LIMIT)
  return out
}

/**
 * Whether a widget of this type is offered and drawn: its app is on. The brief
 * is the one card whose app (the assistant) is not what it needs: it needs
 * routines. The picker, the page and what the page fetches all ask this.
 */
export function widgetShown(type: WidgetType): boolean {
  return type === 'brief' ? briefs.enabled : app.canShow(specOf(type).app)
}

class OverviewState {
  /** As a board (`board.svelte.ts`): the Overview, which offers every card. */
  readonly id = 'overview'
  readonly section = null

  // ── what is on screen ────────────────────────────────────────────────

  /**
   * The page, in the order it is drawn.
   *
   * Read from `localStorage` in the constructor rather than in `start`: the
   * grid has already drawn by the time a load comes back, so reading it late
   * would show the default page for a frame and then visibly replace it.
   */
  #cards = new PageCards('overview', defaultLayout)
  /** Whether the page has been opened since the vault was. */
  #visited = false
  /** Whether the cards are showing their handles. Off on every fresh mount. */
  editing = $state(false)
  /** Whether the Brief card's full panel is open. Shared so Settings can open it. */
  briefOpen = $state(false)

  /** Any day in the week being shown. The widgets resolve it to a Monday. */
  anchor = $state(todayIso())
  /**
   * A request to open the reading field, made before the view was there to
   * take it. The ordinary case for a tray action: the request arrives while
   * another app is on screen and this view mounts a frame later. The same
   * arrangement the todo app's capture line uses.
   */
  wantsLog = $state(false)

  // ── what has been loaded for it ──────────────────────────────────────

  report = $state<BalanceReport | null>(null)
  /** Daily aggregates over the tracker window, every tracker at once. */
  habitDays = $state<TrackerDay[]>([])
  /** Measured trackers' numbers by week or month, by tracker: see `#readMeasured`. */
  measuredPeriods = $state.raw(new Map<string, ReadonlyMap<string, number>>())
  taskStats = $state<TaskStats | null>(null)
  /** Tasks dated into the week on screen, whatever their state. */
  weekTasks = $state<Task[]>([])
  libraryStats = $state<LibraryStats | null>(null)
  /** Everybody with a frequency, most overdue first. */
  peopleDue = $state<PersonDue[]>([])
  entries = $state<EntrySummary[]>([])
  notes = $state<NoteSummary[]>([])
  /** Minutes recorded and planned for today, from the blocks alone. */
  bookedToday = $state<{ logged: number; planned: number }>({ logged: 0, planned: 0 })
  loading = $state(false)

  /**
   * Mail and meetings, counted, keyed by the window in days each was counted
   * over. A record of windows rather than one answer because two cards can
   * ask for two -- see `activityWindows` for why the longer cannot stand in
   * for the shorter. Replaced whole on every load, never patched, so a
   * window nobody asks for any more does not linger.
   */
  mail = $state<Record<number, MailActivity>>({})
  meetings = $state<Record<number, MeetingActivity>>({})
  /** The calendars, for a meeting row's colour and the name under it. */
  calendars = $state<CalendarInfo[]>([])

  /**
   * The Feed's sources with their unread counts, and the newest unread stories
   * across them, for the Reading card. Both come with the one `news` need:
   * neither draws anything without the other.
   */
  newsSources = $state<SourceSummary[]>([])
  newsStories = $state<Story[]>([])

  /**
   * What is under way, for "What's going on": projects in progress, what is
   * being read, watched or played, and the shelves those are on, for their
   * names and verbs. Goals are `purpose`'s.
   */
  goingProjects = $state<Project[]>([])
  goingItems = $state<Item[]>([])
  goingShelves = $state<KindInfo[]>([])

  /** Karma over the last year and in all, for the Karma card. */
  karma = $state<KarmaReport | null>(null)

  /** The priorities as they read today, for "Priorities". */
  priorities = $state<CurrentPriorities>({})
  /** Days habits are not expected, so a streak can step over them. */
  pauses = $state<Pause[]>([])
  /** Whether the Karma card hides its numbers (the rank and squares stay). Per device. */
  hidePoints = $state(savedHidePoints())

  /**
   * Open tasks due today or before, for "Tasks for today". A row ticked on
   * the card stays here, done, until the next load -- see `tickTask` -- so
   * a tick by mistake can be taken back where it was made.
   */
  todayTasks = $state<Task[]>([])
  /** Priority and Important Inbox threads that are unread or want a reply,
   *  every account's, newest first -- see `importantThreads`. */
  importantMail = $state<Thread[]>([])
  /** What is snoozed out of every account's Inbox, soonest back first. */
  snoozedMail = $state<Thread[]>([])
  /** Every account's follow-ups, as `mail_follow_ups` gives them: reply ones
   *  first, newest first. The card splits them by kind. */
  followUps = $state<Thread[]>([])
  /** Today's events on the visible calendars, all-day first, then by start. */
  todayEvents = $state<CalendarEvent[]>([])

  /** This month in Money, in the main currency, for "Money this month". */
  moneyMonth = $state<MonthSummary | null>(null)
  practiceHome = $state<PracticeHome | null>(null)
  /** Today in Health -- doses due, steps, last night's sleep. */
  healthDay = $state<HealthDay | null>(null)
  /** Today's screen time, one report over the one day. */
  screenToday = $state<ScreenReport | null>(null)

  /** The forecast where you live, for the Weather widget. `null` until a
   *  read lands, or while the card is showing one of the two states below
   *  instead. */
  weather = $state<WeatherReport | null>(null)
  /** No place was named and the profile has none either -- the Weather
   *  widget's own empty state, distinct from `weatherError`: this names
   *  Settings rather than reading like a network fault. */
  weatherNoLocation = $state(false)
  /** The Weather widget's own quiet message, when its read failed for any
   *  other reason. Never raised as a banner over the window -- see
   *  `fetchWeather` -- because a stranger's server being unreachable is not
   *  worth interrupting the rest of the page for. */
  weatherError = $state<string | null>(null)

  /**
   * Which refresh each need is being read by, until its answer lands. Each
   * refresh takes the next number from `#reads`. A newer read of a need
   * retires an older one's answer for that need alone, so a visit reading
   * two stale cards and a tick re-reading one card do not throw each other's
   * work away; and a lock clears the lot, so nothing on its way lands.
   */
  #reading = new Map<Need, number>()
  #reads = 0
  /** When each need was last read (the request, not the answer), and on which day. */
  #fetched = new Map<Need, { at: number; day: string }>()
  /** Needs a change has made stale since they were last read -- see `noteChange`. */
  #dirty = new Set<Need>()
  /** Needs this window's own writes moved, to be read in a moment -- see `wroteHere`. */
  #wrote = new Set<Need>()
  #wroteTimer: ReturnType<typeof setTimeout> | null = null
  /**
   * The needs a read has already answered, so `loading` is true only for what
   * has never been fetched. The page refreshes itself on every live change,
   * and "loading…" in the header on each of those is a flash over figures
   * that did not go anywhere; a card just added, which needs something new,
   * still reads as loading until its own data lands.
   */
  #loadedNeeds = new Set<Need>()
  #weekStart = localeWeekStart()
  #weatherGeneration = latest()
  #measuredGeneration = latest()
  #weatherTimer: ReturnType<typeof setInterval> | null = null

  constructor() {
    // Registered once, here, rather than in `start()`. The view calls
    // `start` on every mount -- which happens on every switch back to this
    // app -- so a hook registered there would be added again each time.
    app.onLock(() => this.reset())
    // The page is the vault's, read once a vault is open; what has to be
    // done to it once it is here -- and again when another device or the
    // assistant changes it -- is `#pageChanged`.
    boards.onChange((board, why) => {
      if (board === 'overview') this.#pageChanged(why)
    })
  }

  /**
   * The cards on the page, in the order they are drawn. Empty until the pages
   * of the vault are read; setting it arranges the page and saves it.
   *
   * The Overview is one page: the cards somebody arranged. The brief is one
   * of those cards -- the full brief opens as an expandable panel inside it,
   * at the top of the default page and wherever somebody moves it.
   */
  get widgets(): Widget[] {
    return this.#cards.get()
  }

  set widgets(next: Widget[]) {
    this.save(next)
  }

  /**
   * The page was read from the vault, or changed under us. A card added to
   * the catalogue since the page was arranged arrives at its top, once --
   * see `introduce`. A vault with no page is a page nobody arranged: its
   * default is already the current one, and `introduce` on why that is not a
   * page to top with every newcomer is why nothing is done to it.
   * After a change, the cards that arrived may need reading -- if the page
   * has been opened at all, so a change heard while another app is showing
   * does not read a page nobody is looking at.
   */
  #pageChanged(why: 'loaded' | 'changed') {
    this.#introduceNew()
    if (why === 'changed' && this.#visited) void this.refresh()
  }

  #introduceNew() {
    const page = boards.page('overview')
    if (!page) return
    const stored = this.widgets
    const known = page.introduced
    const { widgets, seen } = introduce(stored, known, true)
    // Added to, never cut back to this build's own list: a newer build's
    // newcomers stay counted as shown, or two builds open at once would each
    // save the other's away in turn, for ever.
    const fresh = seen.filter((type) => !known.includes(type))
    if (widgets !== stored || fresh.length > 0) this.#cards.save(widgets, [...known, ...fresh])
  }

  get enabled(): boolean {
    return app.supportsOverview
  }

  /** The placed widgets whose app is on; the rest stay in the layout, unseen. */
  get shownWidgets(): Widget[] {
    return this.widgets.filter((w) => widgetShown(w.type))
  }

  /**
   * What the page as arranged actually reads, and what an app's page has
   * borrowed (see `borrow`). Never a `SELF_LOADING` need: those panels load
   * from their own app's store.
   */
  get needs(): Set<Need> {
    const out = needsOf(this.#readWidgets(true))
    for (const need of SELF_LOADING) out.delete(need)
    return out
  }

  /**
   * The cards this store reads for: the page's own, and those an app's page
   * has borrowed it for. `shown` keeps only the cards whose app is on (what
   * is fetched); without it, every card placed (what the windows are worked
   * out over, as they always were).
   */
  #readWidgets(shown: boolean): Widget[] {
    const own = shown ? this.shownWidgets : this.widgets
    const lent = Object.values(this.#borrowed).flat()
    return lent.length > 0 ? [...own, ...lent] : own
  }

  /**
   * The Overview cards placed on an app's own page, keyed by that page's
   * board id. An app's page (Health's dashboard, the mail home, the Feed's
   * home, Screen time's summary) can hold Overview cards of its app -- "Who sends you the most" on
   * the mail home -- and those draw from this store, so this store has to
   * read for them, windows and all, even while the Overview is not open.
   */
  #borrowed = $state<Record<string, Widget[]>>({})

  /** Read for board `key`'s Overview cards too, from now until `release(key)`. */
  borrow(key: string, widgets: Widget[]) {
    const list = widgets.filter((w) => widgetShown(w.type))
    this.#borrowed = { ...this.#borrowed, [key]: list }
    if (list.length > 0) void this.#visitBorrowed(list)
  }

  /**
   * Read what the borrowed cards need and has gone stale, and nothing else:
   * the rest of the page is the Overview's own visit to make, not a reason
   * for every Feed or Mail visit to read the brief, calendar and tasks.
   */
  async #visitBorrowed(list: Widget[]) {
    if (!this.enabled) return
    const mine = needsOf(list)
    for (const need of SELF_LOADING) mine.delete(need)
    const want = new Set<Need>()
    for (const need of this.#stale()) if (mine.has(need)) want.add(need)
    if (want.size > 0) await this.refresh(want)
  }

  /** Stop reading what board `key` borrowed. */
  release(key: string) {
    if (!(key in this.#borrowed)) return
    const rest = { ...this.#borrowed }
    delete rest[key]
    this.#borrowed = rest
  }

  /**
   * What is on screen, for the assistant -- see `onscreen.ts`.
   *
   * The cards by name rather than described: it is a page of whatever its
   * owner put on it, so "where the week adds up by area" would be a claim
   * about somebody else's page. An empty page is one somebody is allowed to
   * have, and is said as such.
   */
  get showing(): Showing {
    const cards = this.shownWidgets
      .map((w) => (w.type === 'custom' ? `“${cardName(w)}”` : specOf(w.type).label.toLowerCase()))
      .slice(0, 8)
    return {
      view:
        (cards.length > 0 ? `the cards ${cards.join(', ')}` : 'a page with no cards on it yet') +
        `, for the week ${this.weekStart} to ${this.weekEnd}`,
    }
  }

  // ── the week the page is showing ─────────────────────────────────────

  get weekStart(): string {
    return startOfWeek(this.anchor, this.#weekStart)
  }

  get weekEnd(): string {
    return addDays(this.weekStart, 6)
  }

  get weekDays(): string[] {
    return Array.from({ length: 7 }, (_, i) => addDays(this.weekStart, i))
  }

  /** Is the week on screen the one today falls in? */
  get thisWeek(): boolean {
    return this.weekStart === startOfWeek(todayIso(), this.#weekStart)
  }

  /** Move the week being shown. `0` returns to the one holding today. */
  async goWeek(by: number) {
    this.anchor = by === 0 ? todayIso() : addDays(this.weekStart, by * 7)
    // Only what is read by the week: paging through weeks of balance is no
    // reason to walk every Inbox again on each step.
    await this.refresh(WEEK_NEEDS)
  }

  // ── derived, for the widgets ─────────────────────────────────────────

  /**
   * Tomorrow, local -- not `addDays(todayIso(), 1)` inlined at every call
   * site, and not UTC: an evening west of Greenwich is not one arithmetic on
   * `Date.prototype.toISOString()` gets right. What "Plan for tomorrow"
   * reads `proposals.forDate` against.
   */
  get tomorrow(): string {
    return addDays(todayIso(), 1)
  }

  /** The balance report, folded into one row per area. */
  get areas(): AreaTotals[] {
    return byArea(this.report, purpose.areas, purpose.goals)
  }

  /**
   * Areas with an open goal and nothing to show for it.
   *
   * The one thing this app can say that no other can: a goal has to be read
   * across the journal, the todo app, the calendar and the shelf before
   * anybody can tell it has gone quiet.
   */
  get neglectedAreas() {
    const touched = new Map<string, string | null>()
    for (const [id, a] of purpose.activity) touched.set(id, a.lastTouched ?? null)
    return neglected(this.areas, purpose.areas, purpose.goals, touched, todayIso())
  }

  /** The window a heatmap or a chart draws over, oldest day first. */
  get habitFrom(): string {
    return addDays(todayIso(), -trackerWindow(this.#readWidgets(false), HABIT_DAYS))
  }

  /**
   * Today's minutes, with whatever is running now counted in.
   *
   * A timer started twenty minutes ago has no block behind it yet, so the
   * query above cannot see it -- and a card reading "nothing recorded" part
   * way through an afternoon of solid work is the one number here that would
   * be read as broken. The same correction `calendar.minutesOn` makes.
   */
  get recordedToday(): { logged: number; planned: number } {
    const { logged, planned } = this.bookedToday
    const running =
      calendar.timer && isoDate(new Date(calendar.timer.since)) === todayIso()
        ? calendar.runningMinutes
        : 0
    return { logged: logged + running, planned }
  }

  /**
   * The first day the tracker data has to reach back to.
   *
   * The heatmap's window, or further when a tracker's target runs over a
   * longer period: "12 a year" is judged on the whole year, and a window
   * that began in June would count half of it.
   */
  get dataFrom(): string {
    const today = todayIso()
    let from = this.habitFrom
    for (const tracker of tracking.live) {
      const per = streakTarget(this.boundsOf(tracker.id)).per
      // A measured week is the core's, which starts on Monday.
      const start = periodStart(today, per, isMeasured(tracker) ? 1 : this.#weekStart)
      if (start < from) from = start
    }
    return from
  }

  /** The bounds the goals set on one tracker, in the order they list them. */
  boundsOf(trackerId: string) {
    return boundsFor(
      purpose.goals.flatMap((g) => g.targets ?? []),
      trackerId,
    )
  }

  /** What a habit widget draws for one tracker. */
  habit(trackerId: string): HabitSummary {
    const tracker = tracking.tracker(trackerId)
    return summarise(
      this.habitDays.filter((d) => d.trackerId === trackerId),
      { kind: tracker?.kind ?? 'check', source: tracker?.source },
      tracker ? streakTarget(this.boundsOf(tracker.id)) : null,
      { from: this.habitFrom, to: todayIso(), today: todayIso() },
      this.#weekStart,
      this.paused,
      this.measuredPeriods.get(trackerId),
    )
  }

  /**
   * The numbers of the measured trackers whose streak is counted by more than
   * a day: a week's median cannot be worked out from its days', so the core is
   * asked. From the start of the first period, which is whole then.
   */
  async #readMeasured(today: string) {
    // Two refreshes can each be here, and the older one may be answered last.
    const mine = this.#measuredGeneration.next()
    const wanted = tracking.live.flatMap((tracker) => {
      if (!isMeasured(tracker)) return []
      const { per, tally } = streakTarget(this.boundsOf(tracker.id))
      return tally === 'value' && per !== 'day' ? [{ id: tracker.id, per }] : []
    })
    const read = await Promise.all(
      wanted.map(async ({ id, per }) => {
        const from = periodStart(this.dataFrom, per, 1)
        const query = { from, to: today, trackers: [id] }
        return [id, mainSummaries(await api.measureSummary(query, per))] as const
      }),
    )
    if (this.#measuredGeneration.isCurrent(mine)) this.measuredPeriods = new Map(read)
  }

  // ── the layout ───────────────────────────────────────────────────────
  //
  // Every one of these is the pure rule from `dashboard.ts` plus a save of the
  // page to the vault (`boards.svelte.ts`). Kept as one-liners
  // deliberately: the rules are tested next door, and a second opinion about
  // what "move up" means would be a second implementation of it.

  /** Put a widget on the page, in front of `before` or at the end. */
  add(type: WidgetType, subject: string | null = null, before: string | null = null) {
    this.widgets = addWidget(this.widgets, type, subject, before)
    // A card that needs something nothing else on the page did is why this
    // is not a pure state change: without it the new widget draws its empty
    // state until something else happened to refresh.
    void this.refresh()
  }

  remove(id: string) {
    this.widgets = removeWidget(this.widgets, id)
  }

  move(id: string, by: number) {
    // Counted among the cards on screen: a hidden one (its app switched off)
    // between two shown ones is not a place a card can visibly move to.
    const shown = this.shownWidgets
    const moved = moveWidget(shown, id, by)
    if (moved === shown) return
    const before = moved[moved.findIndex((w) => w.id === id) + 1]?.id ?? null
    this.widgets = reorderWidget(this.widgets, id, before)
  }

  /** Drop `id` in front of `before`, or at the end when that is null. */
  reorder(id: string, before: string | null) {
    this.widgets = reorderWidget(this.widgets, id, before)
  }

  resize(id: string, size: WidgetSize) {
    this.widgets = setSize(this.widgets, id, size)
  }

  retarget(id: string, subject: string | null) {
    this.widgets = setSubject(this.widgets, id, subject)
  }

  rewindow(id: string, days: number) {
    this.widgets = setDays(this.widgets, id, days)
    void this.refresh()
  }

  /** Open the Brief panel, adding the card at the top if it was taken off. */
  async openBrief() {
    // The page first: the card added to the empty list drawn before it is
    // read would be a page of nothing but the brief.
    await boards.ensure()
    if (boards.ready && !this.widgets.some((w) => w.type === 'brief')) {
      this.widgets = addWidget(this.widgets, 'brief', null, this.widgets[0]?.id ?? null)
    }
    this.briefOpen = true
    void this.refresh()
  }

  /** Put the page back to the one a new vault opens on. */
  restoreDefaults() {
    boards.resetWithUndo('overview', () => void this.refresh())
    void this.refresh()
  }

  /**
   * Write the page to the vault. A page nobody had arranged has no list of
   * the cards it was shown, and every card it has now counts as shown: saving
   * without saying so would have the next read top the page with all of them.
   */
  private save(widgets: Widget[]) {
    this.#cards.save(widgets, boards.page('overview') ? undefined : [...INTRODUCED])
  }

  // ── lifecycle ────────────────────────────────────────────────────────

  /**
   * Load whatever the page asks for. Called by the view on mount.
   *
   * Idempotent: mounting again -- which happens on every switch back to this
   * app -- reads again only what has gone stale since (see `#stale`), and
   * never blanks, so the charts do not flash empty on the way in.
   */
  async start() {
    if (!this.enabled) return
    this.editing = false
    this.#visited = true
    // The page itself: what `needs` unions is empty until it is read.
    await boards.ensure()
    await this.#visit()
  }

  /** What a visit reads: the stale part of the page. */
  async #visit() {
    if (!this.enabled) return
    const stale = this.#stale()
    if (stale.size > 0) await this.refresh(stale)
    else await this.#keepUp(this.needs)
  }

  /**
   * What the live router runs while the page is on screen and a change that
   * can move its figures came in: what changes made stale, rather than every
   * read on the page. The mail cards wait for the next visit unless their
   * own reads are a minute old -- see `MAIL_LIVE_MS`.
   */
  async liveRefresh() {
    if (!this.enabled) return
    const now = Date.now()
    const want = new Set<Need>()
    for (const need of this.#stale()) {
      const read = this.#fetched.get(need)
      if (MAIL_NEEDS.has(need) && read && now - read.at < MAIL_LIVE_MS) continue
      want.add(need)
    }
    if (want.size > 0) await this.refresh(want)
  }

  /**
   * Told of every change event (this window's own included) by the live
   * router, before it decides whether to reload anything: what the next
   * visit has to fetch again. Marking only, never a read -- it is called for
   * every heartbeat a screen-time collector sends.
   */
  noteChange(kind: ChangeKind): void {
    const trackers = tracking.trackers
    // No trackers known is "cannot tell": they may not have been read yet.
    const screenTrackers =
      trackers.length === 0 || trackers.some((t) => t.source?.type === 'screenTime')
    for (const need of staleAfter(kind, screenTrackers)) this.#dirty.add(need)
  }

  /**
   * Told by the live router of this window's own write, while the page is on
   * screen. A store redraws what it writes, but the cards here draw what was
   * last read, so a habit ticked on its own card stayed empty until the next
   * visit. Only the kinds in `WROTE_MOVES`: the rest stay marked for that
   * visit, as `noteChange` left them.
   */
  wroteHere(kind: ChangeKind): void {
    for (const need of WROTE_MOVES[kind] ?? []) this.#wrote.add(need)
    if (this.#wrote.size === 0 || this.#wroteTimer !== null) return
    this.#wroteTimer = setTimeout(() => {
      this.#wroteTimer = null
      const want = new Set(this.#wrote)
      this.#wrote.clear()
      void this.refresh(want, { keepTicked: true })
    }, WROTE_MS)
  }

  /**
   * Whether every write reaches `noteChange`, this window's own included: a
   * desktop window over a vault in this process. Anywhere else a visit reads
   * the page again, at most once in `REVISIT_MS`.
   */
  #hearsOwnWrites(): boolean {
    return inShell && !app.remote
  }

  /**
   * The needs on the page that have to be read again before they can be
   * trusted: what a change made stale, what was never read, what was read on
   * another day (every card here is about today or a window ending today),
   * and what was read longer ago than this window trusts a read for. Not
   * what is being read already, unless a change came in after that read
   * went out: its answer may not hold the change, so a newer read takes over.
   */
  #stale(): Set<Need> {
    const now = Date.now()
    const today = todayIso()
    const hears = this.#hearsOwnWrites()
    const out = new Set<Need>()
    for (const need of this.needs) {
      if (this.#reading.has(need) && !this.#dirty.has(need)) continue
      const trusted = hears && !EVERY_VISIT.has(need) ? FRESH_MS : REVISIT_MS
      const read = this.#fetched.get(need)
      if (this.#dirty.has(need) || !read || read.day !== today || now - read.at >= trusted) {
        out.add(need)
      }
    }
    return out
  }

  /** Hide or show the Karma card's numbers. */
  setHidePoints(hide: boolean) {
    this.hidePoints = hide
    try {
      localStorage.setItem(HIDE_POINTS_KEY, hide ? 'on' : 'off')
    } catch {
      /* a preference that did not stick is not worth a banner */
    }
  }

  /**
   * Say what matters for `horizon`. The card shows the new words at once and
   * is put back to what it had if the write does not go; the answer is the
   * assistant's own reading of all three, so it replaces them.
   */
  async setPriority(horizon: PriorityHorizon, text: string): Promise<boolean> {
    const before = $state.snapshot(this.priorities)
    const today = todayIso()
    const words = text.trim()
    this.priorities = {
      ...this.priorities,
      [horizon]: words ? { text: words, setOn: today, fresh: true } : null,
    }
    try {
      this.priorities = await api.setPriority(horizon, words)
      return true
    } catch (e) {
      this.priorities = before
      await handle(e)
      return false
    }
  }

  /** `pauses` as a predicate over days, for `consistency`. */
  paused = (iso: string): boolean => this.pauses.some((p) => iso >= p.from && iso <= p.to)

  /** How a habit is going -- consistency over a fortnight or eight weeks, shields, returns. */
  consistency(trackerId: string): Consistency | null {
    const tracker = tracking.tracker(trackerId)
    if (!tracker) return null
    return consistency(
      this.habitDays.filter((d) => d.trackerId === trackerId),
      { kind: tracker.kind, source: tracker.source },
      streakTarget(this.boundsOf(tracker.id)),
      {
        today: todayIso(),
        weekStart: this.#weekStart,
        paused: this.paused,
        measured: this.measuredPeriods.get(trackerId),
      },
    )
  }

  reset() {
    this.#visited = false
    this.#wrote.clear()
    if (this.#wroteTimer !== null) clearTimeout(this.#wroteTimer)
    this.#wroteTimer = null
    this.#reading.clear()
    this.#fetched.clear()
    this.#dirty.clear()
    this.#weatherGeneration.next()
    this.#measuredGeneration.next()
    this.#stopWeatherPoll()
    this.report = null
    this.habitDays = []
    this.measuredPeriods = new Map()
    this.taskStats = null
    this.weekTasks = []
    this.libraryStats = null
    this.peopleDue = []
    this.entries = []
    this.notes = []
    this.mail = {}
    this.meetings = {}
    this.calendars = []
    this.newsSources = []
    this.newsStories = []
    // Titles, senders, subjects and what is on the shelf: decrypted, so not
    // to be left behind a lock any more than the counts above are.
    this.goingProjects = []
    this.goingItems = []
    this.goingShelves = []
    this.karma = null
    this.priorities = {}
    this.pauses = []
    this.todayTasks = []
    this.importantMail = []
    this.snoozedMail = []
    this.followUps = []
    this.todayEvents = []
    this.moneyMonth = null
    this.practiceHome = null
    this.healthDay = null
    this.screenToday = null
    this.#loadedNeeds.clear()
    this.bookedToday = { logged: 0, planned: 0 }
    this.weather = null
    this.weatherNoLocation = false
    this.weatherError = null
    this.loading = false
    this.editing = false
    this.briefOpen = false
    this.anchor = todayIso()
  }

  /**
   * What the cards on the page need running beside their reads, whether or
   * not anything is read this time.
   */
  async #keepUp(needs: Set<Need>) {
    // A card drawing the running timer needs the wall clock ticking, and this
    // app can be the first one on screen after a launch -- before the calendar
    // view has mounted and started it for itself. Here rather than in `start`
    // because `start` runs once per mount and a widget can be *added* to the
    // page at any point after it; the elapsed figure on a freshly added "On
    // now" card would otherwise sit frozen, which is the exact failure
    // `watchClock` exists to prevent.
    if (needs.has('today')) calendar.watchClock()
    // "Today's events" dims what is over and picks out what is on, against
    // the same wall clock -- so it needs it ticking for the same reason.
    if (needs.has('todayEvents') && app.supportsCalendar) calendar.watchClock()
    // The Weather widget redraws itself every fifteen minutes on its own,
    // independent of whatever else makes this page refresh -- see
    // `pollWeather`. Started or stopped here so adding or removing the
    // widget takes effect on the very next refresh rather than the next
    // mount.
    if (needs.has('weather')) this.#startWeatherPoll()
    else this.#stopWeatherPoll()
    // The briefs store keeps itself current (a routine or run change reloads
    // it) and the Brief panel and Settings read it too, so a visit asks it
    // only for what `visit` says is wanted. Not awaited -- its own `loading`
    // is what the panel reads, and nothing else on the page waits on it.
    if (needs.has('brief')) void briefs.visit()
    // Feedback loads and reloads itself the same way (an assistantBook change).
    if (needs.has('growth')) void growth.load()
    // The proposals store loads and reloads itself -- see `todo.start` for
    // why this is idempotent -- so "Plan for tomorrow" only has to ask once,
    // the same as every other app view does on its own way in.
    // Not awaited: the card reads `proposals.pending` reactively.
    if (needs.has('proposals') && !proposals.loaded) void proposals.refresh()
  }

  /**
   * Re-read what the page needs, and nothing it does not: everything on it,
   * or those of `want` that are on it.
   *
   * One `Promise.all` over the needs rather than a chain, because these are
   * independent reads of one open vault and running them in series would
   * make a six-widget page six round trips deep.
   *
   * Every read is asked for through `ask`, which is what makes a failure
   * local: one shelf count that could not be read leaves a blank card rather
   * than taking the whole page down with it, and the other seven still land.
   * The first failure is kept and handed to `handle` *after* the assignments,
   * so a lock still locks -- and the `reset` that follows from it clears the
   * partial results this call just wrote, which is the order that has to hold.
   *
   * `keepTicked` leaves the rows of "Tasks for today" that are done where they
   * are, though the read has only open ones: after a tick made on the page,
   * the row stays for a mistaken one to be taken back.
   */
  async refresh(want?: ReadonlySet<Need>, { keepTicked = false } = {}) {
    if (!this.enabled) return
    const mine = ++this.#reads
    const needs = this.needs
    /** What this call reads. */
    const fetch = new Set([...needs].filter((need) => !want || want.has(need)))
    const started = Date.now()
    const today = todayIso()
    for (const need of fetch) {
      this.#reading.set(need, mine)
      // Taken off now rather than when the answer lands: a change made while
      // the read is on its way may not be in it, and marks the need again.
      this.#dirty.delete(need)
    }
    this.#settleLoading()
    /** The first read that failed, if any. Reported once, at the end. */
    let failure: unknown = null
    /** The needs whose read failed: read again on the next visit. */
    const failed = new Set<Need>()

    /**
     * One read, or its empty answer.
     *
     * Whether the round trip happens at all is this call's to decide -- a
     * page with no shelf card never asks for shelf counts, and a visit that
     * found only the tasks stale reads only the tasks -- and the `catch` is
     * what keeps one failed read from being eight.
     */
    const ask = <T>(
      need: Need | readonly Need[],
      read: () => Promise<T>,
      blank: T,
      supported = true,
    ): Promise<T> => {
      const asked = typeof need === 'string' ? [need] : need
      if (!supported || !asked.some((n) => fetch.has(n))) return Promise.resolve(blank)
      return read().catch((e: unknown) => {
        if (failure === null) failure = e
        for (const n of asked) failed.add(n)
        return blank
      })
    }

    // One read per distinct window, each ending today. Asked only where the
    // backend carries the domain: a vault without mail has nothing to count,
    // and asking anyway would put an "unsupported" banner over the page.
    const counted = <T>(
      need: 'mail' | 'meetings',
      supported: boolean,
      read: (from: string, to: string) => Promise<T>,
    ): Promise<Record<number, T>> =>
      Promise.all(
        (fetch.has(need) && supported ? activityWindows(this.#readWidgets(false), need) : []).map(
          async (days) =>
            [
              days,
              await ask<T | null>(need, () => read(addDays(today, -(days - 1)), today), null),
            ] as const,
        ),
      ).then((rows) => {
        const out: Record<number, T> = {}
        for (const [days, value] of rows) if (value !== null) out[days] = value
        return out
      })

    try {
      await this.#keepUp(needs)
      if (fetch.size === 0) return

      // The Inbox cards draw "Me" the way the mail list does, from each
      // account's own addresses, and the Inbox reads below are over the
      // accounts that keep mail. The account list loads once and keeps itself
      // current from then on, so this is a round trip on the first refresh
      // and nothing after it -- awaited here rather than raced, because two
      // loads of it at once land only the later one, and a read that waited
      // on the earlier would find the list still empty.
      const inbox = app.supportsMail && (fetch.has('importantMail') || fetch.has('snoozedMail'))
      if (app.supportsMail && (inbox || fetch.has('mailFollowUps'))) await accounts.load()
      const inboxes = inbox ? this.#inboxes() : Promise.resolve([] as MailboxId[])
      // How far back the habit days reach depends on the goals' targets, so
      // they are in before the window is worked out.
      if (fetch.has('trackerDays')) await purpose.load()

      const [
        [
          report,
          days,
          taskStats,
          weekTasks,
          libraryStats,
          entries,
          notes,
          blocks,
          weather,
          newsSources,
          newsStories,
          goingProjects,
          goingItems,
          goingShelves,
          peopleDue,
        ],
        mail,
        meetings,
        calendars,
        [
          todayTasks,
          importantMail,
          snoozedMail,
          followUps,
          todayEvents,
          moneyMonth,
          healthDay,
          screenToday,
          practiceHome,
        ],
        karma,
        assistantDay,
      ] = await Promise.all([
        Promise.all([
          ask('balance', () => api.balance(this.weekStart, this.weekEnd), null),
          ask('trackerDays', () => api.trackerDays({ from: this.dataFrom, to: today }), []),
          ask('taskStats', () => api.taskStats(), null),
          ask(
            'weekTasks',
            () => api.tasks({ dueFrom: this.weekStart, dueTo: this.weekEnd, limit: 500 }),
            [],
          ),
          ask('library', () => api.libraryStats(), null),
          ask(
            'entries',
            // Their writing: not the assistant's notes, nor the plans.
            () =>
              api.entries({
                from: this.entriesFrom,
                to: today,
                notJournals: app.notTheirJournals,
                limit: 400,
              }),
            [],
          ),
          ask('notes', () => api.notes({ limit: 6 }), []),
          ask('today', () => api.blocks({ from: today, to: today }), []),
          ask('weather', () => this.fetchWeather(), NO_WEATHER),
          // Asked only where the backend carries the Feed, as mail is: a vault
          // without it has nothing to count, and asking anyway would put an
          // "unsupported" banner over the page.
          ask('news', () => api.newsSources(), [], app.supportsNews),
          ask(
            'news',
            () => api.stories({ unreadOnly: true, limit: 20 }).then((page) => page.stories),
            [],
            app.supportsNews,
          ),
          ask(
            'going',
            () => api.projects().then((all) => all.filter((p) => p.status === 'active')),
            [],
            app.supportsTasks,
          ),
          ask(
            'going',
            () => api.items({ statuses: ['active'], sort: 'updatedDesc', limit: 60 }),
            [],
            app.supportsLibrary,
          ),
          ask('going', () => api.kinds(), [], app.supportsLibrary),
          ask('people', () => api.peopleDue(), [], app.supportsLibrary),
        ]),
        counted('mail', app.supportsMail, api.mailActivity),
        counted('meetings', app.supportsCalendar, api.meetingActivity),
        // The calendars give a meeting row its colour, and an event on "Today's
        // events" too.
        ask(['meetings', 'todayEvents'], () => api.calendars(), [], app.supportsCalendar),
        // The home cards: today's tasks and events, and the three Inbox
        // cards. Each through `ask`, so an account whose server is down
        // leaves its card empty rather than the page.
        Promise.all([
          ask(
            'todayTasks',
            // Everything due up to today that is still open: the todo app's
            // own Today list, which counts what slipped as today's problem.
            () => api.tasks({ dueTo: today, statuses: OPEN_STATUSES, sort: 'dueAsc', limit: 200 }),
            [],
            app.supportsTasks,
          ),
          ask(
            'importantMail',
            async () => {
              const ids = await inboxes
              if (ids.length === 0) return []
              // One read per category, since a filter names one. Snoozed
              // threads are left out, as the Inbox itself leaves them out.
              const lists = await Promise.all(
                (['priority', 'important'] as MailCategory[]).map((category) =>
                  listInboxes(ids, { category, snoozed: false }),
                ),
              )
              return importantThreads(lists)
            },
            [],
            app.supportsMail,
          ),
          ask(
            'snoozedMail',
            async () => {
              const ids = await inboxes
              return ids.length === 0 ? [] : soonestBack(await allSnoozed(ids))
            },
            [],
            app.supportsMail,
          ),
          ask(
            'mailFollowUps',
            () => api.mailFollowUps(null).then((list) => list.threads),
            [],
            app.supportsMail,
          ),
          ask(
            'todayEvents',
            // Visible calendars only, as the Calendar draws them: one somebody
            // hid is one they asked not to be shown.
            () =>
              api
                .events({ from: today, to: today, visibleOnly: true })
                .then((events) => dayAgenda(events)),
            [],
            app.supportsCalendar,
          ),
          ask('moneyMonth', () => api.moneyMonth(thisMonth()), null, app.supportsMoney),
          ask('healthToday', () => api.healthToday(today, localZone()), null, app.supportsHealth),
          ask(
            'screenToday',
            () => api.screenTimeReport({ from: today, to: today, tz: localZone(), devices: [] }),
            null,
            app.supportsScreenTime,
          ),
          ask('practiceToday', () => api.practiceHome(today), null, app.supportsPractice),
        ]),
        // A year of Karma, whatever the card's size: the narrower heatmap
        // draws fewer of the same weeks.
        ask('karma', () => api.karma(addDays(today, -KARMA_DAYS), today), null),
        // Only the priorities, as said, and the pauses are drawn from it. A
        // vault without the assistant has no day of its own to ask.
        ask('assistantDay', () => api.assistantDay(), null, app.supportsAssistant),
      ])

      // What lands is what this call read and nothing newer is reading:
      // fields of needs it did not read keep what they hold.
      const landed = new Set<Need>()
      for (const need of fetch) {
        if (this.#reading.get(need) !== mine) continue
        this.#reading.delete(need)
        landed.add(need)
      }
      if (landed.size === 0) return

      if (landed.has('balance')) this.report = report
      if (landed.has('trackerDays')) this.habitDays = days
      if (landed.has('taskStats')) this.taskStats = taskStats
      if (landed.has('weekTasks')) this.weekTasks = weekTasks
      if (landed.has('library')) this.libraryStats = libraryStats
      if (landed.has('entries')) this.entries = entries
      if (landed.has('notes')) this.notes = notes
      if (landed.has('mail')) this.mail = mail
      if (landed.has('meetings')) this.meetings = meetings
      if (landed.has('meetings') || landed.has('todayEvents')) this.calendars = calendars
      if (landed.has('news')) {
        this.newsSources = newsSources
        this.newsStories = newsStories
      }
      if (landed.has('going')) {
        this.goingProjects = goingProjects
        this.goingItems = goingItems
        this.goingShelves = goingShelves
      }
      if (landed.has('people')) this.peopleDue = peopleDue
      if (landed.has('todayTasks')) {
        this.todayTasks = keepTicked ? withTicked(this.todayTasks, todayTasks) : todayTasks
      }
      if (landed.has('importantMail')) this.importantMail = importantMail
      if (landed.has('snoozedMail')) this.snoozedMail = snoozedMail
      if (landed.has('mailFollowUps')) this.followUps = followUps
      if (landed.has('todayEvents')) this.todayEvents = todayEvents
      if (landed.has('moneyMonth')) this.moneyMonth = moneyMonth
      if (landed.has('healthToday')) this.healthDay = healthDay
      if (landed.has('screenToday')) this.screenToday = screenToday
      if (landed.has('practiceToday')) this.practiceHome = practiceHome
      if (landed.has('karma')) this.karma = karma
      if (landed.has('assistantDay')) {
        this.priorities = assistantDay?.priorities ?? {}
        this.pauses = assistantDay?.pauses ?? []
      }
      if (landed.has('today')) {
        this.bookedToday = blocks.reduce(
          (sum, b) => {
            if (b.localDate !== today) return sum
            const minutes = minutesBetween(b.start, b.end)
            if (b.kind === 'actual') sum.logged += minutes
            else sum.planned += minutes
            return sum
          },
          { logged: 0, planned: 0 },
        )
      }
      if (landed.has('weather')) {
        this.weather = weather.report
        this.weatherNoLocation = weather.noLocation
        this.weatherError = weather.error
        // A forecast that could not be read is asked again on the next visit.
        if (weather.error !== null) failed.add('weather')
      }
      for (const need of landed) {
        this.#loadedNeeds.add(need)
        if (failed.has(need)) this.#dirty.add(need)
        else this.#fetched.set(need, { at: started, day: today })
      }

      // Areas, goals and what has happened against them belong to `purpose`,
      // which the todo app and the pickers also read. Asked for here rather
      // than duplicated, and only when something on the page draws it.
      if (landed.has('purpose')) await purpose.load(true)
      if (landed.has('trackerDays')) {
        await tracking.load()
        await this.#readMeasured(today).catch(quietly)
      }
      if (landed.has('goalActivity')) await purpose.refreshActivity()

      // Last, and after everything above has landed. `handle` locks the
      // window when the failure was a locked vault, and the `reset` that
      // follows clears the partial page this call just drew.
      if (failure !== null) await handle(failure)
    } catch (e) {
      await handle(e)
    } finally {
      // Anything still marked as this call's never landed: read it again.
      for (const need of fetch) {
        if (this.#reading.get(need) !== mine) continue
        this.#reading.delete(need)
        this.#dirty.add(need)
      }
      this.#settleLoading()
    }
  }

  /**
   * "Loading…" while a need that has never been answered is being read, and
   * not for a read of something already on screen: the page re-reads itself
   * as changes come in, and the word in the header on each of those would be
   * a flash over figures that did not go anywhere.
   */
  #settleLoading() {
    this.loading = [...this.needs].some(
      (need) => !this.#loadedNeeds.has(need) && this.#reading.has(need),
    )
  }

  /**
   * Every mail account's Inbox, by id: the mailboxes "All inboxes" gathers.
   *
   * The same two rules the Mail app's own `refreshMailboxes` keeps, because
   * this is the same question asked from another page. Only accounts that
   * keep mail -- a calendar-only account has no Inbox to ask about -- and
   * each account's list through `promoteGmailInbox` first, since a Gmail
   * account synced before the label fix has its Inbox filed as an ordinary
   * label, and reading `role` alone would skip it. A pseudo-mailbox (the
   * mock's own Snoozed and Starred) is never an Inbox, whatever it says.
   */
  async #inboxes(): Promise<MailboxId[]> {
    const ids = accounts.list.filter((a) => a.services.mail).map((a) => a.id)
    const lists = await Promise.all(ids.map((id) => api.mailboxes(id).then(promoteGmailInbox)))
    return lists
      .flat()
      .filter((m) => m.role === 'inbox' && !m.pseudo)
      .map((m) => m.id)
  }

  /**
   * Tick a task on "Tasks for today" done, or a ticked one back to open.
   *
   * The write is the todo store's -- see rule 3 at the top of this file --
   * and the card's row is replaced with what it wrote rather than dropped,
   * so a tick by mistake can be undone where it was made. The row leaves on
   * the next load, which only asks for what is open. The counts on "Due
   * today" and "Tasks, counted" move with it, when either is on the page:
   * a list that lost a task under a tile still claiming it would be the
   * page disagreeing with itself.
   *
   * Drawn ticked at once, as the todo app's own tick is, and put back if the
   * write does not go: the box should not wait on a commit. A second press
   * on the same row while its write is on its way is let go, so two writes
   * of the one task cannot race each other to the vault.
   */
  async tickTask(task: Task) {
    if (this.#ticking.has(task.id)) return
    this.#ticking.add(task.id)
    // The card's copy, as it was: the direction is read from it, as before.
    const before = $state.snapshot(task)
    const status: TaskStatus = before.status === 'done' ? 'todo' : 'done'
    const completedAt = status === 'done' ? (before.completedAt ?? new Date().toISOString()) : null
    this.#replaceToday({ ...before, status, completedAt })
    let saved: Task | null = null
    try {
      saved = await todo.toggleDoneOf(before)
    } finally {
      this.#ticking.delete(task.id)
      // What was written, or the row as it was. `toggleDoneOf` has already
      // said why, when it could not write.
      this.#replaceToday(saved ?? before)
    }
    if (!saved) return
    if (this.needs.has('taskStats')) {
      try {
        this.taskStats = await api.taskStats()
      } catch {
        /* a stale count is not worth a banner over a tick that landed */
      }
    }
  }

  /** Rows of "Tasks for today" being ticked, by task. See `tickTask`. */
  #ticking = new Set<TaskId>()

  /** Put `task` in place of the row with its id on "Tasks for today". */
  #replaceToday(task: Task) {
    this.todayTasks = this.todayTasks.map((t) => (t.id === task.id ? task : t))
  }

  /**
   * Read the forecast and fold the answer into one of three outcomes: a
   * report, "no place to ask about", or anything else. Used both by
   * `refresh`'s own batch above and by `pollWeather` below, so a vault
   * locking mid-read is the only failure this does not already resolve --
   * `ask` and `pollWeather` each treat that the same way every other read
   * on this page does, by letting it through to `handle`.
   *
   * Never reported as a banner over the window: `weatherError` is read by
   * `WeatherCard.svelte` as a quiet line under the card instead, because
   * a stranger's server being unreachable is not worth interrupting
   * somebody's dashboard for.
   */
  private async fetchWeather(): Promise<WeatherOutcome> {
    try {
      return { report: await api.weather(), noLocation: false, error: null }
    } catch (e) {
      if (isLocked(e)) throw e
      if (e instanceof VaultError && e.code === 'no_location') {
        return { report: null, noLocation: true, error: null }
      }
      return { report: null, noLocation: false, error: errorMessage(e) }
    }
  }

  /**
   * `fetchWeather`, on its own rather than inside `refresh`'s wider batch --
   * what the fifteen-minute timer calls, so a Weather widget sitting alone
   * on an otherwise-quiet page does not pay for the rest of the dashboard
   * every time it redraws itself.
   */
  private async pollWeather(): Promise<void> {
    const mine = this.#weatherGeneration.next()
    try {
      const outcome = await this.fetchWeather()
      if (!this.#weatherGeneration.isCurrent(mine)) return
      this.weather = outcome.report
      this.weatherNoLocation = outcome.noLocation
      this.weatherError = outcome.error
    } catch (e) {
      await handle(e)
    }
  }

  #startWeatherPoll() {
    if (this.#weatherTimer) return
    this.#weatherTimer = setInterval(() => void this.pollWeather(), WEATHER_POLL_MS)
  }

  #stopWeatherPoll() {
    if (this.#weatherTimer) clearInterval(this.#weatherTimer)
    this.#weatherTimer = null
  }

  /** How far back the writing widget's longest window reaches. */
  get entriesFrom(): string {
    const longest = this.widgets
      .filter((w) => w.type === 'writing')
      .reduce((most, w) => Math.max(most, w.days ?? 0), 30)
    return addDays(todayIso(), -longest)
  }
}

export const overview = new OverviewState()

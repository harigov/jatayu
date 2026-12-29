// Application state.
//
// One store, using Svelte 5 runes. It owns the vault's lock, the open vault's
// settings and the other state every app shares, and the save/lock logic
// lives here in one auditable spot. Each app's own state sits in a store of
// its own beside it (`journal.svelte.ts`, `mail.svelte.ts`, ...), and a
// component may call `api` directly for what only it needs.

import { tick, untrack } from 'svelte'
import {
  api,
  callCommand,
  hasShell,
  isMock,
  isWeb,
  mobileShell,
  newRequestId,
  recoverInBrowser,
  webAsksName,
} from './api'
import * as where from './shell/where'
import { LEND_LABEL } from './settings/lending'
import { appLock } from './phone/applock.svelte'
import { details, inTheHand, phone, tellShellTheme } from './phone/phone.svelte'
import { signOut } from './web'
import { APP_ORDER, APPS, BAR_ORDER, type Section } from './apps'
import { pinned } from './shell/appwindow'
import { AUTOSAVE_MS } from './store/autosave'
import {
  errorMessage,
  gapOf,
  handle,
  isConflict,
  isLocked,
  quietly,
  setPolicy,
  type VersionGap,
} from './errors'
import { notify } from './ui/notify.svelte'
import { seen, type Showing } from './shell/onscreen'
import { panels } from './ui/panels.svelte'
import { pref } from './prefs'
import {
  parseThemeChoice,
  resolveTheme,
  showTheme,
  themeInfo,
  watchSystemScheme,
  type Frame,
  type ThemeChoice,
  type ThemeId,
} from './ui/themes'
import { windowControls } from './shell/window.svelte'
import { views, whenIdle } from './views.svelte'
import { debounce } from './store/debounce'
import { DocBinding } from './store/doc-binding'
import { mergeTags } from './ui/tags'
import { todayIso } from './time'
import { VaultError } from './types'
import type {
  Audience,
  SetupProgress,
  Bootstrap,
  CallerMay,
  HostCapabilities,
  Connected,
  Connection,
  Entry,
  EntryId,
  EntryPlanMark,
  EntrySummary,
  Journal,
  JournalId,
  Purpose,
  EntryHit,
  StoreStats,
  VaultStatus,
} from './types'

// `errors.ts` holds the actual definitions now -- see it for why. Re-exported
// so every store that already writes `import { handle, isLocked } from
// './state.svelte'` keeps working unchanged.
export { errorMessage, handle, isConflict, isLocked, quietly } from './errors'

/**
 * How often the machine holding the vault is asked whether it has given up
 * its key for idleness. Local windows only; a remote client is told instead.
 */
const AUTOLOCK_POLL_MS = 5_000
/** How often this window checks its own keyboard against the screen timeout. */
const IDLE_POLL_MS = 5_000
/** Floor between "the user is still here" pings to the backend. */
const TOUCH_MS = 15_000
/** How long after a key or a press somebody still counts as being at it, when
 *  what is on screen changes. */
const ACTIVE_MS = 60_000

/**
 * When somebody last used any window of this app on this machine, kept where
 * every window can read it.
 *
 * The screen timer is each window's own, and a window of one app
 * (`appwindow.ts`) is somebody at this keyboard all the same: an hour spent in
 * the todo window must not send the main window beside it to its lock screen.
 * Written at the pace `touch` pings the backend -- so a window's view of the
 * others is at most `TOUCH_MS` old, against a timeout counted in minutes --
 * and only by this machine's windows, so a phone looking at the same vault
 * defers nothing here.
 */
const ACTIVE_AT = 'jatayu.activeAt'

/** The computer a phone was last looking at, by its connection's id. */
const LAST_REMOTE = 'jatayu.lastRemote'
/** The connection a phone was just paired with, until it has been welcomed. */
const PAIRED_NOW = 'jatayu.phone-paired'

function activeElsewhere(): number {
  try {
    return Number(localStorage.getItem(ACTIVE_AT)) || 0
  } catch {
    return 0
  }
}

/**
 * The connection whose windows here stay open while the person is signed in
 * to this computer (`trustsLogin`), by id, or empty for none -- kept where
 * every window can read it, as `ACTIVE_AT` is. The switch is flipped in one
 * window's Settings, and a window of one app beside it must stop hiding
 * itself, or start again, without being restarted: each window's screen
 * timer reads this on every tick. Written whenever a window hears the answer
 * from the shell, which keeps it in `remotes.json`.
 */
const TRUSTS_LOGIN = 'jatayu.trustsLogin'

/** The same for `opensItself`, by connection or `HERE`: one window's timer
 *  locks them all, so it cannot go by what was true when it opened. */
const OPENS_ITSELF = 'jatayu.opensItself'

/** The vault on this computer, where a connection is known by its id. */
const HERE = 'here'

/** What every window was last told, or `null` when storage cannot say. */
function shared(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

/** Tell every window. Storage refused, each goes by what it was told itself. */
function share(key: string, value: string) {
  try {
    localStorage.setItem(key, value)
  } catch {
    // As above.
  }
}
/**
 * Whether the lock over the screen is the shell's here, one for every window on
 * this computer (`windowlock.rs`), rather than each page's own: a desktop, and
 * the mock standing in for one. A phone and a browser tab have one page.
 */
const WINDOWS_LOCK = !isWeb && !mobileShell && (hasShell || isMock)

/** Floor between list refreshes asked for by a change made elsewhere. */
const LIST_REFRESH_MS = 4_000
/**
 * How long the journal's list waits after an autosave before it catches up:
 * a pause in the typing, rather than mid-sentence.
 */
const LIST_IDLE_MS = 1_500
/** ...but no longer than this after the first save it is catching up with. */
const LIST_MAX_WAIT_MS = 20_000

/**
 * Longest gap between retries of an entry save that keeps failing.
 *
 * Matches `Autosave`'s ceiling, for the same reason: keep trying, but stop
 * hammering a disk that is not going to accept the write this second.
 */
const MAX_SAVE_RETRY_MS = 30_000

export type Screen = 'loading' | 'setup' | 'onboarding' | 'locked' | 'main' | 'error' | 'recovery'

/**
 * Which app the sidebar is showing.
 *
 * A vault holds more than a journal now. The section is the one piece of
 * chrome state that outlives a lock, so it is remembered locally -- coming
 * back to the app you were last in is what makes it feel like one program
 * rather than a handful bolted together.
 *
 * `Section` and its order now live in `apps.ts`, alongside the label, icon,
 * accent, capability check, create action and chat context every app in it
 * carries -- see that file's own header for why it, rather than this one,
 * owns them. Re-exported here because most of the application already
 * imports `Section` (and, for `nextSection` below, the order) from
 * `state.svelte`.
 */
export { type Section, APP_ORDER as SECTIONS } from './apps'

/** The theme the person chose. See `themes.ts` for the list and the contract. */
export type Theme = ThemeChoice

const themePref = pref<Theme>('jatayu.theme', parseThemeChoice, 'system')

/** Named because `start` also runs a `?section=` override through it. */
function parseSection(raw: string | null): Section | null {
  return APP_ORDER.includes(raw as Section) ? (raw as Section) : null
}
const sectionPref = pref<Section | null>('jatayu.section', parseSection, null)

class AppState {
  screen = $state<Screen>('loading')
  /** The connection this phone was just paired with and not yet welcomed to. */
  pairedNow = $state<string | null>(null)
  boot = $state<Bootstrap | null>(null)

  /**
   * Whether the program hosting the service can do `what` at all (run other
   * programs, drive a browser, run local models, record meetings, serve
   * other devices). A boot that does not say, cannot. What the device in the
   * person's hand can do is a different question.
   */
  can(what: keyof HostCapabilities): boolean {
    return this.boot?.capabilities?.[what] === true
  }

  /** What the service would let this window do, once it has been asked. */
  may = $state<CallerMay | null>(null)

  async loadMay() {
    try {
      this.may = await api.callerMay()
    } catch {
      // Unanswered leaves the controls usable: the service still refuses what
      // it should, and hiding the owner's own controls would be worse.
      this.may = null
    }
  }

  get mayChangeDestinations(): boolean {
    return this.may?.changeDestinations !== false
  }

  get mayAddPrograms(): boolean {
    return this.can('runPrograms') && this.may?.addPrograms !== false
  }

  get #where(): where.Where {
    return { web: isWeb, mobile: mobileShell, remote: !!this.remote, local: this.boot?.local }
  }

  /** The vault is on the device in the person's hand. */
  get vaultHere(): boolean {
    return where.vaultIsHere(this.#where)
  }

  get vaultOnThisPhone(): boolean {
    return mobileShell && this.vaultHere
  }

  /** 'this phone', 'this computer' or 'the computer that holds your vault'. */
  get vaultPlace(): string {
    return where.vaultPlace(this.#where)
  }

  /** The same after the first mention: the last is 'that computer'. */
  get vaultPlaceShort(): string {
    return where.vaultPlaceShort(this.#where)
  }

  /** The computer holding the vault, as words, when this device is not it.
   *  Not by name: a connection and a browser only know the vault's. */
  get elsewhere(): string | null {
    return this.remote || isWeb ? this.vaultPlace : null
  }

  /** What to say where `what` cannot be changed from here. */
  destinationNote(what: string): string {
    return where.destinationNote(what, {
      shared: this.onSharedServer,
      computerShell: hasShell && !mobileShell,
      lend: LEND_LABEL,
    })
  }
  status = $state<VaultStatus | null>(null)
  error = $state<string | null>(null)
  /** The `error` that is two versions of Jatayu too far apart, and which. */
  #gap = $state<{ said: string; gap: VersionGap } | null>(null)
  /**
   * Whether what `error` says is that, so that whatever shows the error can
   * offer the way out of it. Read off `error` itself, which many places set
   * and clear: it goes when the message it came with does.
   */
  get gap(): VersionGap | null {
    return this.#gap && this.#gap.said === this.error ? this.#gap.gap : null
  }
  /**
   * What the error screen is about when it is another computer that could not
   * be connected to: its connection's id, or null for one that was not made
   * yet (a pairing, a sign-in).
   */
  failedRemote = $state<{ id: string | null } | null>(null)

  /**
   * The setup wizard's record -- `SetupProgress` -- or null for a vault that
   * never had one (made before there was a wizard), which is never walked
   * through it. Held here because the shell decides the screen from it and
   * `canShow` reads its switched-off apps; `onboarding.svelte.ts` owns
   * everything else about the wizard. See docs/plans/onboarding.md.
   */
  setup = $state<SetupProgress | null>(null)
  /** Joined a server just now with an invitation: a new person, walked through. */
  #joined = false

  /**
   * The vault on another computer that this window is looking at.
   *
   * `null` means the vault is in this process, which is the ordinary case.
   * When it is set, three things follow: the settings that are about *this*
   * machine's storage are hidden, because they belong to the other one; a
   * banner says which computer is being read from; and there is no offline
   * mode, so losing the connection is a condition rather than an error to
   * dismiss.
   */
  remote = $state<Connection | null>(null)
  /**
   * Set while this window is unlocking the vault itself.
   *
   * The backend raises a lock-state event on any unlock, including this
   * window's own, and the live router would otherwise reload everything from
   * scratch alongside the load the unlock is already doing. See
   * `live.svelte.ts`.
   */
  unlocking = $state(false)
  /**
   * True when the lock screen is this window's own, over a vault that is
   * still open.
   *
   * It decides which question the lock screen asks on the way back: prove who
   * you are, or open the vault. See `unlock`.
   */
  screenOnly = $state(false)
  /**
   * Whether this machine holds the key, so the vault opens without a password
   * when the process starts. Off unless somebody turned it on.
   *
   * Also what `startLockTimers` reads to suspend both idle clocks: once
   * signing in to the computer counts as unlocking, idling the screen or
   * the key for a few quiet minutes has nothing left to protect.
   */
  opensItself = $state(false)
  /**
   * A window on a vault on another computer whose person said that signing in
   * to this computer is the lock (`set_trusts_login`). The screen timer stands
   * down for it as it does for `opensItself`. The key's clock is the other
   * computer's and keeps running, so this window still tells it somebody is
   * here (`touch`, and the wheel through `wheelWanted`).
   *
   * Set through `noteTrustsLogin`, which tells the other windows too.
   */
  trustsLogin = $state(false)

  /** Record what the shell says about `trustsLogin`, for every window. */
  noteTrustsLogin(on: boolean) {
    this.trustsLogin = on
    share(TRUSTS_LOGIN, on && this.remote ? this.remote.id : '')
  }

  /** The same for `opensItself`. */
  noteOpensItself(on: boolean) {
    this.opensItself = on
    share(OPENS_ITSELF, on ? (this.remote?.id ?? HERE) : '')
  }

  /** `opensItself` as of now, whichever window changed it. */
  private opensItselfNow(): boolean {
    const told = shared(OPENS_ITSELF)
    return told === null ? this.opensItself : told === (this.remote?.id ?? HERE)
  }

  /**
   * Whether this window stays open while the person is signed in here, as of
   * now: what any window last heard for the connection this one is on, so a
   * switch flipped in another window counts at once; this window's own
   * answer only where storage cannot say.
   */
  private trustsLoginNow(): boolean {
    if (!this.remote) return false
    const told = shared(TRUSTS_LOGIN)
    return told === null ? this.trustsLogin : told === this.remote.id
  }
  /** Servers this copy has paired with, for the picker. */
  remotes = $state<Connection[]>([])
  /**
   * Looking at somebody's vault on a server holding several people's: what
   * the administrator owns -- the backup destination, the model downloads --
   * is not theirs to change. False everywhere else, so a personal
   * installation draws exactly what it always did.
   */
  get onSharedServer(): boolean {
    // A browser has no connection to read it from: the server says so.
    return !!this.remote?.user || (!!this.boot && webAsksName())
  }
  /**
   * A recovery code just made and not yet written down, with what happens
   * when the person says they have, and how to do without it where that is
   * offered. Shown full-screen (`RecoveryCode`) and dropped the moment it is
   * acknowledged: it is the one copy there will ever be, and nothing keeps it.
   */
  recovery = $state<{
    code: string
    then: () => Promise<void>
    without?: () => Promise<void>
    /** The windows' lock as this began. See `finishRecovery`. */
    shut: number
  } | null>(null)
  /** Disconnected on purpose: a phone does not go straight back. */
  private stayAway = false

  journals = $state<Journal[]>([])

  /**
   * The journals that hold nothing of the person's own writing: the notes the
   * assistant leaves itself, and Plans. What reads their writing -- "All
   * entries", the week's word count, the calendar's "you wrote" dots -- leaves
   * these out. See `Journal.assistant` and `Journal.plans`.
   */
  get notTheirJournals(): JournalId[] {
    return this.journals.filter((j) => j.assistant || j.plans).map((j) => j.id)
  }

  /** The journals they write in: neither the assistant's nor Plans. */
  get ownJournals(): Journal[] {
    return this.journals.filter((j) => !j.assistant && !j.plans)
  }
  /** Replaced whole by every read, never changed in place. */
  entries = $state.raw<EntrySummary[]>([])
  /** `null` means "all journals". */
  selectedJournal = $state<JournalId | null>(null)
  selectedEntry = $state<EntryId | null>(null)
  entry = $state<Entry | null>(null)

  query = $state('')
  results = $state<EntryHit[]>([])
  searching = $state(false)

  showStarredOnly = $state(false)
  saving = $state(false)
  lastSaved = $state<string | null>(null)
  /**
   * Set when a save was refused because the entry changed elsewhere.
   *
   * The editor keeps showing what the author typed -- the whole point is not
   * to lose it -- and autosave stops until they choose. `keepMine` writes
   * over the other version; `takeTheirs` reloads and discards this window's
   * copy.
   */
  conflict = $state(false)
  theme = $state<Theme>('system')
  /** The theme on screen: `theme`, or Paper or Ink when that is to follow the
   *  desktop. Kept apart because only this one changes when the desktop does. */
  shown = $state<ThemeId>('light')
  section = $state<Section>('journal')

  /**
   * Things to drop when the vault locks.
   *
   * Every app's store registers one of these from its constructor rather than
   * being imported here. A lock must clear *every* decrypted thing the
   * interface is holding, and the alternative -- this file reaching into each
   * store -- is a circular import and a list that is quietly wrong the first
   * time someone adds an app and forgets to extend it.
   */
  #resetHooks: (() => void)[] = []
  /**
   * Everything with a debounced write, to be emptied before the interface
   * gives up what it is holding.
   *
   * The same arrangement as `#resetHooks` above, and added for the same reason
   * the list of resets is a registry rather than a list of imports: the four
   * places that had to write everything out kept the roster by hand, and by
   * the time the notes app arrived only one of the four had heard of it. A
   * store that registers a flush here cannot be left out of a lock, a Ctrl+S
   * or a window close, because none of them names it.
   */
  #flushHooks: (() => Promise<unknown>)[] = []

  #saveTimer: ReturnType<typeof setTimeout> | null = null
  /** The tail of the chain of saves, so only one is ever in the air. */
  #queue: Promise<void> = Promise.resolve()
  /**
   * Current backoff for a save that is failing, or `null` when the last one
   * landed. Doubles per failure up to `MAX_SAVE_RETRY_MS`.
   */
  #retryDelay: number | null = null
  /**
   * The `updatedAt` of the open entry as it was last agreed with the vault:
   * what was loaded, or what the last successful save wrote.
   *
   * This is the version token for the optimistic-concurrency check, and it
   * cannot be read off `entry` because `flush` stamps a fresh `updatedAt`
   * before every save. `null` means the open entry is one this window created
   * and has never successfully written.
   */
  #baseVersion: string | null = null
  /**
   * The open entry, when it was started from a template and the vault does
   * not have it yet.
   *
   * A day started from a template holds the template and nothing of the
   * person's. Writing that would file a day nobody wrote -- a row in the
   * list, a page insights and dreams read as theirs -- so it stays in the
   * editor until something is typed into it, and one left untouched is
   * simply dropped. A blank page is still saved the moment it is made, as
   * it always was.
   *
   * Two markers, because "nothing typed yet" ends on the first keystroke and
   * "not in the vault" only when that keystroke's save lands: `#untouched`
   * says whether a write should happen at all, `#unstored` that the first
   * one is a create -- and that until it lands, the list cannot show the
   * page and must not be read as having lost it.
   */
  #untouched = $state<EntryId | null>(null)
  #unstored = $state<EntryId | null>(null)
  /** The empty page of the day that `#openToday` put out, until it is written
   *  in: at midnight it is yesterday's. See `freshPage`. */
  #blankToday: EntryId | null = null
  /**
   * The `updatedAt` and request id of the write currently being attempted.
   *
   * Held across retries so a retry *is* the same write rather than a second
   * one; see `#write`. `null` when there is nothing in flight, and set back to
   * `null` whenever the text changes.
   */
  #writeStamp: { updatedAt: string; requestId: string } | null = null
  /** The journal search box's debounce. See `setQuery`. */
  #search = debounce((q: string) => void this.#runSearch(q), 140)
  #lockTimer: ReturnType<typeof setInterval> | null = null
  #screenTimer: ReturnType<typeof setInterval> | null = null
  /** When this window last saw a person. Drives the screen timeout. */
  #idleSince = Date.now()
  #lastTouch = 0
  /** When a person last did something here, and the section the computer with
   *  the vault was last told was on screen. See `touch`. */
  #seen = 0
  #seenTold = 0
  #shown = ''

  constructor() {
    // Activity says which apps were on screen, so a change of section is told
    // at once rather than with the next key or press.
    $effect.root(() => {
      $effect(() => {
        if (this.screen !== 'main') return
        const section = this.#sectionOnScreen()
        untrack(() => this.#moved(section))
      })
    })
  }

  /** The section on screen, as Activity names it. */
  #sectionOnScreen(): string {
    if (panels.settings === null) return this.section
    return panels.settings === 'activity' ? 'activity' : 'settings'
  }

  /** `section`, or nothing where nobody can be looking at it. */
  #inSight(section: string): string | undefined {
    if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return undefined
    return appLock.covered ? undefined : section
  }

  /** Another section came up. Said only while somebody is using this window:
   *  one opened by a program in front of an empty chair is not use. */
  #moved(section: string) {
    const now = Date.now()
    if (section === this.#shown || now - this.#seen > ACTIVE_MS) return
    const on = this.#inSight(section)
    if (on) this.#tell(now, on)
  }

  /** Tell the computer with the vault somebody is here, and on which section
   *  if `section` is given. Without one it only keeps the key. */
  #tell(now: number, section?: string) {
    this.#lastTouch = now
    if (section) this.#shown = section
    void api.touch(section).catch(() => {})
  }
  #locking = false
  /** Each `start` is numbered, so one answered late changes nothing. */
  #starts = 0
  /** This window going to its lock screen: done once all it held is written. */
  #hiding: Promise<void> | null = null
  /** Times these windows have been locked: what was on its way in when one
   *  happened does not go on. */
  #shut = 0
  /** Whether the shell has been told this page started. */
  #saidReady = false
  #lastListRefresh = 0
  #listTimer: ReturnType<typeof setTimeout> | null = null
  /** When the first autosave the queued list refresh is catching up with landed. */
  #listSince: number | null = null
  /** Each list read is numbered, so one answered late cannot replace a newer one. */
  #rowsAsked = 0
  /**
   * Whether the list has been read since the vault was opened. It is read
   * when the journal is first shown, not at the unlock: see `ensureEntries`.
   */
  #entriesLoaded = $state(false)
  #entriesLoading: Promise<void> | null = null
  /**
   * Edits to the open entry, counted, and how many of them the last write
   * that landed carried. Equal means the vault has what is on screen, and
   * moving to another entry, putting the editor away or locking writes
   * nothing.
   */
  #edits = 0
  #savedEdits = 0
  /**
   * The document the last `syncBody` pulled from the editor, kept as it came
   * so the save sends it as it is rather than copying it back out of the
   * reactive `entry`. Used once, by the next write of that same entry.
   */
  #pulled: { of: Entry; body: Entry['body'] } | null = null
  /** Each `openEntry` is numbered, so a slower earlier one cannot land last. */
  #opening = 0
  /** Each choice of app is numbered too, so a `goTo` still waiting for its
   *  view knows if another app was chosen, or the vault locked, meanwhile. */
  #choosing = 0
  /**
   * Set once a failing save has been told to the user, cleared when one
   * lands.
   *
   * `Notices` shows a failed save in the window, which is right and stays,
   * but it can only be seen by somebody looking at the window. This is the
   * case the notification service was added for: the retries have been going
   * for over a minute, the author has walked away, and what they typed is
   * still only in a webview. That has to follow them out of the app.
   */
  #saveAlarmed = false

  /**
   * How to obtain the entry body, registered by the editor.
   *
   * The editor is the owner of the document while it is open. Pushing the
   * serialised JSON into `entry.body` on every keystroke meant walking and
   * copying the whole document per character, and -- because `entry` is deep
   * reactive state -- waking every effect that touches the open entry. The
   * body is pulled once, at save time, instead. See `DocBinding`; the notes
   * app has its own copy of this same slot, for its own editor.
   */
  #body = new DocBinding<Entry['body']>()

  // ── lifecycle ────────────────────────────────────────────────────────

  async start() {
    try {
      await this.#start()
    } finally {
      this.#sayReady()
    }
  }

  /** The shell hides the main window and still needs it to work, so it is told
   *  once that the page did start, whatever screen it got to. */
  #sayReady() {
    if (this.#saidReady || pinned || !WINDOWS_LOCK) return
    this.#saidReady = true
    void api.pageReady().catch(() => {})
  }

  async #start(): Promise<void> {
    // A mock build accepts `?theme=` so the interface can be reviewed in a
    // fixed theme without clicking through to Settings first.
    const forced = isMock ? new URLSearchParams(location.search).get('theme') : null
    this.theme = parseThemeChoice(forced ?? localStorage.getItem('jatayu.theme'))
    this.applyTheme()
    // `?section=` alongside `?theme=`, and for the same reason: so the
    // interface can be opened straight to the app under review.
    const asked = isMock ? new URLSearchParams(location.search).get('section') : null
    // A window of one app shows that app, whatever the main window was last
    // left on. See `appwindow.ts`.
    const section = pinned ?? parseSection(asked ?? localStorage.getItem('jatayu.section'))
    if (section) this.section = section
    const start = ++this.#starts
    const shut = this.#shut
    try {
      const boot = await api.bootstrap()
      if (start !== this.#starts) return
      // Locked while this was being asked: the answer may be from before.
      if (shut !== this.#shut) return await this.#start()
      this.boot = boot
      this.status = boot.status
      this.remote = boot.remote
      this.remotes = boot.remotes
      this.noteOpensItself(boot.opensItself)
      this.noteTrustsLogin(boot.trustsLogin)
      this.error = null
      if (mobileShell) this.pairedNow = localStorage.getItem(PAIRED_NOW)
      // A phone is always looking at a computer's vault (`mobile.rs`), and
      // goes back to the one it last looked at, as a desktop window opens
      // the vault it last had open -- unless it was just told to stop, when
      // it shows the computers it knows instead. Not reached: the error
      // screen, which offers to try again or to pair with another.
      const lastId = localStorage.getItem(LAST_REMOTE)
      const last = boot.remotes.find((r) => r.id === lastId) ?? boot.remotes.at(-1)
      // A phone that holds a vault itself opens that, not a computer's.
      if (
        mobileShell &&
        !boot.remote &&
        !(boot.local && boot.vaultExists) &&
        last &&
        !this.stayAway
      ) {
        // A background launch may run the page; do not attach a session or
        // send the device key until the app is actually visible.
        if (typeof document === 'undefined' || document.visibilityState !== 'hidden') {
          await this.reconnectRemote(last.id)
        } else {
          const onceVisible = () => {
            if (document.visibilityState !== 'visible') return
            document.removeEventListener('visibilitychange', onceVisible)
            void this.reconnectRemote(last.id)
          }
          document.addEventListener('visibilitychange', onceVisible)
        }
        return
      }
      if (!boot.vaultExists && !boot.remote) {
        // Setting a vault up is the main window's to do.
        if (pinned) await this.#handOver()
        else this.screen = 'setup'
      } else if (boot.status?.unlocked && !boot.windowsLocked) {
        if (WINDOWS_LOCK) this.screenOnly = false
        await this.enterMain(shut)
      } else {
        if (WINDOWS_LOCK) {
          if (this.screen === 'main' || this.screen === 'onboarding') this.#teardown()
          // An open vault behind a locked window asks only who is there.
          this.screenOnly = boot.status?.unlocked === true
        }
        this.screen = 'locked'
      }
    } catch (e) {
      if (start !== this.#starts) return
      // The main window says what went wrong, and has the ways out of it.
      if (pinned) return await this.#handOver()
      // Deliberately NOT the setup screen. "Create a journal" in response to
      // a backend failure invites the user to make a second vault while the
      // first one is sitting there intact but unreachable -- and it reads as
      // though their entries are gone. Say what actually happened instead.
      this.fail(e)
      this.screen = 'error'
    }
  }

  /**
   * Connect to a vault on another computer, from a pairing link.
   *
   * The link is what somebody copied from that machine's settings, or scanned.
   * It carries the address, a one-time code, and the certificate to pin -- so
   * the check that this is the right computer happens before anything secret
   * is sent. See `jatayu_server::client::RemoteClient::pair`. The vault's
   * password goes with the code: that computer checks it before it adds this
   * one, and a wrong one leaves the code good to try again. `desktop` is the
   * person's yes to Jatayu there using this computer.
   */
  async connectRemote(link: string, password: string, desktop = false) {
    this.screen = 'loading'
    try {
      const connected = await api.connectRemote(link, password, desktop)
      this.#paired(connected)
      await this.afterConnect(connected)
    } catch (e) {
      this.failedRemote = { id: null }
      this.fail(e)
      this.screen = 'error'
    }
  }

  /**
   * Sign in to a server holding several people's vaults, by name and
   * password. See `jatayu_server::client::RemoteClient::login`.
   */
  async connectRemoteLogin(link: string, user: string, password: string, desktop: boolean) {
    this.screen = 'loading'
    try {
      const connected = await api.connectRemoteLogin(link, user, password, desktop)
      this.#paired(connected)
      await this.afterConnect(connected)
    } catch (e) {
      this.failedRemote = { id: null }
      this.fail(e)
      this.screen = 'error'
    }
  }

  /**
   * Join a server with an invitation. The connection is made at once, but
   * the person is held on the recovery code page until they have said they
   * wrote it down: it is shown this once only.
   */
  async enrollRemote(link: string, code: string, password: string, desktop: boolean) {
    this.screen = 'loading'
    try {
      const { recoveryCode, ...connected } = await api.enrollRemote(link, code, password, desktop)
      // Only once the server has made the person: a failed join must not
      // leave the next vault opened -- an old one, perhaps -- marked new.
      // Setup comes next, and offers what is on the phone (`PhoneWelcome`).
      this.#joined = true
      await this.afterConnect(connected, recoveryCode)
    } catch (e) {
      this.#joined = false
      this.failedRemote = { id: null }
      this.fail(e)
      this.screen = 'error'
    }
  }

  /**
   * A new password set with the recovery code, from a device that is not
   * paired. As joining does, the person is held on the page of the code that
   * replaces the one used.
   */
  async recoverRemote(
    link: string,
    user: string,
    code: string,
    password: string,
    desktop: boolean,
    signOutOthers: boolean,
  ) {
    this.screen = 'loading'
    try {
      const { recoveryCode, ...connected } = await api.recoverRemote(
        link,
        user,
        code,
        password,
        desktop,
        signOutOthers,
      )
      this.#paired(connected)
      await this.afterConnect(connected, recoveryCode)
    } catch (e) {
      this.failedRemote = { id: null }
      this.fail(e)
      this.screen = 'error'
    }
  }

  /** A phone was just joined to a vault elsewhere: it is welcomed there once
   *  (`PhoneWelcome`), even if the app is shut before it is. */
  #paired({ connection }: Connected) {
    if (!mobileShell) return
    this.pairedNow = connection.id
    localStorage.setItem(PAIRED_NOW, connection.id)
  }

  /** It has been, or there was nothing to show. */
  welcomed() {
    this.pairedNow = null
    localStorage.removeItem(PAIRED_NOW)
  }

  /**
   * Show a recovery code, then carry on with `then` once it is acknowledged.
   * Given `without`, the page also offers to do without one, which undoes it.
   */
  showRecovery(code: string, then: () => Promise<void>, without?: () => Promise<void>) {
    this.recovery = { code, then, without, shut: this.#shut }
    this.screen = 'recovery'
  }

  /** The person has written the code down: drop it, and go on. The windows'
   *  lock leaves this page up, or the code would be lost, and takes hold as it
   *  goes. */
  async finishRecovery() {
    const held = this.recovery
    if (!held) return
    const locked = held.shut !== this.#shut && (await this.#stillLocked())
    // Pressed twice.
    if (this.recovery !== held) return
    this.recovery = null
    if (locked) await this.#hide()
    else await held.then()
  }

  /** Whether the windows are under their lock now, or cannot say. */
  async #stillLocked(): Promise<boolean> {
    if (!WINDOWS_LOCK) return false
    try {
      return (await api.bootstrap()).windowsLocked === true
    } catch {
      return true
    }
  }

  /** They would rather have none: take it back off the vault, and go on. */
  async declineRecovery() {
    await this.recovery?.without?.()
    // Asked and answered, so Home doesn't ask again.
    const setup = this.setup
    if (setup)
      this.setup = await api.saveSetupProgress({ ...setup, done: [...setup.done, 'recovery'] })
    await this.finishRecovery()
  }

  /** A new vault's recovery code, made while its password is still at hand.
   *  None if it can't be: the vault is made and opens, and Settings → Security
   *  offers one again. */
  async #firstRecoveryCode(password: string): Promise<string | null> {
    try {
      const { code } = await api.setRecoveryCode(password)
      // Whether there is one is in the status, which Home and the lock screen
      // go by, and creating the vault answered before there was.
      await this.refreshStatus()
      return code
    } catch {
      return null
    }
  }

  #withoutRecovery(password: string): () => Promise<void> {
    return async () => {
      await api.clearRecoveryCode(password)
      await this.refreshStatus()
    }
  }

  /**
   * Choose a new password with the recovery code, from the lock screen.
   * Unlocks with it, then shows the NEW recovery code -- the one used is
   * spent -- before entering the vault.
   */
  async resetWithRecovery(code: string, next: string, signOutOthers = false, user?: string) {
    this.error = null
    if (isWeb) return this.#resetInBrowser(code, next, signOutOthers, user)
    // Held as `unlock` holds it: the shell lifts its lock over the windows for
    // this, and that must not start the page again under the new code.
    this.unlocking = true
    this.#starts++
    try {
      let made: { code: string }
      try {
        made = await api.resetPasswordWithRecovery(code, next)
      } catch (e) {
        if (gapOf(e)) this.fail(e)
        throw e
      }
      // The password is changed by now and the new code has to be shown, so
      // nothing that fails after this may lose it.
      let failed: string | null = null
      try {
        this.status = await api.unlock(next)
      } catch (e) {
        failed = errorMessage(e)
      }
      if (signOutOthers) await this.signOutOtherDevices()
      this.screenOnly = false
      this.showRecovery(made.code, async () => {
        if (failed === null) return this.enterMain()
        this.screen = 'locked'
        this.error = failed
      })
    } finally {
      this.unlocking = false
    }
  }

  /** A browser that is not signed in: the server does all of it at once, and
   *  signs this browser in where the vault is open. */
  async #resetInBrowser(code: string, password: string, signOutOthers: boolean, user?: string) {
    const made = await recoverInBrowser({ user, code, password, signOutOthers })
    if (made.status) this.status = made.status
    this.screenOnly = false
    this.showRecovery(made.recoveryCode, async () => {
      if (made.status?.unlocked) await this.enterMain()
      else this.screen = 'locked'
    })
  }

  /** Unpair every other device and browser of this person's, after their
   *  password changed. A failure is said and nothing else: the password
   *  stands, and each can still be removed under Settings → Devices. */
  async signOutOtherDevices() {
    try {
      await api.signOutOtherDevices()
    } catch {
      notify.error('Your other devices are still signed in', {
        body: 'Your password was changed. Remove them in Settings → Devices.',
      })
    }
  }

  /** Reconnect to one this copy has paired with before. */
  async reconnectRemote(id: string) {
    this.screen = 'loading'
    try {
      await this.afterConnect(await api.reconnectRemote(id))
    } catch (e) {
      this.failedRemote = { id }
      this.fail(e)
      this.screen = 'error'
    }
  }

  private async afterConnect({ status, connection }: Connected, recoveryCode?: string) {
    this.status = status
    // The connection the backend actually attached, by identity. Matching it
    // out of the list by the vault's *name* was wrong for anybody with two
    // machines each holding a vault called "Journal", which is the default.
    this.remote = connection
    this.may = null
    // What the last connection's person chose about this computer's login is
    // not this one's: off, the stricter answer, until the shell says
    // otherwise below -- and off still if it cannot be asked.
    this.noteTrustsLogin(false)
    this.remotes = await api.remotes()
    this.stayAway = false
    localStorage.setItem(LAST_REMOTE, connection.id)
    // Whether the vault opens itself is the connection's own answer (the
    // shell keeps a device key per connection), read at bootstrap; a window
    // that connects from inside Settings never bootstraps again, so it asks
    // here -- otherwise the unlock switch and the auto-lock gate would read
    // the vault this window had before.
    let windowsLocked = false
    try {
      const boot = await api.bootstrap()
      windowsLocked = WINDOWS_LOCK && boot.windowsLocked === true
      this.noteOpensItself(boot.opensItself)
      this.noteTrustsLogin(boot.trustsLogin)
      // Where the vault is and what that machine can do are the computer's
      // now, not the answer the phone gave about itself as it started:
      // `local` and `capabilities` are what `can` and the phone's own
      // choices (a folder on this phone, its notifications) are read from.
      if (this.boot) {
        const { local, capabilities, ownVaultAside } = boot
        this.boot = { ...this.boot, local, capabilities, ownVaultAside }
      }
    } catch {
      // Only the switch's starting value; the connection itself is made.
    }
    this.failedRemote = null
    this.error = null
    const carryOn = async () => {
      if (status.unlocked && !windowsLocked) await this.enterMain()
      else {
        if (status.unlocked && windowsLocked) this.screenOnly = true
        this.screen = 'locked'
      }
    }
    if (recoveryCode) this.showRecovery(recoveryCode, carryOn)
    else await carryOn()
  }

  /** Stop looking at another computer's vault. The pairing survives. */
  async disconnectRemote() {
    await api.disconnectRemote()
    this.may = null
    this.remote = null
    this.stayAway = true
    await this.start()
  }

  /** Say whether Jatayu on the computer the connection `id` is to may use
   *  this one. */
  async setLendsDesk(id: string, on: boolean) {
    try {
      await api.setLendsDesk(id, on)
    } catch (e) {
      this.fail(e)
      return
    }
    this.remotes = this.remotes.map((r) => (r.id === id ? { ...r, lendsDesk: on } : r))
    if (this.remote?.id === id) this.remote = { ...this.remote, lendsDesk: on }
  }

  /** Forget a pairing: the connection and the token in the keychain. */
  async forgetRemote(id: string) {
    await api.forgetRemote(id)
    this.remotes = await api.remotes()
    if (this.remote?.id === id) {
      this.may = null
      this.remote = null
      this.stayAway = true
      await this.start()
    }
  }

  /**
   * Re-read the vault's status word without reloading anything else.
   *
   * What a settings change on another machine costs: capabilities, the
   * auto-lock, whether the vault is still writable.
   */
  async refreshStatus() {
    try {
      this.status = await api.status()
    } catch {
      // A status that could not be read changes nothing on screen. Whatever
      // made it fail will be reported by the next call that matters.
    }
  }

  /**
   * How much room the vault's pictures and other attachments take.
   *
   * Not in `status`, which is read at every unlock and every settings change
   * and so no longer counts it: the count walks every file in the media
   * folder. Asked for by the two pages that show it, when they are shown.
   * `null` when it cannot be told.
   */
  async mediaBytes(): Promise<number | null> {
    try {
      return (await callCommand<StoreStats>('vault_stats')).blobBytes
    } catch {
      // A backend too old to answer, or the review build's stand-in: what
      // the status still says, if it says anything.
      return this.status?.stats?.blobBytes || null
    }
  }

  /**
   * The vault locked, and not because anybody here asked.
   *
   * Under server mode the machine holding the vault decides: its idle timer,
   * or somebody locking it there. Every window looking at it has to leave, and
   * the local `lock()` path is wrong for this -- it would try to lock a vault
   * that is already locked and, worse, would do it over the wire.
   */
  async lockedElsewhere() {
    // This window is putting another vault in place of that one.
    if (this.switching) return
    this.#teardown()
    this.screenOnly = false
    this.screen = 'locked'
  }

  /** Register state to be dropped when the vault locks. */
  onLock(reset: () => void) {
    this.#resetHooks.push(reset)
  }

  /**
   * Register a debounced writer to be emptied before anything is given up.
   *
   * Called from a store's constructor, beside its `onLock`. See `flushAll`.
   */
  onFlush(flush: () => Promise<unknown>) {
    this.#flushHooks.push(flush)
  }

  /**
   * Write out everything anybody has typed, everywhere.
   *
   * What a lock, an explicit save and the close handshake all need. `flush`
   * above is the *journal entry* alone, which is the right thing when the
   * journal is switching entries and the wrong thing at every moment the
   * interface is about to stop holding what it has.
   *
   * `allSettled`, because one store failing to write must not stop the others
   * from trying: the alternative is a save that gave up on four apps because
   * the first one it reached had a conflict on screen.
   */
  async flushAll(): Promise<void> {
    await Promise.allSettled([this.flush(), ...this.#flushHooks.map((f) => f())])
  }

  /** Does this vault's backend carry the task domain? */
  get supportsTasks(): boolean {
    return this.status?.capabilities?.tasks === true
  }

  /**
   * Can this vault run the calendar app?
   *
   * *Both* domains, not just the calendar one. The grid draws time blocks --
   * which live in the task domain and always have -- underneath events from
   * subscribed calendars. A backend with one and not the other could not
   * draw a calendar worth the name, so the app is offered only for the pair.
   */
  get supportsCalendar(): boolean {
    return this.supportsTasks && this.status?.capabilities?.calendars === true
  }

  /**
   * Does this vault's backend carry the library?
   *
   * One capability, not a pair as the calendar needs. Nothing in the library
   * reads a task or an event -- a shelf is its own three records -- so it is
   * offered on any backend that carries the domain.
   */
  get supportsLibrary(): boolean {
    return this.status?.capabilities?.library === true
  }

  /**
   * Does this vault hold trackers and their readings?
   *
   * One capability rather than a pair: both halves of the domain — the
   * definitions and the numbers — are answered by the same store. It gates
   * the chips under an entry, the tracking section of a journal's settings,
   * the marks on the calendar, and the Overview's habits.
   */
  get supportsTrackers(): boolean {
    return this.status?.capabilities?.trackers === true
  }

  /**
   * Can this vault run the Overview?
   *
   * A pair, as the calendar needs. The app is a view over what the other
   * apps store — where the week went, which goals have gone quiet, which
   * habits are holding — and the two halves of that come from the purpose
   * domain and the tracking one. A backend with areas and no readings could
   * draw half of it, and half of a balance report is a report that is
   * wrong rather than short.
   */
  get supportsOverview(): boolean {
    return this.status?.capabilities?.purpose === true && this.supportsTrackers
  }

  /**
   * Does this vault hold notes?
   *
   * Independent of everything else: nothing in the notes app reads a task or
   * an entry, so it is offered on any backend that carries the domain.
   */
  get supportsNotes(): boolean {
    return this.status?.capabilities?.notes === true
  }

  /**
   * Does this vault hold the assistant's standing work?
   *
   * Separate from `supportsAssistant`: a backend could hold conversations and
   * not routines, and the rail would still work. The Assistant app is offered
   * on the first; its routines pane is drawn on the second.
   */
  get supportsRoutines(): boolean {
    return this.status?.capabilities?.routines === true
  }

  /**
   * Can the assistant here take work on in the background?
   *
   * Its own flag rather than `supportsRoutines`, though both are the
   * assistant's standing work: the Markdown backend stores no jobs, and a
   * vault that has routines may still not have this table. Without it
   * `start_research` is not offered, so there is nothing to draw. See
   * `docs/plans/jobs.md`.
   */
  get supportsJobs(): boolean {
    return this.status?.capabilities?.jobs === true
  }

  /** Backend carries proposals -- see `docs/plans/dreaming.md`. */
  get supportsProposals(): boolean {
    return this.status?.capabilities?.proposals === true
  }

  /**
   * Does this vault hold the assistant's own records at all?
   *
   * The same flag the rail reads. The Assistant app needs nothing more: even
   * without routines it has a memory list and a thread history.
   */
  get supportsAssistant(): boolean {
    return this.status?.capabilities?.agent === true
  }

  /**
   * Can this vault run the Mail app?
   *
   * `capabilities.mail` is a backend implementing the mail domain, and per
   * its own doc a backend that carries it carries `accounts` too -- there is
   * nowhere to keep the credential a synced mailbox needs otherwise. So this
   * reads as "accounts exist or accounts are supported": once the backend
   * can hold a mailbox at all, the app is offered, empty inbox and all, so
   * the first thing anybody sees there can be "add an account".
   */
  get supportsMail(): boolean {
    return this.status?.capabilities?.mail === true
  }

  /**
   * Can this vault run the Feed?
   *
   * One capability. The app needs nothing from another domain to be useful:
   * a feed on a web page, or Hacker News, is read with no account anywhere.
   * Newsletters are the one thing that does -- they are mail -- and are
   * offered on `supportsMail` as well, in the Feed's own store, not here.
   */
  get supportsNews(): boolean {
    return this.status?.capabilities?.news === true
  }

  /**
   * Can this vault run Money?
   *
   * One capability, as the Feed needs. Nothing in it reads another domain:
   * an account kept by hand and filled from a bank's file works with no
   * Plaid keys and no account anywhere, so the app is offered on any backend
   * that can hold the records, and linking a bank is something it offers
   * from inside.
   */
  get supportsMoney(): boolean {
    return this.status?.capabilities?.money === true
  }

  /**
   * Can this vault keep screen time?
   *
   * One capability, as Money's. Whether *this computer* records any is a
   * separate question the shell answers (`screentime_status`): a vault can
   * show what a laptop recorded to a window that records nothing itself.
   */
  get supportsScreenTime(): boolean {
    return this.status?.capabilities?.screentime === true
  }

  /**
   * Can this vault keep files?
   *
   * One capability, as Money's: the catalog and the files folder, which every
   * app that keeps a file writes through (`docs/plans/files.md`). Whether the
   * folder is set up, and whether this window may pick files by path, are
   * questions `files_status` answers.
   */
  get supportsFiles(): boolean {
    return this.status?.capabilities?.files === true
  }

  /**
   * Can this vault run Health?
   *
   * One capability, as Money's and Screen time's. Nothing in it needs a
   * device: what a watch or an export brings is added from inside, and a
   * vault with none is a place to keep medications, results and meals by
   * hand.
   */
  get supportsHealth(): boolean {
    return this.status?.capabilities?.health === true
  }

  /** Whether this vault can keep topics, cards and cases. */
  get supportsPractice(): boolean {
    return this.status?.capabilities?.practice === true
  }

  /**
   * Is this section available on the vault that is open?
   *
   * Reads `apps.ts`'s registry rather than a switch of its own: that used to
   * be a chain of `if`s with a `true` at the end, which answered "yes" for
   * anything it had not been told about, so an app added without a line here
   * was offered on a backend that cannot carry it and failed at the first
   * query. `APPS` does not compile until the new section says what it needs.
   */
  canShow(section: Section): boolean {
    // The journal is never switched off: it is the one app every backend
    // carries, and where a vault lands when nothing else can show.
    const off = section !== 'journal' && (this.setup?.appsOff ?? []).includes(section)
    return APPS[section].supported(this) && !off
  }

  /**
   * Start the wizard's record for a vault made or joined just now. A failure
   * is not a reason to stop somebody using the vault they just made: the
   * wizard is simply not shown.
   */
  async beginSetup(start: { audience: Audience; devices: boolean }) {
    try {
      this.setup = await api.saveSetupProgress({
        done: [],
        skipped: [],
        finished: false,
        dismissed: false,
        audience: start.audience,
        devices: start.devices,
        appsOff: [],
      })
    } catch {
      this.setup = null
    }
  }

  /** Read the wizard's record; an older server that has none answers null. */
  async loadSetup() {
    try {
      this.setup = await api.setupProgress()
    } catch {
      this.setup = null
    }
  }

  /** Whether the vault just opened is one to walk through the wizard. */
  get setupPending(): boolean {
    return !pinned && this.setup != null && !this.setup.finished
  }

  /** The apps opened, oldest first, and where in them this one is. */
  #trail: Section[] = []
  #trailAt = 0

  /** The app `by` steps along the ones visited, if this vault still has it. */
  visited(by: -1 | 1): Section | null {
    const section = this.#trail[this.#trailAt + by]
    return section && this.canShow(section) ? section : null
  }

  /** Back to the app before, and forward again: Ctrl/Cmd [ and ]. */
  revisit(by: -1 | 1) {
    const section = this.visited(by)
    if (!section) return
    this.#trailAt += by
    this.setSection(section)
  }

  /** Remember a move to `section`. Going back and then somewhere else drops
   *  what was ahead, as it does in a browser. */
  #follow(section: Section) {
    if (this.#trail.length === 0) this.#trail = [this.section]
    if (this.#trail[this.#trailAt] === section) return
    this.#trail = [...this.#trail.slice(0, this.#trailAt + 1), section].slice(-50)
    this.#trailAt = this.#trail.length - 1
  }

  setSection(section: Section) {
    if (!this.canShow(section)) return
    this.#choosing++
    // A window of one app shows no other: the main window comes forward to
    // show it instead. Nor does it remember its own app as the last one
    // open -- that is the main window's to come back to.
    if (pinned) {
      if (section !== pinned) void api.showInMain({ section }).catch(() => {})
      return
    }
    this.#follow(section)
    this.section = section
    sectionPref.set(section)
    // Choosing an app is how Settings is left, the same as the close button
    // or Escape -- see `SettingsView.svelte`'s header comment. Every way of
    // picking a section funnels through here (the app bar, every `g`-chord,
    // the palette, "the next app", a widget's own "open this"), so this is
    // the one place that has to say it rather than each of those repeating
    // it. Harmless when Settings was already closed.
    panels.closeSettings()
  }

  /**
   * Switch to a section and wait until it is actually on screen.
   *
   * What a quick action from outside the window needs and a click on the
   * sidebar does not: an app's view is what starts its store and holds its
   * capture field, and both are gone until the next render. Returns false
   * if the open vault cannot show that app at all, so a caller can stop
   * rather than act on the wrong screen.
   */
  async goTo(section: Section): Promise<boolean> {
    if (this.screen !== 'main' || !this.canShow(section)) return false
    // In a window of one app, another app is the main window's to show --
    // and whatever the caller meant to do there next has no store here to
    // do it in, so it is told to stop.
    if (pinned && section !== pinned) {
      this.setSection(section)
      return false
    }
    // An app's view is loaded the first time it is shown (`views.svelte.ts`):
    // it has to have arrived for the tick below to put it on screen. Which
    // takes a moment, and whatever happened in it wins over this older ask:
    // another app chosen, or the vault locked.
    const asked = ++this.#choosing
    await views.ensure(section)
    if (asked !== this.#choosing || this.screen !== 'main') return false
    this.setSection(section)
    // A view that could not be loaded: the stage says so, and the caller
    // has nothing there to act on.
    if (!views.view(section)) return false
    await tick()
    return true
  }

  /**
   * Move to the next app the open vault can offer, down the bar and then
   * the Assistant at its foot. What Ctrl/Cmd J does.
   *
   * A cycle rather than a toggle, now that there are more than two, and it
   * skips what the backend does not carry -- so on a vault whose backend
   * holds journals only, the shortcut is a no-op rather than a way to reach
   * a screen that cannot work.
   */
  nextSection() {
    if (pinned) return
    const available = [...BAR_ORDER, 'assistant' as const].filter((s) => this.canShow(s))
    if (available.length < 2) return
    const at = available.indexOf(this.section)
    this.setSection(available[(at + 1) % available.length]!)
  }

  /** Say that `e` went wrong. */
  fail(e: unknown) {
    const said = errorMessage(e)
    const gap = gapOf(e)
    this.error = said
    this.#gap = gap && { said, gap }
  }

  /**
   * Try what failed again: the connection to another computer, or else the
   * initial handshake -- which on a phone goes back to that computer by
   * itself, and on a desktop opens this computer's own vault (`goBack`).
   */
  async retry() {
    const id = this.failedRemote?.id
    if (id && !mobileShell) await this.reconnectRemote(id)
    else await this.goBack()
  }

  /** Leave a failure behind and start over. */
  async goBack() {
    this.failedRemote = null
    this.screen = 'loading'
    this.error = null
    await this.start()
  }

  /** From the error screen on a phone: pair with a computer, or pick another
   *  one it already knows, rather than trying the last one again. */
  chooseComputer() {
    this.error = null
    this.screen = 'setup'
  }

  /** Whether the window is drawing a dark theme: what a mail body or a feed
   *  story asks before it is rendered to match. */
  get dark(): boolean {
    return themeInfo(this.shown).scheme === 'dark'
  }

  /** The colours a framed document -- a mail body, a feed story -- is drawn
   *  in for the theme on screen. Reactive, so a renderer that reads it is
   *  redrawn by a change between two light themes as well as to dark. */
  get frame(): Frame {
    return themeInfo(this.shown).frame
  }

  applyTheme() {
    this.shown = resolveTheme(this.theme)
    showTheme(this.shown)
    themePref.set(this.theme)
    tellShellTheme(this.dark, this.theme === 'system')
    // The panel in the corner of the screen draws its cards in this theme.
    // The main window's to say, on a desktop: a window of one app follows
    // this one's choice already, and a phone or a browser has no panel.
    if (hasShell && !mobileShell && !pinned) void api.setPanelTheme(this.shown).catch(() => {})
  }

  setTheme(t: typeof this.theme) {
    this.theme = t
    this.applyTheme()
  }

  async createVault(opts: {
    path: string
    name: string
    backend: string
    settings?: Record<string, string>
    password: string | null
  }) {
    this.error = null
    try {
      this.status = await api.createVault(opts)
      await this.beginSetup({ audience: 'justMe', devices: false })
      const code = opts.password === null ? null : await this.#firstRecoveryCode(opts.password)
      if (code)
        this.showRecovery(code, () => this.enterMain(), this.#withoutRecovery(opts.password!))
      else await this.enterMain()
    } catch (e) {
      this.error = errorMessage(e)
      throw e
    }
  }

  /**
   * Set while this window puts another vault in place of the open one, so that
   * the old one locking behind it is not taken for being locked out.
   */
  switching = false

  /** Leave this vault for the one at `path`. What was typed is written first,
   *  and nothing of the old one is left on screen. */
  async #switchTo(path: string) {
    await this.flushAll()
    this.switching = true
    try {
      this.#teardown()
      this.error = null
      this.screenOnly = false
      this.screen = 'loading'
      this.status = await api.switchVault(path)
    } finally {
      this.switching = false
    }
  }

  /**
   * Open a vault just restored from a backup, with what opened the backup.
   *
   * With neither a password nor a recovery code, a vault that has a password
   * is left at its lock screen. Never rejects: by now the vault is on disk,
   * and a failure to open it is said on the screen `start` arrives at.
   */
  async openRestored(vault: {
    path: string
    password: string | null
    recovery: { code: string; next: string } | null
  }) {
    this.unlocking = true
    let made: string | null = null
    try {
      await this.#switchTo(vault.path)
      if (vault.recovery) {
        const { code, next } = vault.recovery
        made = (await api.resetPasswordWithRecovery(code, next)).code
        this.status = await api.unlock(next)
      } else if (!this.status?.unlocked && vault.password !== null) {
        this.status = await api.unlock(vault.password)
      }
      if (!this.status?.unlocked) return await this.start()
      // Whether it opens by itself is about this vault, not the one before.
      this.boot = await api.bootstrap()
      this.noteOpensItself(this.boot.opensItself)
      if (made) this.showRecovery(made, () => this.enterMain())
      else if (WINDOWS_LOCK && this.boot.windowsLocked) await this.start()
      else await this.enterMain()
    } catch (e) {
      const carryOn = async () => {
        await this.start()
        this.error = errorMessage(e)
      }
      // The code on their paper stopped working when this one was made, so it
      // is shown whatever went wrong after.
      if (made) this.showRecovery(made, carryOn)
      else await carryOn()
    } finally {
      this.unlocking = false
    }
  }

  /** Open another vault on this computer in place of this one, by way of its
   *  own lock screen: `api.otherVaults` says which there are. */
  async openOtherVault(path: string) {
    let failed: string | null = null
    try {
      await this.#switchTo(path)
    } catch (e) {
      failed = errorMessage(e)
    }
    await this.start()
    if (failed) this.error = failed
  }

  /**
   * Come back in.
   *
   * Two different questions wearing one screen. If the vault behind this
   * window is still open -- because only *this* window's screen went dark,
   * and the machine holding the vault carried on serving it to the phone in
   * the other room and to the assistant's own scheduler -- then all that is
   * needed is proof of the person, and `verify_password` gives it without
   * opening or closing anything. If the vault is genuinely locked, this is an
   * unlock. Both cost the same Argon2 derivation and both count against the
   * same lockout, so neither is the cheap way in.
   */
  async unlock(password: string, user?: string) {
    this.error = null
    // Held across the whole thing, including `enterMain`. The backend raises a
    // lock-state event for this unlock, and the live router must not answer it
    // by starting a second load of the same lists beside this one.
    this.unlocking = true
    // A start still being answered was asked before this password.
    this.#starts++
    const shut = this.#shut
    try {
      // Asked now where the windows lock together: since this screen came up
      // the vault may have been locked from elsewhere, or opened from a phone.
      const open = WINDOWS_LOCK ? (await api.status()).unlocked : this.screenOnly
      if (open) {
        await api.verifyPassword(password)
        this.status = await api.status()
      } else {
        this.status = await api.unlock(password, user)
      }
      this.screenOnly = false
      await this.enterMain(shut)
    } catch (e) {
      this.fail(e)
      throw e
    } finally {
      this.unlocking = false
    }
  }

  /**
   * Hide what this window is showing, and leave the vault open.
   *
   * What `Ctrl/Cmd L` and the idle timer do. The teardown is the same one
   * `#lock` does -- decrypted content must not sit behind a lock screen -- but
   * no `lock` is sent, because the vault is not this window's to close. Other
   * windows keep working and the assistant keeps its appointments.
   *
   * On a phone with the app lock on it is that lock instead: the cover goes
   * up, and Face ID or the passcode opens it again. Nothing is torn down and
   * no password is asked for, so More → Lock and the idle timer lock the
   * same way. The cover is first, and does not wait for what is open to be
   * written: that goes to the computer, which may be slow to answer or gone,
   * and none of it is lost by staying where it is.
   */
  async lockScreen() {
    if (appLock.on && this.screen === 'main') {
      await Promise.all([appLock.lock(), this.flushAll()])
      return
    }
    if (this.#locking || this.screen !== 'main') return
    this.#locking = true
    try {
      // A vault with no password has nothing to prove anybody by, so only
      // this window hides.
      if (WINDOWS_LOCK && (await this.#lockWindows(false))) this.#shut++
      await this.#hide()
    } finally {
      this.#locking = false
    }
  }

  #hide(): Promise<void> {
    return (this.#hiding = this.#hideNow())
  }

  async #hideNow() {
    await this.flushAll()
    this.#teardown()
    // In a browser on web access, a dark screen is a signed-out session
    // too: the cookie that could have carried on reading is ended on the
    // server, so coming back needs the password whoever is holding the
    // phone. `verify_password` then opens a fresh one -- see `web.ts`.
    if (isWeb) await signOut()
    this.screenOnly = true
    this.screen = 'locked'
  }

  /** Lock every window here, and with `wait` let the others finish writing.
   *  False for a vault with no password, which has no lock. A shell that
   *  cannot be asked leaves this window to lock itself. */
  async #lockWindows(wait: boolean): Promise<boolean> {
    try {
      return await api.lockWindows(wait)
    } catch {
      return true
    }
  }

  /** The shell's word that the windows here were locked, from whichever of
   *  them or by this one, or that the lock was lifted. */
  async onWindowsLocked(locked: boolean) {
    if (!WINDOWS_LOCK) return
    if (!locked) {
      if (this.screen === 'locked' && !this.unlocking) await this.start()
      return
    }
    this.#shut++
    try {
      // Setting up shows what is in the vault too, and starts again where it
      // was. A recovery code stays: see `finishRecovery`.
      const open = this.screen === 'main' || this.screen === 'onboarding'
      if (this.#locking || !open) return await this.#hiding
      this.#locking = true
      try {
        await this.#hide()
      } finally {
        this.#locking = false
      }
    } finally {
      // The one that locked them may be waiting to close the vault.
      void api.windowHidden().catch(() => {})
    }
  }

  /**
   * The Lock button, in the app bar and under More: the whole vault -- or on a
   * phone with the app lock on, the app alone, since that is what asks the
   * person back in.
   */
  async lockNow() {
    await (appLock.on ? this.lockScreen() : this.lock({ byHand: true }))
  }

  /**
   * Lock the vault. `byHand` is the person's own press, as against a lock sent
   * because something found the vault locked: see `#lock`.
   */
  async lock({ byHand = false }: { byHand?: boolean } = {}) {
    // Re-entrant: `flush` below routes a "locked" failure back here, and the
    // auto-lock poll can arrive while a manual lock is already in flight.
    if (this.#locking) return
    this.#locking = true
    try {
      await this.#lock(byHand)
    } finally {
      this.#locking = false
    }
  }

  async #lock(byHand: boolean) {
    // The person's own press locks the windows too, and first: the others
    // write out what they hold while the vault still takes it.
    if (byHand && WINDOWS_LOCK) {
      await this.#lockWindows(true)
      this.#shut++
    }
    // Write before dropping anything, or a lock taken within the autosave
    // window throws away whatever was typed in it. *Everything*, not just the
    // open entry: `#teardown` below blanks every app's store, so a note or a
    // task half-written a moment ago has nowhere left to be written from.
    await this.flushAll()
    this.#teardown()
    // A phone keeps the key of a vault of its own, so that it opens by itself.
    // The person's own Lock has the key forgotten, and the shell is told this
    // is that press. With the app lock on, the key stays.
    this.status =
      byHand && mobileShell && !appLock.on
        ? await callCommand<VaultStatus>('lock', { byHand: true })
        : await api.lock()
    this.screenOnly = false
    this.screen = 'locked'
  }

  /**
   * Drop decrypted content from the interface.
   *
   * Shared by all three ways out of the main screen -- this window locking its
   * screen, this window locking the vault, and the vault being locked
   * somewhere else -- because forgetting one of the lists would be a leak
   * behind a lock screen, and three copies of the sweep is three chances to.
   */
  #teardown() {
    this.stopTimers()
    // A retry scheduled by a failed save has nothing left to write once the
    // entry below is dropped, and would fire against a locked vault.
    if (this.#saveTimer) clearTimeout(this.#saveTimer)
    this.#saveTimer = null
    this.#retryDelay = null
    this.#baseVersion = null
    this.#untouched = null
    this.#unstored = null
    this.#savedEdits = this.#edits
    this.#pulled = null
    // A list or an entry still being read lands on nothing: its answer is
    // vault contents, and the screen is about to be the lock screen.
    this.#opening++
    this.#choosing++
    this.#rowsAsked++
    this.#entriesLoading = null
    this.conflict = false
    for (const reset of this.#resetHooks) reset()
    this.entry = null
    this.entries = []
    this.#entriesLoaded = false
    this.journals = []
    this.results = []
    this.query = ''
    this.selectedEntry = null
  }

  /** A window of one app has nothing of its own to show for this: the main
   *  window comes forward, on the app's switch if `off` names it, and this one
   *  closes through the same save as any other close. */
  async #handOver(off?: Section) {
    this.screen = 'loading'
    await api.showInMain({ main: true, section: off }).catch(() => {})
    windowControls.close()
  }

  private async enterMain(shut = this.#shut) {
    // A shared server says what its computer can do only to somebody signed
    // in, so a browser that started at the lock screen asks again now.
    if (isWeb && this.boot && !this.boot.capabilities) {
      try {
        const { capabilities } = await api.bootstrap()
        this.boot = { ...this.boot, capabilities }
      } catch {
        // Nothing the computer might do is offered until the page is reloaded.
      }
    }
    // Before setup, which offers only what this window may change.
    await this.loadMay()
    if (this.#joined) {
      this.#joined = false
      await this.beginSetup({ audience: 'justMe', devices: false })
    } else {
      await this.loadSetup()
    }
    // Locked meanwhile: the lock screen stays, or the start is made again.
    if (shut !== this.#shut) {
      if (this.screen === 'loading') await this.start()
      return
    }
    if (pinned) {
      if (this.setup && !this.setup.finished) return this.#handOver()
      if (!this.canShow(pinned)) return this.#handOver(pinned)
    }
    this.screen = this.setupPending ? 'onboarding' : 'main'
    // A vault opened on a backend that stores journals only cannot show the
    // section the last one left us in.
    if (!this.canShow(this.section)) this.section = 'journal'
    await this.refreshJournals()
    // Locked while they were being read: they go again.
    if (shut !== this.#shut) {
      this.journals = []
      return
    }
    this.startLockTimers()
    // The journal's list and its newest page: read now if the journal is
    // what is showing, and otherwise once the window is idle, so it is
    // still instant when somebody switches to it. A window of another app
    // alone never shows the journal, and never reads them.
    if (pinned && pinned !== 'journal') return
    if (this.section === 'journal') await this.ensureEntries()
    else
      whenIdle(() => {
        if (this.screen === 'main') void this.ensureEntries()
      }, 2_000)
  }

  /**
   * The two clocks that can send this window back to the lock screen.
   *
   * The screen timer is *local*: idleness at this keyboard is a fact about
   * this window, so it is measured here and costs no round trip at all. That
   * is also what makes it right for a remote session, where the old
   * five-second poll was a request over TLS to ask whether somebody had
   * touched a keyboard on this side of the wire.
   *
   * The key timer belongs to the machine holding the vault, so a window in
   * that process asks it. A remote client does not: it is told by the
   * `lockState` event, which it has to act on anyway.
   *
   * Neither clock can lock anything while `opensItself` is on. The key is
   * kept in this machine's keychain, so signing in to the computer already
   * is unlocking it -- hiding the screen on a timer would only ask, a few
   * minutes later, for a password the OS login already stood in for. The
   * screen timer below is told directly; the key's own timer is the
   * backend's to stop, on the same condition, so `#lockTimer`'s poll needs
   * no change here -- it keeps polling, and keeps hearing that the key is
   * not going anywhere. For a remote session it is on only where this device
   * keeps half of the key (`enable_remote_unlock`).
   *
   * `trustsLogin` is the same choice for a remote window that keeps no key:
   * the screen timer does not hide the window, but the key's clock is the
   * other computer's and still runs, so a conversation going on here still
   * tells it somebody is about (`keepsAwake`, below).
   */
  private startLockTimers() {
    this.stopTimers()
    this.#idleSince = Date.now()
    this.#screenTimer = setInterval(() => {
      const seconds = this.status?.autoLockSeconds ?? 0
      if (seconds <= 0 || this.opensItselfNow() || this.screen !== 'main') return
      // Behind the app lock's cover already, or about to hear whether to be:
      // this tick was due while the app was away, and the shell decides what
      // being away comes to. The clock starts again as the cover comes down
      // (`resetIdle`).
      if (appLock.covered) return
      // Talking, or about to carry on talking: restart the clock, on this
      // tick too when the page has only just been woken from a suspension
      // that began while the phone was locked, and tell the key's clock.
      if (this.keepsAwake()) {
        this.#stayUnlocked()
        return
      }
      // Signing in to this computer is the lock: nothing to hide on a timer.
      if (this.trustsLoginNow()) return
      const since = Math.max(this.#idleSince, activeElsewhere())
      if (Date.now() - since >= seconds * 1000) void this.lockScreen()
    }, IDLE_POLL_MS)
    if (this.remote) return
    this.#lockTimer = setInterval(async () => {
      try {
        if (await api.pollAutoLock()) await this.lockedElsewhere()
      } catch {
        /* a transient failure here must never crash the interface */
      }
    }, AUTOLOCK_POLL_MS)
  }

  /** The person is back from behind the app lock: the idle clock starts again. */
  resetIdle() {
    this.#idleSince = Date.now()
  }

  /**
   * Things that count as the person being here though nothing is touched: a
   * hands-free conversation with the assistant, in a phone's pocket. A
   * registry, as `onLock` is, because voice mode imports this file and this
   * file must not import it back.
   */
  #keepAwake: (() => boolean)[] = []

  /** Count the person as present for as long as `holds` says so. Answers the
   *  way to stop. Only a phone looks (see `keepsAwake`). */
  keepAwakeWhile(holds: () => boolean): () => void {
    this.#keepAwake.push(holds)
    return () => {
      this.#keepAwake = this.#keepAwake.filter((f) => f !== holds)
    }
  }

  /**
   * Whether something registered with `keepAwakeWhile` holds, on a phone.
   * Public for the idle clock above and for a test to ask.
   * Beside a keyboard idleness means somebody left, and a talking assistant
   * does not change that; on a phone the screen goes dark by itself while
   * the conversation goes on, and a lock that fires then ends it.
   */
  keepsAwake(): boolean {
    if (!inTheHand()) return false
    return this.#keepAwake.some((holds) => {
      try {
        return holds()
      } catch {
        return false
      }
    })
  }

  stopTimers() {
    if (this.#lockTimer) clearInterval(this.#lockTimer)
    this.#lockTimer = null
    if (this.#screenTimer) clearInterval(this.#screenTimer)
    this.#screenTimer = null
    this.#cancelList()
  }

  /**
   * Called from real user interaction. Defers both lock clocks.
   *
   * Wired to the window in `App.svelte` -- a key, a press, a wheel -- and not
   * only to the editors. It used to be reached from the two rich-text
   * `onUpdate` handlers and nowhere else, which meant the screen clock was
   * deferred by *typing prose* and by nothing else at all: an hour spent
   * dragging blocks around the calendar, working a task board or talking to
   * the assistant looked exactly like an empty chair, and the window dropped
   * to the lock screen mid-use. Reading a long entry did the same.
   *
   * Deliberately not `pointermove`. A screen lock is meant to fire while
   * somebody is away from the keyboard, and a mouse nudged by a passing lorry
   * is not somebody being there.
   */
  touch() {
    // Past the lock screen only. A key pressed at the password box is not the
    // vault being used, and must not defer the timer that forgets its key.
    if (this.screen !== 'main') return
    const now = Date.now()
    // The backend needs to know the user is alive, not how fast they type.
    // Unthrottled this was one IPC round trip per keystroke. Counted from the
    // last one a person caused, so that a conversation keeping the key does
    // not swallow the one that says what is on screen.
    const due = now - this.#seenTold >= TOUCH_MS
    this.#idleSince = this.#seen = now
    if (!due) return
    this.#seenTold = now
    this.#tell(now, this.#inSight(this.#sectionOnScreen()))
    this.#noteActive(now)
  }

  /** As `touch`, for what counts as being here with nobody pressing anything
   *  (`keepAwakeWhile`): both lock clocks wait, and nothing is said about what
   *  is on screen, which is not use. */
  #stayUnlocked() {
    if (this.screen !== 'main') return
    const now = Date.now()
    this.#idleSince = now
    if (now - this.#lastTouch < TOUCH_MS) return
    this.#tell(now)
    this.#noteActive(now)
  }

  /** For this computer's other windows: see `ACTIVE_AT`. */
  #noteActive(now: number) {
    try {
      localStorage.setItem(ACTIVE_AT, String(now))
    } catch {
      // Storage refused (full, or a stand-in under test): each window then
      // keeps its own clock, as every window did before there were two.
    }
  }

  /**
   * Whether a turn of the wheel is worth hearing now, as `touch`: a lock
   * timer is running and half of it has gone by since anything in any window
   * of this app here deferred it. Only then does `App.svelte` listen for the
   * wheel at all -- see `lib/ui/wheel.ts` for what a wheel listener costs every
   * scroll -- and half is early enough that reading with the wheel alone, a
   * turn every so often, still never reaches the lock or the key's own
   * clock, which `touch` pings at most `TOUCH_MS` apart.
   */
  wheelWanted(): boolean {
    const seconds = this.status?.autoLockSeconds ?? 0
    if (seconds <= 0 || this.opensItselfNow() || this.screen !== 'main') return false
    return Date.now() - Math.max(this.#idleSince, activeElsewhere()) >= (seconds * 1000) / 2
  }

  // ── the open document ────────────────────────────────────────────────

  /** Register (or with `null`, retire) the editor's document getter. */
  bindBody(fn: (() => Entry['body']) | null) {
    this.#body.bind(fn)
  }

  /** Pull the editor's current document into state. Cheap enough per save. */
  syncBody() {
    const body = this.#body.read()
    if (!this.entry || body === undefined) return
    this.entry.body = body
    this.#pulled = { of: this.entry, body }
  }

  // ── journals ─────────────────────────────────────────────────────────

  async refreshJournals() {
    try {
      this.journals = await api.journals()
    } catch (e) {
      await handle(e)
    }
  }

  async selectJournal(id: JournalId | null) {
    // Switching journals can leave nothing open, which discards the editor.
    // Anything typed in the last 700ms is still sitting on the autosave
    // timer at that point, so it has to go to disk first.
    await this.flush()
    this.selectedJournal = id
    this.query = ''
    this.results = []
    await this.refreshEntries()
  }

  async saveJournal(journal: Journal) {
    try {
      await api.saveJournal(journal)
    } catch (e) {
      return void (await handle(e))
    }
    await this.refreshJournals()
  }

  /** Create a journal and select it. Returns false if it could not be made. */
  async newJournal(name: string, color: string, sortOrder: number): Promise<boolean> {
    try {
      const journal = await api.newJournal(name)
      journal.color = color
      journal.sortOrder = sortOrder
      await this.saveJournal(journal)
      // Only select it once the backend has confirmed it exists, so a
      // journal can never appear in the sidebar without being on disk.
      if (!this.journals.some((j) => j.id === journal.id)) {
        this.error = 'Couldn’t save the journal. Try again.'
        return false
      }
      await this.selectJournal(journal.id)
      return true
    } catch (e) {
      await handle(e)
      return false
    }
  }

  async deleteJournal(id: JournalId) {
    try {
      await api.deleteJournal(id)
    } catch (e) {
      return void (await handle(e))
    }
    if (this.selectedJournal === id) this.selectedJournal = null
    await this.refreshJournals()
    await this.refreshEntries()
  }

  // ── entries ──────────────────────────────────────────────────────────

  /**
   * Ask for a list refresh, for a change made somewhere else. Coalescing:
   * repeated calls inside the window collapse into the single trailing
   * refresh, so a burst of changes costs one re-render rather than one each.
   * Nothing at all while the list has not been read, or begun to be: the
   * first read will have it. (One under way may have been answered before
   * the change.)
   */
  queueListRefresh() {
    // The open page is not in the list's view of things -- the list holds
    // summaries -- so it has to be read again for itself, or an edit the
    // assistant just made to the day on screen would wait until somebody
    // switched apps and came back.
    void this.#refreshOpenEntryFromLive()
    if ((!this.#entriesLoaded && !this.#entriesLoading) || this.#listTimer) return
    this.#armList(Math.max(0, LIST_REFRESH_MS - (Date.now() - this.#lastListRefresh)))
  }

  /** Each live read of the open entry is numbered, so a slow answer cannot
   *  replace a newer one or land after the person moved to another day. */
  #liveOpenAsks = 0

  /**
   * Read the open entry again after a change elsewhere. Leaves the editor
   * alone while anything of this window's is unsaved, saving, or already in
   * conflict: the person's work is never discarded here -- the ordinary
   * conflict path handles that. Dropped and rebuilt like `notes`'s own open
   * note, because `RichText` only replaces a document when its id changes.
   */
  async #refreshOpenEntryFromLive() {
    const current = this.entry
    if (!current) return
    const id = current.id
    if (this.selectedEntry !== id || this.#unstored === id) return
    if (this.#edits !== this.#savedEdits || this.saving || this.conflict) return
    const ask = ++this.#liveOpenAsks
    try {
      const fresh = await api.entry(id)
      if (ask !== this.#liveOpenAsks) return
      if (this.entry !== current || this.selectedEntry !== id) return
      // Older than what the editor already agreed with -- another change or
      // a save of this window's landed first -- is never installed.
      if (this.#baseVersion !== null && fresh.updatedAt <= this.#baseVersion) return
      if (this.#edits !== this.#savedEdits || this.saving || this.conflict) return
      this.entry = null
      await tick()
      if (ask !== this.#liveOpenAsks) {
        if (this.entry === null && this.selectedEntry === id) this.entry = current
        return
      }
      if (this.entry !== null || this.selectedEntry !== id) {
        if (this.entry === null) this.entry = current
        return
      }
      if (
        this.#edits !== this.#savedEdits ||
        this.saving ||
        this.conflict ||
        (this.#baseVersion !== null && fresh.updatedAt <= this.#baseVersion)
      ) {
        if (this.entry === null) this.entry = current
        return
      }
      this.entry = fresh
      this.#baseVersion = fresh.updatedAt
      this.#savedEdits = this.#edits
      this.#pulled = null
      this.conflict = false
    } catch (e) {
      if (ask !== this.#liveOpenAsks) return
      if (e instanceof VaultError && e.code === 'not_found') {
        if (this.entry === current && this.selectedEntry === id) {
          this.entry = null
          this.selectedEntry = null
          this.#baseVersion = null
          this.#pulled = null
          await this.refreshEntries()
        }
        return
      }
      await quietly(e)
    }
  }

  /**
   * The same after an autosave: once the typing pauses for `LIST_IDLE_MS`,
   * or `LIST_MAX_WAIT_MS` after the first save it covers if it never does.
   * Each save moves it on, so a paragraph typed in one go is one refresh
   * when it is finished rather than one every few seconds while it is being
   * written.
   */
  #listAfterSave() {
    const now = Date.now()
    this.#listSince ??= now
    this.#armList(Math.min(LIST_IDLE_MS, Math.max(0, this.#listSince + LIST_MAX_WAIT_MS - now)))
  }

  #armList(wait: number) {
    if (this.#listTimer) clearTimeout(this.#listTimer)
    this.#listTimer = setTimeout(() => {
      this.#listTimer = null
      this.#listSince = null
      this.#lastListRefresh = Date.now()
      void this.refreshRows().catch(() => {})
    }, wait)
  }

  /** Drop a queued list refresh; the caller reads the list itself. */
  #cancelList() {
    if (this.#listTimer) clearTimeout(this.#listTimer)
    this.#listTimer = null
    this.#listSince = null
  }

  /** Run any queued list refresh now. */
  private async settleList() {
    if (!this.#listTimer) return
    this.#cancelList()
    this.#lastListRefresh = Date.now()
    await this.refreshRows()
  }

  /** Re-read the list rows for the current filter. */
  private async refreshRows() {
    const asked = ++this.#rowsAsked
    const rows = await api.entries({
      journalId: this.selectedJournal,
      // "All entries" is their writing: the assistant's notes and the plans
      // are in their own journals. A starred plan was starred by them, so
      // Starred keeps it.
      notJournals: this.selectedJournal
        ? []
        : this.showStarredOnly
          ? this.journals.filter((j) => j.assistant).map((j) => j.id)
          : this.notTheirJournals,
      starred: this.showStarredOnly ? true : null,
      sort: 'dateDesc',
      limit: 500,
    })
    // A read asked for after this one -- another journal chosen meanwhile --
    // is the one to show.
    if (asked !== this.#rowsAsked) return
    this.entries = rows
    this.#entriesLoaded = true
  }

  /** The list has been read since the vault was opened. Before it has, an
   *  empty list is not yet "no entries". */
  get entriesLoaded(): boolean {
    return this.#entriesLoaded
  }

  /**
   * Read the list, and open a page, if that has not happened since
   * the vault was opened. What showing the journal calls (`JournalView`),
   * rather than the unlock: most windows open on another app. Shares a read
   * already under way.
   */
  ensureEntries(): Promise<void> {
    if (this.#entriesLoaded) return Promise.resolve()
    if (this.#entriesLoading) return this.#entriesLoading
    const loading: Promise<void> = this.#readEntries().finally(() => {
      // A lock meanwhile let go of this one already, and the next unlock's
      // may be under way.
      if (this.#entriesLoading === loading) this.#entriesLoading = null
    })
    this.#entriesLoading = loading
    return loading
  }

  async #readEntries() {
    try {
      this.#cancelList()
      this.#lastListRefresh = Date.now()
      await this.refreshRows()
      // Unless something was opened while the list was being read, a link
      // from another app to one entry, say. A phone shows the list, so what
      // is open behind it is the newest; beside a pointer it is today's page.
      if (this.selectedEntry !== null || this.entry !== null) return
      if (!phone.on) return await this.#openToday()
      const first = this.entries[0]
      if (first) await this.openEntry(first.id)
    } catch (e) {
      await handle(e)
    }
  }

  /**
   * A new day's page in place of an empty one put out on another day: a window
   * left open overnight would file this morning under yesterday. `JournalView`
   * calls it when the journal is shown and when the day turns. A page somebody
   * opened for that day, or wrote in, is theirs and stays.
   */
  async freshPage(): Promise<void> {
    const held = this.entry
    if (!held || held.id !== this.#blankToday || held.id !== this.#untouched) return
    if (phone.on || held.localDate === todayIso()) return
    this.entry = null
    this.selectedEntry = null
    this.#untouched = null
    this.#unstored = null
    try {
      await this.#openToday()
    } catch (e) {
      await handle(e)
    }
  }

  /**
   * Today's page: the one already written, or an empty one that is held like
   * a page from a template (`#untouched`) and so reaches the vault only once
   * something is typed into it. Where today's page is not what is being
   * looked at -- the starred, Plans, the assistant's journal -- the newest.
   */
  async #openToday() {
    const chosen = this.journals.find((j) => j.id === this.selectedJournal)
    const journal = chosen ?? this.ownJournals[0]
    const first = this.entries[0]
    if (!journal || journal.plans || journal.assistant || this.showStarredOnly) {
      if (first) await this.openEntry(first.id)
      return
    }
    const today = todayIso()
    const mine = chosen ? [chosen] : this.ownJournals
    const written = this.entries.find(
      (e) => e.localDate === today && mine.some((j) => j.id === e.journalId),
    )
    if (written) return await this.openEntry(written.id)
    const ticket = ++this.#opening
    const from = this.selectedJournal
    const entry = await api.newEntry(journal.id)
    // Something else was asked for meanwhile, another journal among them, or
    // the vault was locked.
    if (ticket !== this.#opening || this.screen !== 'main' || this.entry) return
    if (this.selectedJournal !== from || this.showStarredOnly) return
    this.#blankToday = entry.id
    this.#untouched = entry.id
    this.#unstored = entry.id
    this.#baseVersion = null
    this.conflict = false
    this.entry = entry
    this.#savedEdits = this.#edits
    this.#pulled = null
    this.selectedEntry = entry.id
  }

  async refreshEntries() {
    try {
      this.#cancelList()
      this.#lastListRefresh = Date.now()
      await this.refreshRows()
      // Keep a selection if it is still in view; otherwise open the newest.
      // A page started from a template that the vault does not have yet is
      // never in the list, and is kept all the same -- while the list is
      // still one it belongs in. Picking another journal leaves it.
      if (!this.entries.some((e) => e.id === this.selectedEntry) && !this.#heldPageInView()) {
        const first = this.entries[0]
        if (first) await this.openEntry(first.id)
        else {
          this.selectedEntry = null
          this.entry = null
        }
      }
    } catch (e) {
      await handle(e)
    }
  }

  /** The unsaved templated page is open and the list on screen is one it
   *  would be in: its own journal or all of them, not starred-only. */
  #heldPageInView(): boolean {
    const entry = this.entry
    if (!entry || this.#unstored !== entry.id || this.selectedEntry !== entry.id) return false
    return (
      !this.showStarredOnly &&
      (this.selectedJournal === null || this.selectedJournal === entry.journalId)
    )
  }

  /** Open an entry to be read -- from a link in another app, say -- which on
   *  a phone means its page over the list (`details`), not the list. */
  async showEntry(id: EntryId) {
    details.open('journal')
    await this.openEntry(id)
  }

  async openEntry(id: EntryId) {
    const ticket = ++this.#opening
    // Chosen at once: the row shows it, and a held j or k steps on from
    // here rather than asking for the same entry again.
    this.selectedEntry = id
    // Read while the page being left is written: they are different
    // entries. The same entry is read after its write, or the read could
    // miss it -- and so is any entry after a page the vault does not have
    // yet, whose first write can add it to another (`#mergeInto`).
    const left = this.entry
    const reading = left && (left.id === id || this.#unstored === left.id) ? null : api.entry(id)
    void reading?.catch(() => {})
    // Never let a pending autosave land after we have switched documents.
    await this.flush()
    // The row being left catches up with its title, without holding up the
    // page.
    void this.settleList().catch(() => {})
    if (ticket !== this.#opening) return
    // Leaving a page started from a template that nothing was typed into
    // drops it; it was never written. (One that was typed into was written
    // by the flush above.) See `#untouched`.
    if (this.#untouched !== id) this.#untouched = null
    if (this.#unstored !== id) this.#unstored = null
    this.selectedEntry = id
    try {
      const entry = await (reading ?? api.entry(id))
      // Another entry was asked for meanwhile, and is the one to show.
      if (ticket !== this.#opening) return
      this.entry = entry
      this.#baseVersion = entry.updatedAt
      this.#savedEdits = this.#edits
      this.#pulled = null
      // A conflict belongs to the document that had one, not to the window.
      this.conflict = false
    } catch (e) {
      if (ticket === this.#opening) await handle(e)
    }
  }

  /**
   * Show an entry something linked to: its journal chosen, the journal app
   * on screen. `gone` when there is no such entry any more; `elsewhere` when
   * this window shows another app alone, and the main window opened it, or
   * when it could not be shown and something has already said why.
   */
  async revealEntry(id: EntryId): Promise<'shown' | 'elsewhere' | 'gone'> {
    let journalId: JournalId
    try {
      journalId = (await api.entry(id)).journalId
    } catch (e) {
      if (e instanceof VaultError && e.code === 'not_found') return 'gone'
      await handle(e)
      return 'elsewhere'
    }
    if (pinned && pinned !== 'journal') {
      void api.showInMain({ section: 'journal', open: { kind: 'entry', id } }).catch(() => {})
      return 'elsewhere'
    }
    if (!(await this.goTo('journal'))) return 'elsewhere'
    this.showStarredOnly = false
    this.clearSearch()
    if (this.selectedJournal !== journalId) await this.selectJournal(journalId)
    await this.showEntry(id)
    return 'shown'
  }

  /**
   * Start today's entry, or open it if it has already been started.
   *
   * **One entry per journal per day.** A journal is a record of days, and a
   * day is one thing: two entries dated the same Tuesday in the same journal
   * are not two records, they are one record that has been split by an
   * accidental second press of Ctrl+N -- and once split, half of what you
   * wrote is behind a row you have to remember exists. The list groups by
   * day, so the two sit under one heading looking like a duplicate, and
   * nothing in the interface says which is the one you were writing in.
   *
   * Enforced by opening rather than by refusing, which is the part that
   * makes it a rule and not an error message: "New entry" always answers
   * with today's page, whether or not there was one a moment ago. That is
   * also exactly what the tray action, the shortcut and the sidebar's "New
   * entry here" should do, and all three go through here.
   *
   * The check is a query rather than a look at `entries`, because the list
   * on screen is filtered: today's entry can easily not be in it -- the
   * starred view, another journal selected, a search in progress -- and
   * concluding "there is no entry today" from a list that was never asked
   * about today is how the rule would fail in exactly the case somebody
   * notices.
   *
   * More than one journal is untouched by this. Keeping a work journal and
   * a personal one and writing in both on the same day is the arrangement
   * the app is for.
   */
  async newEntry() {
    // One of theirs when none is chosen -- never the assistant's own, which
    // takes an entry only when somebody picks it to leave it a note.
    const journalId = this.selectedJournal ?? this.ownJournals[0]?.id
    if (!journalId) return
    // Today's page is what was asked for, wherever from: on a phone, over
    // the list.
    details.open('journal')
    await this.flush()

    const today = todayIso()
    let existing: EntrySummary | undefined
    // In Plans a day holds as many pages as periods begin on it, so a plan
    // dated today is not today's page.
    const inPlans = this.journals.some((j) => j.id === journalId && j.plans)
    try {
      const rows = await api.entries({ journalId, from: today, to: today, limit: inPlans ? 20 : 1 })
      existing = rows.find((e) => !inPlans || !e.plan)
    } catch (e) {
      return void (await handle(e))
    }
    if (existing) {
      await this.showTheList()
      await this.openEntry(existing.id)
      notify.info('You’ve already started today’s entry', {
        body: 'A journal has one entry a day. Keep writing in this one.',
        key: 'entry-today',
      })
      return
    }

    let entry: Entry
    let templated = false
    try {
      entry = await api.newEntry(journalId)
      // The backend fills in the journal's template for the day; a page that
      // came back with anything on it is held unsaved -- see `#untouched`.
      templated = !!entry.title.trim() || !isBlankDoc(entry.body)
      if (!templated) await api.saveEntry(entry, null)
    } catch (e) {
      return void (await handle(e))
    }
    this.#untouched = templated ? entry.id : null
    this.#unstored = templated ? entry.id : null
    // Nothing stored yet means the first write is a create.
    this.#baseVersion = templated ? null : entry.updatedAt
    this.conflict = false
    // Over any entry still being opened, which would otherwise land after it.
    this.#opening++
    this.entry = entry
    this.#savedEdits = this.#edits
    this.#pulled = null
    this.selectedEntry = entry.id
    await this.showTheList()
  }

  /**
   * Put the list back to something today's entry can appear in.
   *
   * Two filters can hide it and both had to be cleared, though only one of
   * them was. A new entry is not starred, so the Starred view is not a list
   * it can be in; and while a search is running the panel draws `results`
   * rather than `entries`, so the row is not merely filtered out, it is not
   * the thing being drawn at all. Either way the editor opens an entry the
   * list beside it cannot show, which reads as the entry having gone
   * somewhere else.
   *
   * The *journal* selection is deliberately left alone: narrowing "All
   * entries" to one journal as a side effect of asking for today's page
   * would be answering a question nobody asked.
   */
  private async showTheList() {
    this.showStarredOnly = false
    this.clearSearch()
    await this.refreshEntries()
  }

  /**
   * Queue a save. Repeated edits collapse into one write.
   *
   * The journal keeps its own timer rather than an `Autosave` like the other
   * two stores, and the difference is real: there is one open document, and
   * the editor -- not this store -- holds the truth about it while it is
   * open. So it counts edits rather than keeping a set of dirty ids: every
   * change to the open entry -- the editor's, the title's, a tag -- comes
   * through here, and `flush` pulls the body and writes only when something
   * has. Only the delay is shared, so all three agree on it.
   */
  scheduleSave() {
    this.#edits++
    // Something was typed, so a page started from a template is somebody's
    // writing now and is saved like any other.
    if (this.#untouched === this.entry?.id) this.#untouched = null
    // The text has moved, so any write still being retried is superseded: it
    // must not be answered from the record, because the record holds the
    // *older* text. A new stamp is minted by the next attempt.
    this.#writeStamp = null
    if (this.#saveTimer) clearTimeout(this.#saveTimer)
    this.#saveTimer = setTimeout(() => void this.flush(), AUTOSAVE_MS)
  }

  /**
   * Write any pending edit immediately. Safe to call when nothing is dirty.
   *
   * Serialised through `#queue`, like `Autosave`'s and for a sharper reason:
   * two saves of the same entry in the air at once would both be sent with
   * the *same* `#baseVersion`, because the first has not returned to update
   * it. The second is then refused as a conflict against a version this
   * window wrote itself a moment earlier -- a "changed elsewhere" dialog
   * over an edit nobody else touched. Ctrl+S landing on top of an autosave,
   * or the close handshake landing on top of either, is all it took.
   */
  /**
   * Add a page that was never written to the day's entry that turned up in
   * the meantime, and open that one: its text after theirs, its tags and
   * pictures added, its title only if theirs has none. Nothing typed is
   * lost, and the day stays one entry.
   */
  async #mergeInto(id: EntryId, page: Entry) {
    const day = await api.entry(id)
    const theirs = day.body.content ?? []
    const mine = $state.snapshot(page.body).content ?? []
    day.body = { ...day.body, content: [...theirs, ...mine] }
    if (!day.title.trim()) day.title = page.title
    day.tags = mergeTags(day.tags, page.tags)
    day.attachments = [...day.attachments, ...page.attachments]
    const expect = day.updatedAt
    day.updatedAt = new Date().toISOString()
    await api.saveEntry(day, expect)
    this.#untouched = null
    this.#unstored = null
    if (this.entry?.id === page.id) {
      this.entry = day
      this.selectedEntry = day.id
      this.#baseVersion = day.updatedAt
      this.#pulled = null
    }
    notify.info('Today’s entry was already started', {
      body: 'What you wrote here was added to the end of it.',
      key: 'entry-today',
    })
  }

  /**
   * Write the open entry now, even if it is a page started from a template
   * that nothing has been typed into -- for what reads it back from the vault
   * ("Read the day back", "Suggest a title"), which has nothing to read
   * otherwise.
   */
  commit(): Promise<void> {
    if (this.#untouched === this.entry?.id) this.#untouched = null
    return this.flush()
  }

  flush(): Promise<void> {
    if (this.#saveTimer) {
      clearTimeout(this.#saveTimer)
      this.#saveTimer = null
    }
    const next = this.#queue.then(() => this.#write())
    this.#queue = next.catch(() => {})
    return next
  }

  async #write() {
    const entry = this.entry
    if (!entry) return
    // Nothing is written while a conflict is unresolved. Retrying would
    // only be refused again, and the author has a choice in front of them.
    if (this.conflict) return
    // Nothing typed since the last write that landed: the vault already has
    // it. Moving through the list used to write every entry it left. A page
    // the vault does not have yet is the exception, once it has been typed
    // into (`#untouched`, below).
    if (this.#edits === this.#savedEdits && this.#unstored !== entry.id) return
    const edits = this.#edits
    this.syncBody()
    // A page that still holds only its template is not written -- see
    // `#untouched`.
    if (this.#untouched === entry.id) return
    this.saving = true
    try {
      // One stamp per *logical* write, reused by every retry of it.
      //
      // Both halves matter and they have to move together. A fresh
      // `updatedAt` per attempt is what made a retry a different write; a
      // fresh request id per attempt is what stopped the backend recognising
      // it as the same one. So a save that landed and whose answer was lost
      // to a dropped connection came back as a conflict against its own
      // earlier write, and the editor offered "keep mine" for text that was
      // already on disk. Cleared on success, and by `scheduleSave` when the
      // text moves under it.
      this.#writeStamp ??= { updatedAt: new Date().toISOString(), requestId: newRequestId() }
      const stamp = this.#writeStamp
      // The first write of a page held unsaved is a create, and the day may
      // have been started meanwhile -- by another window, or the assistant
      // -- since nothing of this one was there for them to find. One entry
      // per journal per day holds by adding this page to that one rather
      // than filing a second.
      if (this.#unstored === entry.id) {
        const twin = (
          await api.entries({
            journalId: entry.journalId,
            from: entry.localDate,
            to: entry.localDate,
            limit: 1,
          })
        )[0]
        if (twin && twin.id !== entry.id) {
          this.#writeStamp = null
          await this.#mergeInto(twin.id, entry)
          this.#savedEdits = edits
          return
        }
      }
      entry.updatedAt = stamp.updatedAt
      // The document as the editor handed it over, when that is what is in
      // `entry` -- copying it back out of reactive state walks every node of
      // it. The rest of the entry is small.
      const pulled = this.#pulled?.of === entry ? this.#pulled.body : null
      this.#pulled = null
      const { body, ...rest } = entry
      const payload: Entry = { ...$state.snapshot(rest), body: pulled ?? $state.snapshot(body) }
      await api.saveEntry(payload, this.#baseVersion, stamp.requestId)
      if (this.#unstored === entry.id) this.#unstored = null
      this.#writeStamp = null
      this.#savedEdits = edits
      this.#baseVersion = entry.updatedAt
      this.lastSaved = entry.updatedAt
      // Pick up the new title and excerpt in the list, but not right now.
      //
      // This is on the autosave path: while someone is writing it fired every
      // 700ms, and each one replaced the whole `entries` array, re-rendering
      // every row in the list beside the text they were typing into. The list
      // is a secondary view of an entry the author is looking straight at, so
      // it is allowed to lag -- but the refresh is queued, never dropped, so
      // it always converges once the typing stops.
      this.#retryDelay = null
      if (this.#saveAlarmed) {
        this.#saveAlarmed = false
        // Worth saying out loud, and worth it reaching as far as the alarm
        // did. Being told your writing is not on disk and then never being
        // told that it is leaves you checking.
        notify.success('Your journal is saved again', {
          body: 'Everything you wrote in the meantime is saved.',
          reach: 'user',
          key: 'save-failing',
        })
      }
    } catch (e) {
      // A conflict is not a failure to retry. Somebody else's version is in
      // the vault and ours is on screen; both are real, and which one wins is
      // not a decision this code gets to make on a timer.
      if (isConflict(e)) {
        this.conflict = true
        this.saving = false
        return
      }
      await handle(e)
      // The entry is still only in the editor, and still counted as edited
      // -- nothing above marked it written -- so retrying is a matter of
      // putting the timer back, with a widening gap so a vault on a full
      // disk is not written to forty times a minute.
      //
      // Not after a lock: the entry has been dropped from memory and the
      // vault is not open, so there is nothing to write and nowhere to
      // write it.
      if (!isLocked(e)) {
        this.#retryDelay = Math.min(
          this.#retryDelay === null ? AUTOSAVE_MS : this.#retryDelay * 2,
          MAX_SAVE_RETRY_MS,
        )
        this.#saveTimer = setTimeout(() => void this.flush(), this.#retryDelay)
        // Not on the first failure. A save refused once and accepted 700ms
        // later is a disk that was busy, and interrupting somebody mid-word
        // to tell them about it is how a notification service earns the
        // reputation that gets it muted. The backoff reaching its ceiling
        // means the retries have been failing for over a minute, which is no
        // longer a hiccup.
        if (this.#retryDelay === MAX_SAVE_RETRY_MS && !this.#saveAlarmed) {
          this.#saveAlarmed = true
          notify.error('Your journal is not being saved', {
            body: 'Saving has failed for a minute. Your words are still on screen. Check your disk space.',
            reach: 'user',
            key: 'save-failing',
          })
        }
      }
    } finally {
      this.saving = false
      // Not after a save that ended in a lock: the refresh would fire a
      // moment later against a vault that is no longer open.
      if (this.screen === 'main') this.#listAfterSave()
    }
  }

  /** Write what is typed, and answer whether all of it is in the vault: what
   *  has to be true before anything else reads or marks the open entry. */
  async settle(): Promise<boolean> {
    await this.flush()
    return !this.conflict && this.#edits === this.#savedEdits
  }

  /**
   * Say which period a page in Plans is for, or how far the plan has got.
   * False when it was not done.
   *
   * Queued with the saves, so none is in the air while the vault changes the
   * entry. The open page takes the new marks in place, which keeps the caret
   * where it was.
   */
  markPlan(id: EntryId, mark: EntryPlanMark): Promise<boolean> {
    void this.flush()
    const next = this.#queue.then(() => this.#markPlan(id, mark))
    this.#queue = next.then(
      () => {},
      () => {},
    )
    return next
  }

  async #markPlan(id: EntryId, mark: EntryPlanMark): Promise<boolean> {
    const unsaved = () => this.conflict || this.#edits !== this.#savedEdits
    if (this.entry?.id === id && unsaved()) return false
    // Holds off the live re-read, which would replace the page being marked.
    this.saving = true
    try {
      const before = await api.entry(id)
      const marked = await api.markEntryPlan(id, mark)
      const open = this.entry
      if (open?.id === id) {
        const known = this.#baseVersion
        if (known !== null && Date.parse(before.updatedAt) === Date.parse(known)) {
          open.plan = marked.plan
          open.localDate = marked.localDate
          open.updatedAt = marked.updatedAt
          this.#baseVersion = marked.updatedAt
          this.#writeStamp = null
        } else if (!unsaved()) {
          // Changed elsewhere since it was read: show it as it now is.
          this.entry = null
          await tick()
          if (this.selectedEntry === id && this.entry === null) {
            this.entry = marked
            this.#baseVersion = marked.updatedAt
            this.#pulled = null
          }
        }
        // Otherwise the next save is refused, and the person chooses.
      }
      // A press, not typing: the list says so at once.
      this.#armList(0)
      return true
    } catch (e) {
      await handle(e)
      return false
    } finally {
      this.saving = false
    }
  }

  /** The open entry was started from a template and nothing has been typed
   *  into it, so it has not been written. See `#untouched`. */
  get untouched(): boolean {
    return this.#untouched !== null && this.#untouched === this.entry?.id
  }

  /**
   * The open entry's id, if the vault has it -- what a reading, the
   * assistant or anything else that stores a pointer to "this entry" should
   * use. `null` for a page that has not been written yet: a pointer to it
   * would name nothing once the page was left.
   */
  get storedEntryId(): EntryId | null {
    const entry = this.entry
    if (!entry || this.#unstored === entry.id) return null
    return entry.id
  }

  /** True while a failed save is still being retried. */
  get saveFailing(): boolean {
    return this.#retryDelay !== null
  }

  /**
   * Resolve a conflict by keeping what is on screen.
   *
   * An unconditional write, which is the one place the interface asks for
   * one. The other version is overwritten because the author looked at the
   * choice and said so.
   *
   * Queued behind any save still in the air, like `flush`: it is the write
   * whose version token every later save is measured against, so it must not
   * be the one that lands first.
   */
  keepMine(): Promise<void> {
    const next = this.#queue.then(() => this.#forceWrite())
    this.#queue = next.catch(() => {})
    return next
  }

  async #forceWrite() {
    const entry = this.entry
    if (!entry || !this.conflict) return
    const edits = this.#edits
    this.syncBody()
    this.#pulled = null
    this.saving = true
    try {
      entry.updatedAt = new Date().toISOString()
      await api.saveEntryForce($state.snapshot(entry))
      this.#savedEdits = edits
      this.#baseVersion = entry.updatedAt
      this.lastSaved = entry.updatedAt
      this.conflict = false
      this.#retryDelay = null
    } catch (e) {
      await handle(e)
    } finally {
      this.saving = false
      if (this.screen === 'main') this.#listAfterSave()
    }
  }

  /**
   * Resolve a conflict by discarding this window's copy and reloading.
   *
   * Destructive, so it is the second of the two actions and never the
   * default. `openEntry` re-reads and resets the version token.
   */
  async takeTheirs() {
    const id = this.entry?.id
    if (!id || !this.conflict) return
    this.conflict = false
    this.entry = null
    await this.openEntry(id)
    await this.refreshEntries()
  }

  async deleteEntry(id: EntryId) {
    if (this.#saveTimer) {
      clearTimeout(this.#saveTimer)
      this.#saveTimer = null
    }
    if (this.selectedEntry === id) {
      this.entry = null
      this.selectedEntry = null
    }
    if (this.#unstored === id) {
      // Never written, so there is nothing to delete but the page itself.
      this.#untouched = null
      this.#unstored = null
      return void (await this.refreshEntries())
    }
    try {
      await api.deleteEntry(id)
    } catch (e) {
      return void (await handle(e))
    }
    await this.refreshEntries()
  }

  /**
   * Change one field of an entry that may or may not be the open one, and
   * write it.
   *
   * Every row action in the list has this same two-case shape: the open
   * entry, whose agreed version this window is already tracking, or any
   * other row, which has to be read before it can be written -- the list
   * holds summaries, and writing one back would drop the body.
   */
  async #editEntry(id: EntryId, change: (entry: Entry) => void) {
    // The open page has not been written yet: change it and let the write
    // path create it, which is the one place the day is checked for a twin.
    if (this.entry?.id === id && this.#unstored === id) {
      change(this.entry)
      this.#untouched = null
      await this.flush()
      await this.refreshEntries()
      return
    }
    try {
      // The same object, when it is the open one: mutating it is what puts
      // the star on the entry behind the list without a second read.
      const open = this.entry && this.entry.id === id ? this.entry : null
      const full = open ?? (await api.entry(id))
      // For the open entry this window already tracks the agreed version;
      // for any other row, what we just read is it.
      const base = open ? this.#baseVersion : full.updatedAt
      change(full)
      full.updatedAt = new Date().toISOString()
      await api.saveEntry($state.snapshot(full), base)
      // Re-checked after the await, and by identity: starring one entry and
      // clicking another while the write is in flight would otherwise stamp
      // the first one's version token onto the second, and the next autosave
      // of *that* entry would be refused as a conflict it was never in.
      if (open && this.entry === open) this.#baseVersion = full.updatedAt
    } catch (e) {
      return void (await handle(e))
    }
    await this.refreshEntries()
  }

  async toggleStar(id: EntryId) {
    await this.#editEntry(id, (entry) => (entry.starred = !entry.starred))
  }

  /**
   * Say what a day's writing was for.
   *
   * Set on very few entries, and that is the expected shape — a journal is
   * not a work log. It is here so the fortnight you wrote every evening
   * about learning to sail is evidence the goal was alive, which is a thing
   * no task and no block records.
   */
  async setEntryPurpose(id: EntryId, purpose: Purpose | null) {
    await this.#editEntry(id, (entry) => (entry.purpose = purpose))
  }

  /** File an entry under a different journal. */
  async moveEntry(id: EntryId, journalId: JournalId) {
    const intoPlans = this.journals.some((j) => j.id === journalId && j.plans)
    await this.#editEntry(id, (entry) => {
      entry.journalId = journalId
      // The vault takes the mark off a page that leaves Plans.
      if (!intoPlans) entry.plan = undefined
    })
  }

  /**
   * The days in a month that have an entry in them, for the mini calendar.
   *
   * A query rather than a read of `entries`, and not cached here: the list
   * holds at most 500 rows in whatever order the filter chose, so a month
   * three years back is very often simply not in it -- and a calendar that
   * is silently wrong about which days you wrote on is worse than no
   * calendar. Cheap: dates are a clear index column, so nothing is
   * decrypted to answer it.
   *
   * Returns a map from date to the entry to open for it. Where a journal
   * holds two entries on one day -- which `newEntry` no longer creates, but
   * which an older vault may well contain -- the first in the list wins,
   * and that is the one a click on the day opens.
   */
  async entriesInRange(from: string, to: string): Promise<Map<string, EntryId>> {
    const out = new Map<string, EntryId>()
    try {
      const rows = await api.entries({
        journalId: this.selectedJournal,
        notJournals: this.selectedJournal ? [] : this.notTheirJournals,
        from,
        to,
        sort: 'dateAsc',
        limit: 500,
      })
      for (const row of rows) if (!out.has(row.localDate)) out.set(row.localDate, row.id)
    } catch (e) {
      // Not worth a message over the window: the calendar is an aid beside
      // the list, and the list is the thing that has to be right.
      await quietly(e)
    }
    return out
  }

  // ── search ───────────────────────────────────────────────────────────

  /** Debounced, so typing does not fire a query per keystroke. */
  setQuery(q: string) {
    this.query = q
    if (!q.trim()) {
      this.#search.cancel()
      this.results = []
      this.searching = false
      return
    }
    this.searching = true
    this.#search.call(q)
  }

  async #runSearch(q: string) {
    try {
      // Entries only. This box is the journal's, and quietly mixing notes
      // into a list whose rows carry a journal colour and a date would be
      // answering a question nobody asked. Narrowed here rather than cast
      // at the drawing end, so the rows genuinely have the fields they use.
      const hits = await api.search(q, this.selectedJournal, 50, 'entry')
      this.results = hits.filter((h): h is EntryHit => h.type === 'entry')
    } catch (e) {
      await handle(e)
    } finally {
      this.searching = false
    }
  }

  clearSearch() {
    // The pending query goes too. Without this a search typed a moment ago,
    // still waiting on `#search`'s timer, lands afterwards and refills a
    // list that had been emptied on purpose -- results for a query no
    // longer in the box.
    this.#search.cancel()
    this.query = ''
    this.results = []
    this.searching = false
  }

  // ── derived ──────────────────────────────────────────────────────────

  get journal(): Journal | null {
    return this.journals.find((j) => j.id === this.selectedJournal) ?? null
  }

  /**
   * What the journal has on screen, for the assistant -- see `onscreen.ts`.
   *
   * `journalShowing` rather than `showing`: this store is the window's as
   * well as the journal's, and every other app's store answers the same
   * question under the plain name.
   */
  get journalShowing(): Showing {
    const entry = this.entry
    return {
      view: this.showStarredOnly ? 'starred entries' : null,
      within: seen('journal', this.selectedJournal, this.journal?.name ?? ''),
      // Not a page that has not been written: the assistant would be handed
      // an id no tool can find.
      open: seen('entry', this.storedEntryId, entry?.title ?? ''),
      query: this.query,
    }
  }

  get accent(): string {
    const j = this.entry ? this.journals.find((x) => x.id === this.entry!.journalId) : this.journal
    return j?.color ?? 'var(--accent)'
  }
}

export const app = new AppState()
appLock.onUncovered(() => app.resetIdle())

// The theme, when it is changed in another window: a window of one app has no
// Settings of its own, and should not stay light after the main window went
// dark. `storage` fires in every other window of this origin, never the one
// that wrote.
if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
  window.addEventListener('storage', (e) => {
    if (e.key !== 'jatayu.theme') return
    app.theme = parseThemeChoice(e.newValue)
    app.applyTheme()
  })
  // And when the desktop goes dark, if the choice was to follow it.
  watchSystemScheme(() => {
    if (app.theme === 'system') app.applyTheme()
  })
}

// `errors.ts` states the policy; this is the line that gives it the session to
// apply it to. Here rather than in that file so it depends on nothing, which
// is what lets `autosave.ts` be tested without a window. See its header.
setPolicy({
  lock: () => app.lock(),
  report: (_, e) => app.fail(e),
  elsewhere: () => isWeb || !!app.remote,
})

/** Whether a document is the empty page a new entry starts as: nothing, or one
 *  empty paragraph. Anything else came from a template. */
function isBlankDoc(doc: Entry['body']): boolean {
  const blocks = (doc.content ?? []) as { type?: string; content?: unknown[] }[]
  return blocks.every((b) => b.type === 'paragraph' && !b.content?.length)
}

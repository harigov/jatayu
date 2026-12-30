// Every keyboard shortcut in the application, in one table.
//
// The mechanics -- what a chord is, how a two-key sequence is matched -- are
// in `keys.ts`, which has no stores in it and is tested on its own. This file
// is the table and the dispatcher, and it is the only place a shortcut is
// declared. That matters more than it sounds: shortcuts were previously
// spread across `App.svelte` (five with a modifier) and `CalendarView.svelte`
// (seven bare letters, on a `<svelte:window>` handler of its own), so nothing
// could say what the application's keyboard was, no two of them agreed about
// what counted as "typing", and there was nowhere for a help sheet to read.
//
// # The shape of it
//
// Superhuman's, because it is the one that scales past a dozen. A modifier
// combination for the handful of things every desktop application has --
// new, find, save, lock -- and for everything else a short *sequence*: `g`
// then `j` for the journal, `g` then `l` for the library. It reads as a
// sentence, there are as many as you like of them, and none of them collides
// with what the platform or the webview has already taken.
//
// Bare single letters are for what is on screen, and each is `when`-gated to
// the app that owns it. The same letter means the same kind of thing in every
// app that has it: `j` and `k` move, `e` is done with it, `s` stars it, `h`
// puts it off, `#` deletes it, `b` lays the list out the other way. The whole
// vocabulary, and where each came from, is in docs/plans/consistency.md, "Keys".
// `listKeys`, `timeKeys` and `pressKeys` below write those rows, so the words
// for them match too.
//
// # The one rule
//
// A bare letter is a letter when the caret is in a field. `whileTyping` is
// how the few exceptions -- the ones with a modifier in them -- say so.
//
// # Ids
//
// `id: 'mail:archive'` is the app and the name of the action in its action
// pane or list bar. It is how a button's tooltip and a menu's row find the key
// (`hintFor`, through `key-hints.ts`), so no component types a key into its
// words. Two spellings of one action share the id; the first is the one shown.

import { tick } from 'svelte'
import { agent } from '../assistant/agent.svelte'
import { help } from '../help/help.svelte'
import { api, isWeb, mobileShell } from '../api'
import { APPS, BAR_ORDER, hasSidebar } from '../apps'
import { canOpenWindows, pinned } from './appwindow'
import { addIconLabel, removeIconLabel } from './app-icons'
import { appIcons } from './app-icons.svelte'
import { calendar } from '../calendar/calendar.svelte'
import { EDITOR_KEYS, SCREEN_KEYS } from '../editor/editor-keys'
import { feed } from '../feed/feed.svelte'
import { details, phone } from '../phone/phone.svelte'
import { HEALTH_RANGE_VIEWS, health } from '../health/health.svelte'
import { logMeal } from '../health/log-meal'
import { provideKeys } from '../ui/key-hints'
import { SEQUENCE_MS, chordOf, isTyping, match, withoutShift, type Binding } from '../ui/keys'
import { library } from '../library/library.svelte'
import { mailboxDisplayName, mailboxHasTabs, unifiedMailboxId } from '../mail/mail'
import { mail } from '../mail/mail.svelte'
import { mailwrite } from '../mail/mailwrite.svelte'
import { tidyMenu } from '../ui/menu'
import { menu } from '../ui/menu.svelte'
import { thisMonth } from '../money/money'
import { money } from '../money/money.svelte'
import { notes } from '../notes/notes.svelte'
import { notify } from '../ui/notify.svelte'
import { offered, offeredNew } from '../ui/offers'
import { overview } from '../overview/overview.svelte'
import { panels } from '../ui/panels.svelte'
import { GRADES } from '../practice/practice'
import { practice } from '../practice/practice.svelte'
import { reader } from '../reader/reader.svelte'
import { pillPress } from '../sessions/press'
import { openSessions } from '../sessions/go'
import { sessions } from '../sessions/sessions.svelte'
import { screentime } from '../screentime/screentime.svelte'
import { files } from '../files/files.svelte'
import { filesUi, removeSelection } from '../files/files-ui.svelte'
import { SETTINGS_ENTRIES, SETTINGS_PAGES, settingOn } from '../settings/settings-map'
import { servesNothing, settingsEntryShown, settingsTabShown } from '../settings/settings-shown'
import { sidebar } from './sidebar.svelte'
import { assistant } from '../assistant/assistant.svelte'
import { app, type Section } from '../state.svelte'
import { addDays, todayIso } from '../time'
import { todo } from '../todo/todo.svelte'
import { undo } from '../ui/undo.svelte'
import { voice } from '../voice/voice.svelte'

/**
 * Put the caret in the bar at the top of the window, which searches the open
 * app -- see `CommandBar.svelte`.
 *
 * Found by attribute rather than by reaching into the component. Every app
 * used to have a field of its own wearing it; there is one now, and the
 * attribute is still the contract, so nothing here needs to know which
 * component draws it.
 */
export function focusSearch() {
  const field = document.querySelector<HTMLInputElement>('[data-search]')
  if (!field) return
  field.focus()
  // At the end of whatever is already there -- a search somebody is coming
  // back to, or one a menu has just started for them (`in:Receipts `).
  const end = field.value.length
  field.setSelectionRange(end, end)
}

/**
 * Is this app the one on screen, and past the lock?
 *
 * `panels.settings === null` as well as the section match: Settings is drawn
 * in the same pane an app's own view would be, in its place rather than over
 * it, so while it is open the app underneath is not actually on screen even
 * though `app.section` still names it. Without this a bare `s` left focused
 * on a Settings tab button -- not a field, so `isTyping` would not catch it
 * -- could star a journal entry nobody can see. The reader is the same: it
 * takes the app's stage while a document is open in it, so the app's own
 * bare keys stay quiet behind it.
 */
function inApp(section: Section): () => boolean {
  return () =>
    app.screen === 'main' && app.section === section && panels.settings === null && !reader.shown
}

/**
 * Is a dialog over the window?
 *
 * Asked of the document rather than of `panels`, and that is the point.
 * `panels` knows about the dialogs it owns -- the help sheet and the palette
 * -- and knows nothing about the half-dozen a component raises for itself:
 * the delete confirmation, a journal's settings, the "subscribe to a
 * calendar" sheet. So a bare letter stayed live behind all of them, and `j`
 * pressed over a confirmation asking whether to delete an entry quietly
 * opened a different one behind it.
 *
 * Settings used to be a third dialog `panels` owned and is not any longer:
 * it is a page in the panes, the way any other app is, so it must not stop
 * the app-switching keys or the palette the way a real dialog does -- that
 * is the whole point of it no longer being modal. A letter typed into one of
 * its own fields is still caught, the same way typing into Notes or Mail is:
 * by `isTyping`, below, not by this function. What a stray letter typed
 * *outside* a field must not do -- reach an app Settings is currently
 * standing in front of -- is `inApp`'s job, above.
 *
 * The invariant this leans on is already written down and already relied on:
 * every modal in the application declares `aria-modal="true"`, which is what
 * `trapFocus` is a promise about. A dialog that forgets it has a bigger
 * problem than its shortcuts.
 */
function dialogOpen(): boolean {
  // Nothing counts while the help sheet is asking what applies: it is asking
  // about the window it will not be covering. See `panels.listing`.
  if (panels.listing) return false
  // Not `panels.palette`: commands are typed into the bar at the top of the
  // window now, which is a field rather than a dialog over it, and a field
  // already stops the bare letters through `isTyping`. The chords that fire
  // while typing -- the next app, start the next thing -- should still fire
  // from there.
  if (panels.shortcuts) return true
  return modalInDom()
}

/**
 * The DOM half of `dialogOpen`, answered once per sweep of the table.
 *
 * The query itself is cheap; asking it once per *binding* is not. `match`
 * calls `when` on every candidate row and most of the `when`s here are
 * `anywhere`, so a single press asked the document thirty-two times -- four
 * even with the caret in a field, where the table narrows to the chords that
 * fire while typing. And the keyboard handler runs on every keystroke,
 * including every keystroke typed into an editor, where nothing is over the
 * window and the answer is the same `false` every time.
 *
 * It is also worse than it looks in a micro-benchmark: typing mutates the
 * document, which throws away whatever the engine had cached about the
 * selector, so each of those queries is a fresh walk. Measured on a long
 * journal entry this was the largest piece of the application's own code on
 * the typing path -- more than the editor's own `onUpdate`.
 *
 * Scoped rather than cached outright, because the answer genuinely does
 * change: a dialog opens and the next keystroke must see it. `oneSweep` holds
 * it for the length of one pass over the table and drops it on the way out,
 * so nothing that runs *between* two passes -- an action opening a dialog,
 * a component mounting one -- can be answered from a stale reading.
 *
 * And the scope belongs to whoever opened it. `sweeping` is what makes that
 * true: this table has readers other than the keyboard -- the tray composing
 * its menu, the app bar building a right-click menu from `entriesFor` -- and
 * they run outside any sweep. Caching for them as well would mean a menu
 * built from whatever was on screen at some unrelated earlier moment, which
 * a dialog dismissed with the mouse leaves nothing behind to correct.
 */
let sweeping = false
let modalSeen: boolean | null = null

function modalInDom(): boolean {
  if (!sweeping) return document.querySelector('[aria-modal="true"]') !== null
  modalSeen ??= document.querySelector('[aria-modal="true"]') !== null
  return modalSeen
}

/**
 * Run `sweep` with one shared answer to "is a dialog over the window?".
 *
 * Wrap a pass over the table, never the running of what it found: an action
 * is entitled to open a dialog, and the next thing to ask has to see it.
 *
 * The outer state is put back rather than cleared, so that a sweep nested
 * inside another -- there is none today, and an action reading the table
 * would make one -- cannot end the answer the outer pass is still using.
 */
function oneSweep<T>(sweep: () => T): T {
  const outer = sweeping
  sweeping = true
  try {
    return sweep()
  } finally {
    sweeping = outer
    if (!outer) modalSeen = null
  }
}

/** Anywhere past the lock screen, with no dialog over the window. */
/**
 * Focus is on something Enter already activates -- or something a reader is
 * typing into.
 *
 * `INPUT`/`TEXTAREA`/`SELECT` joined `BUTTON`/`A`/`SUMMARY` here for finding
 * 1: `Tab`/`Shift+Tab` (the mail category tabs) used to fire with the
 * caret in the mail search field, stealing the tab the field needed to move
 * on from rather than stepping a category.
 */
function focusIsControl(): boolean {
  const el = document.activeElement as HTMLElement | null
  if (!el || el === document.body) return false
  return (
    /^(BUTTON|A|SUMMARY|INPUT|TEXTAREA|SELECT)$/.test(el.tagName) ||
    el.getAttribute('role') === 'button' ||
    el.getAttribute('role') === 'tab'
  )
}

/** Is a practice session showing the strong answer, with its grade still to
 *  be settled? A stuck card asks something else first. */
function gradingCard(): boolean {
  if (!inApp('practice')() || practice.place.at !== 'session') return false
  const session = practice.session
  return !!session && !session.stuck && !!practice.sessionCard && session.answering.stage === 'told'
}

/** Is a practice session showing a card that is thought about and then turned
 *  over, still on its question? */
function turningCard(): boolean {
  if (!inApp('practice')() || practice.place.at !== 'session') return false
  const session = practice.session
  return (
    !!session &&
    !session.stuck &&
    !!practice.sessionCard?.flip &&
    session.answering.stage === 'asked'
  )
}

/** The thread id of the focused row in the list, if focus is on one. */
function focusedThreadRow(): string | null {
  const el = document.activeElement as HTMLElement | null
  const row = el?.closest<HTMLElement>('[data-thread]')
  return row?.dataset.thread ?? null
}

function sameThread(a: string | null | undefined, b: string | null | undefined): boolean {
  return a != null && a === b
}

function anywhere(): boolean {
  return app.screen === 'main' && !dialogOpen()
}

/**
 * `anywhere`, but only while an app is the thing on screen.
 *
 * For the keys that act on *this app* -- start the next thing, search it.
 * Settings is not a dialog any more, so `anywhere` is true over it, but the
 * app it stands in front of is not on screen: `c` there would start a task in
 * a list nobody can see, or do nothing at all because its field is not
 * mounted. See `inApp` for the same rule applied to one app's own keys.
 */
function inAnyApp(): boolean {
  return anywhere() && panels.settings === null
}

/** Where the bar at the top searches: an app, or Activity. */
function searchable(): boolean {
  return anywhere() && (panels.settings === null || panels.settings === 'activity')
}

/**
 * Dev-only: log how long a Mail shortcut takes from key to redrawn screen.
 *
 * Against "The speed budget" in `docs/plans/mail.md` -- 60ms, key to
 * redrawn screen -- which is measured, not admired, so this measures it.
 * `performance.now()` is read on either side of the frame the key's own
 * synchronous `run()` schedules; a `requestAnimationFrame` after `run()`
 * fires once the browser has actually painted that work, which is the
 * moment the budget is about, not the moment `run()` returns -- most of
 * these are optimistic and return before their `await` has gone anywhere.
 * Eliminated from a release build the same way `MOCK` is: `import.meta.env.DEV`
 * is a literal Vite substitutes at build time.
 */
function timeToPaint(hit: Binding) {
  if (!import.meta.env.DEV || hit.group !== 'Mail') return
  const start = performance.now()
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      const ms = performance.now() - start
      console.debug(`[mail] ${hit.keys} "${hit.label}" → paint in ${ms.toFixed(1)}ms`)
    })
  })
}

/**
 * Is Money on a pane that is about one month -- where the arrows step it?
 * Not the account and rule lists, which have no month to step.
 */
function monthly(): boolean {
  return money.view === 'transactions' || money.view === 'budget' || money.view === 'reports'
}

/** Is Screen time on a pane that is about a stretch of time -- the summary
 *  or the timeline -- where the arrows step it? */
function stepsInTime(): boolean {
  return screentime.view === 'summary' || screentime.view === 'timeline'
}

/** Is the summary's range, or the timeline's day, already today's? */
function atScreenPresent(): boolean {
  return screentime.view === 'timeline'
    ? screentime.timelineDate >= todayIso()
    : screentime.atPresent
}

/** One range on the summary, one day on the timeline. */
function stepScreenTime(delta: -1 | 1) {
  if (screentime.view === 'timeline') {
    screentime.openTimeline(addDays(screentime.timelineDate, delta))
  } else {
    screentime.step(delta)
  }
}

/** Is this app on screen, with nothing over it? What nearly every row below
 *  asks. */
function here(section: Section): () => boolean {
  const open = inApp(section)
  return () => anywhere() && open()
}

/** The rows of the list on screen, top to bottom: what is marked `data-row`
 *  inside a `data-key-list`. A subtask's "add" line is a row for the arrow
 *  keys and not a thing to open. */
function rowsOnScreen(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>('[data-key-list] [data-row]')].filter(
    (el) => !el.dataset.row!.endsWith(':add') && el.getClientRects().length > 0,
  )
}

/** The row last stepped to: a list may draw the same thing twice (due today,
 *  and in its project), and the id alone would find the first one again. */
let steppedTo: HTMLElement | null = null

/**
 * Open the row after, or before, the open one, in the order they are drawn.
 *
 * Off the page rather than out of a store: how a list is grouped, folded and
 * sorted is its component's business, and "next" means the next one down. With
 * the open one out of sight, or nothing open, it starts at the first row there.
 */
function stepRow(current: string | null, open: (id: string) => unknown, step: 1 | -1) {
  const rows = rowsOnScreen()
  if (rows.length === 0) return
  const known =
    steppedTo?.isConnected && steppedTo.dataset.row === current ? rows.indexOf(steppedTo) : -1
  const at = known >= 0 ? known : rows.findIndex((r) => r.dataset.row === current)
  const next = at < 0 ? rows[0]! : rows[at + step]
  if (!next) return
  const onRow = document.activeElement?.closest('[data-row]') != null
  steppedTo = next
  void open(next.dataset.row!)
  next.scrollIntoView({ block: 'nearest' })
  if (onRow) next.focus({ preventScroll: true })
}

/** Is the keyboard free for the open thing: on nothing, or on its own row in
 *  the list, rather than on some other button that a key would be meant for? */
function onOpenThing(current: string | null): boolean {
  if (!focusIsControl()) return true
  const row = document.activeElement?.closest<HTMLElement>('[data-row]')
  return row != null && row.dataset.row === current
}

/** Press what a bar on screen offers: see `offers.ts`. One that asks which
 *  opens its menu under its button, or in the middle when it is behind the ⋯. */
function pressOffered(id: string) {
  const action = offered(id)
  if (!action) return
  if (!action.menu) return void action.run?.()
  const at = document.querySelector(`[data-action="${id}"]`)?.getBoundingClientRect()
  menu.showAt(
    at?.left ?? window.innerWidth / 2,
    at ? at.bottom + 4 : window.innerHeight / 2,
    tidyMenu(action.menu()),
  )
}

type Row = Binding & { group: Group }

/** `j` and `k`, and the arrows while the list has the keyboard: the next and
 *  the previous `one`. */
function listKeys(
  section: Section,
  one: string,
  step: (by: 1 | -1) => unknown,
  when: () => boolean = () => true,
): Row[] {
  const on = here(section)
  return (
    [
      ['j', 1],
      ['ArrowDown', 1],
      ['k', -1],
      ['ArrowUp', -1],
    ] as const
  ).map(([keys, by]) => ({
    id: `${section}:${by > 0 ? 'next' : 'previous'}`,
    keys,
    label: by > 0 ? `Next ${one}` : `Previous ${one}`,
    group: APPS[section].label,
    when: () => on() && when() && (keys.length === 1 || listOwnsArrows()),
    run: () => void step(by),
  }))
}

/** `listKeys` for a list whose rows are on the page to be read off it. With
 *  none there -- a goal's page, an empty list -- the keys are left alone, and
 *  an arrow scrolls. */
function rowKeys(
  section: Section,
  one: string,
  current: () => string | null,
  open: (id: string) => unknown,
  when: () => boolean = () => true,
): Row[] {
  return listKeys(
    section,
    one,
    (by) => stepRow(current(), open, by),
    () => when() && rowsOnScreen().length > 0,
  )
}

/** `←`, `→` and `t`, wherever a page is one day, week or month of many. */
function timeKeys(
  section: Section,
  when: () => boolean,
  step: (by: 1 | -1) => unknown,
  now: { label: string; run: () => unknown },
  canGoOn: () => boolean = () => true,
): Row[] {
  const on = here(section)
  const group = APPS[section].label
  return [
    {
      id: `${section}:prev`,
      keys: 'ArrowLeft',
      label: 'Earlier',
      group,
      when: () => on() && when(),
      run: () => void step(-1),
    },
    {
      id: `${section}:next-stretch`,
      keys: 'ArrowRight',
      label: 'Later',
      group,
      when: () => on() && when() && canGoOn(),
      run: () => void step(1),
    },
    {
      id: `${section}:today`,
      keys: 't',
      label: now.label,
      group,
      when: () => on() && when(),
      run: () => void now.run(),
    },
  ]
}

/**
 * Keys that press an action of the app's own bars, by its id: the button and
 * the key are one thing, so they cannot come to differ. `open` is the thing
 * the action is about; Enter, Delete and Backspace wait until the keyboard is
 * on it, or on nothing.
 */
function pressKeys(
  section: Section,
  spellings: string[],
  action: string,
  label: string,
  open: () => string | null = () => null,
): Row[] {
  const on = here(section)
  return spellings.map((keys) => ({
    id: `${section}:${action}`,
    keys,
    label,
    group: APPS[section].label,
    when: () => on() && offered(action) !== null && (keys.length === 1 || onOpenThing(open())),
    run: () => pressOffered(action),
  }))
}

/** `#` is Gmail's; Delete and Backspace are everybody else's, Backspace being
 *  the key a Mac labels "delete". */
const DELETE_KEYS = ['#', 'Delete', 'Backspace']

/** What the last thing done can be undone with, while it is still offered:
 *  mail just moved, a message on its way out, or a toast with an Undo on it,
 *  whichever came last. */
function undoable(): (() => void) | null {
  const offers = notify.toasts
    .filter((t) => t.action?.label === 'Undo')
    .map((t) => ({ since: t.since, run: () => notify.act(t) }))
  const moved = undo.latest
  if (moved) offers.push({ since: moved.since, run: () => void undo.take() })
  const sending = mail.sendingUndo
  if (sending) offers.push({ since: sending.since, run: () => void mail.undoSend() })
  return offers.sort((a, b) => a.since - b.since).at(-1)?.run ?? null
}

/** The `n`th app in the bar down the side, counting from one. */
function appInBar(n: number): Section | undefined {
  return BAR_ORDER.filter((s) => app.canShow(s))[n - 1]
}

/** Move the journal's selection by `step` rows through the loaded list. */
function stepEntry(step: 1 | -1) {
  const rows = app.entries
  if (rows.length === 0) return
  const at = rows.findIndex((e) => e.id === app.selectedEntry)
  const next = rows[Math.min(rows.length - 1, Math.max(0, at + step))]
  if (next && next.id !== app.selectedEntry) void app.openEntry(next.id)
}

/**
 * The headings actions are filed under, in the order every surface draws
 * them.
 *
 * One list rather than two. The help sheet and the system tray both draw the
 * table under headings, and each used to decide the order for itself -- the
 * tray from a `TRAY_GROUPS` list of its own, the sheet from whichever row
 * happened to be declared first. So an app added later sat fifth in one menu
 * and last in the other, for no reason anybody could see. The order here is
 * the app bar's, with the two headings that belong to no app at the top and
 * the vault's at the foot.
 */
export const GROUPS = [
  'Everywhere',
  'Go to',
  'Journal',
  'Notes',
  'Tasks',
  'Calendar',
  'Library',
  'Mail',
  'Feed',
  'Money',
  'Screen time',
  'Files',
  'Health',
  'Practice',
  'Home',
  'Assistant',
  'Vault',
] as const
export type Group = (typeof GROUPS)[number]

/**
 * The table.
 *
 * Grouped by app, keyboard rows first and then the quick actions, so a new
 * shortcut has an obvious place to go. What the *reader* sees is ordered by
 * [`GROUPS`] rather than by this file, so where a row sits here decides only
 * its place within its own heading.
 *
 * `group` is narrowed to [`Group`] rather than left as `Binding`'s wider
 * `string`: a misspelt heading would otherwise be a section of one that no
 * surface knows how to order.
 */
export const ACTIONS: Row[] = [
  // ── The palette ─────────────────────────────────────────────────────
  //
  // First in the table because it is the way to everything else in it. The
  // chord rather than a bare letter, and `whileTyping`, because the whole
  // point is to be reachable from wherever the cursor already is.
  {
    keys: 'mod+k',
    label: 'Find a command',
    group: 'Everywhere',
    keywords: ['palette', 'command', 'run', 'search actions'],
    icon: 'search',
    whileTyping: true,
    // Past the lock screen, and *not* gated on `anywhere()`: the same key
    // that puts the bar into command mode takes it out again, and over a
    // dialog the bar is still the way to everything.
    when: () => app.screen === 'main',
    run: () => (panels.palette ? panels.closePalette() : panels.openPalette()),
  },
  // ── Go to ───────────────────────────────────────────────────────────
  //
  // `g`, then a letter of the app's name: Superhuman's, and Linear's. Where
  // the first letter was taken, the reason for the one it has is beside it.
  ...(
    [
      ['overview', 'o'],
      ['notes', 'n'],
      ['todo', 't'],
      ['calendar', 'c'],
      ['library', 'l'],
      ['mail', 'm'],
      ['feed', 'f'],
      ['money', 'b'], // bank: `m` is Mail's
      ['screentime', 'h'], // hourglass, its icon: `s` is Mail's Starred
      ['files', 'e'], // explorer: `f` is the Feed's, and `d` Mail's Drafts
      ['health', 'p'], // pulse, its icon: `h` is Screen time's
      ['practice', 'q'], // quiz: `p` is Health's, and `r` Mail's unread
      ['journal', 'j'],
      ['assistant', 'a'],
    ] as const satisfies readonly (readonly [Section, string])[]
  ).map(([section, letter]): Row => ({
    id: `go:${section}`,
    keys: `g ${letter}`,
    label: APPS[section].label,
    group: 'Go to',
    when: () => anywhere() && app.canShow(section),
    run: () => app.setSection(section),
  })),
  // Not an app, and reached the same way. `v`: `a` is the Assistant's.
  {
    id: 'app:activity',
    keys: 'g v',
    label: 'Activity',
    group: 'Go to',
    keywords: [
      'history',
      'undo',
      'needs you',
      ...SETTINGS_ENTRIES.filter((e) => e.tab === 'activity').flatMap((e) => [
        e.label.toLowerCase(),
        ...(e.words ?? '').split(' '),
      ]),
    ],
    icon: 'bell',
    when: anywhere,
    run: (typed) => {
      const found = typed ? settingOn('activity', typed, settingsEntryShown) : undefined
      panels.openSettings('activity', found?.part ?? null)
    },
  },
  // Slack's, and every browser's: the first nine in the bar. A second
  // spelling of the rows above, so the label is the app's own name, read when
  // it is asked for -- which app is third depends on the vault. Left to the
  // browser on web access, whose tabs they are.
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n): Row => ({
    keys: `mod+${n}`,
    get label() {
      const section = appInBar(n)
      return section ? APPS[section].label : `App ${n} in the bar`
    },
    group: 'Go to',
    whileTyping: true,
    when: () => !isWeb && !pinned && anywhere() && appInBar(n) !== undefined,
    run: () => app.setSection(appInBar(n)!),
  })),
  // Slack's and the Finder's. Not on web access either: a browser goes back a
  // page with them.
  {
    id: 'go:back',
    keys: 'mod+[',
    label: 'Previous app',
    group: 'Go to',
    whileTyping: true,
    when: () => !isWeb && anywhere() && app.visited(-1) !== null,
    run: () => app.revisit(-1),
  },
  {
    id: 'go:forward',
    keys: 'mod+]',
    label: 'Next app in history',
    group: 'Go to',
    whileTyping: true,
    when: () => !isWeb && anywhere() && app.visited(1) !== null,
    run: () => app.revisit(1),
  },
  {
    keys: 'mod+j',
    label: 'Cycle through apps',
    group: 'Go to',
    whileTyping: true,
    when: anywhere,
    run: () => app.nextSection(),
  },

  // ── Everywhere ──────────────────────────────────────────────────────
  {
    id: 'app:new',
    keys: 'c',
    label: 'New in this app',
    group: 'Everywhere',
    when: inAnyApp,
    run: () => create(),
  },
  {
    id: 'app:new',
    keys: 'mod+n',
    label: 'New in this app',
    group: 'Everywhere',
    whileTyping: true,
    when: inAnyApp,
    run: () => create(),
  },
  {
    id: 'app:search',
    keys: '/',
    label: 'Search this app',
    group: 'Everywhere',
    when: searchable,
    run: focusSearch,
  },
  {
    id: 'app:search',
    keys: 'mod+f',
    label: 'Search this app',
    group: 'Everywhere',
    whileTyping: true,
    when: searchable,
    run: focusSearch,
  },
  // Only while an Undo is on screen to be pressed. In a field Ctrl/Cmd Z is
  // the field's own.
  ...['z', 'mod+z'].map((keys): Row => ({
    id: 'app:undo',
    keys,
    label: 'Undo the last change',
    group: 'Everywhere',
    when: () => anywhere() && undoable() !== null,
    run: () => undoable()?.(),
  })),
  {
    id: 'window:sidebar',
    keys: 'mod+\\',
    label: 'Show or hide the sidebar',
    group: 'Everywhere',
    keywords: ['fold', 'collapse', 'expand', 'panel', 'folders', 'navigation'],
    icon: 'sidebar',
    whileTyping: true,
    // Not every app has one (`hasSidebar`); Settings draws its own tabs.
    when: () => inAnyApp() && hasSidebar(app.section),
    run: () => sidebar.toggle(app.section),
  },
  {
    keys: 'mod+shift+n',
    label: 'Open this app in a new window',
    group: 'Everywhere',
    keywords: ['window', 'separate', 'pop out', 'detach', 'side by side'],
    icon: 'restore',
    whileTyping: true,
    // From the main window only: a window of one app is already that. Nor
    // for a vault on another computer -- see `appwindow.ts`.
    when: () => canOpenWindows && inAnyApp(),
    run: () => void api.openAppWindow(app.section).catch(() => {}),
  },
  // The open app's own icon on this computer: in the main window, and in that
  // app's own. No key. One row or the other, by whether it is there.
  {
    get label() {
      return addIconLabel(appIcons.place ?? 'applications')
    },
    group: 'Everywhere',
    keywords: ['dock', 'taskbar', 'start menu', 'launcher', 'shortcut', 'pin', 'icon'],
    icon: 'plus',
    when: () => inAnyApp() && appIcons.offered(app.section) && !appIcons.has(app.section),
    run: () => appIcons.set(app.section, true),
  },
  {
    get label() {
      return removeIconLabel(appIcons.place ?? 'applications')
    },
    group: 'Everywhere',
    keywords: ['dock', 'taskbar', 'start menu', 'launcher', 'shortcut', 'unpin', 'icon'],
    icon: 'close',
    when: () => inAnyApp() && appIcons.offered(app.section) && appIcons.has(app.section),
    run: () => appIcons.set(app.section, false),
  },
  {
    id: 'assistant:open',
    keys: 'a',
    label: 'Ask Jatayu',
    group: 'Everywhere',
    when: () => anywhere() && agent.supported,
    // In its own app the conversation is already the page, so the key that
    // would open the rail puts the caret in the box instead -- the thing
    // somebody pressing it there wanted.
    run: () => (app.section === 'assistant' ? agent.focusComposer() : void agent.toggle()),
  },
  {
    // Slack's key for the panel at the right, from inside a field too.
    id: 'assistant:open',
    keys: 'mod+.',
    label: 'Ask Jatayu',
    group: 'Everywhere',
    whileTyping: true,
    when: () => anywhere() && agent.supported,
    run: () => (app.section === 'assistant' ? agent.focusComposer() : void agent.toggle()),
  },
  {
    id: 'sessions:open',
    keys: 'mod+shift+l',
    label: 'Open Sessions',
    group: 'Everywhere',
    keywords: ['session', 'workout', 'focus', 'checklist', 'timer', 'start'],
    icon: 'list',
    whileTyping: true,
    // With Tasks put away they are listed in the pane.
    when: () => anywhere(),
    run: () => void openSessions(),
  },
  {
    id: 'sessions:done',
    keys: 'mod+shift+d',
    label: 'Done with this step',
    group: 'Everywhere',
    keywords: ['session', 'next', 'set'],
    icon: 'tick',
    whileTyping: true,
    when: () => anywhere() && sessions.front?.current != null,
    run: () => pillPress('done'),
  },
  {
    // No key: typed by name. In the app's own bar it is a button.
    id: 'health:log-meal',
    label: 'Log a meal',
    group: 'Everywhere',
    keywords: ['food', 'eat', 'ate', 'breakfast', 'lunch', 'dinner', 'snack', 'calories', 'photo'],
    icon: 'meal',
    when: () => app.screen === 'main' && app.canShow('health'),
    run: () => logMeal(),
  },
  {
    id: 'app:settings',
    keys: 'mod+,',
    label: 'Settings',
    group: 'Everywhere',
    keywords: ['preferences', 'options', 'configure'],
    icon: 'settings',
    whileTyping: true,
    when: anywhere,
    run: () => panels.openSettings(),
  },
  {
    keys: 'Escape',
    get label() {
      return panels.settings === 'activity' ? 'Close Activity' : 'Close settings'
    },
    group: 'Everywhere',
    // Deliberately not `whileTyping`: with the caret in the password field or
    // the assistant's instructions box, Escape must do nothing, the same as
    // it does in the journal's own editor -- `match` already skips a row
    // without `whileTyping` the moment `isTyping` is true, so that is free.
    // `!modalInDom()` keeps this from firing *as well as* a sheet raised over
    // Settings -- "Add account" and the like close themselves on Escape (see
    // their own `<svelte:window>` handlers) and must not take Settings with
    // them.
    when: () => app.screen === 'main' && panels.settings !== null && !modalInDom(),
    run: () => panels.closeSettings(),
  },
  // These two are deliberately the only chords a dialog does not stop, and
  // for the same reason: neither moves the caret or navigates. Writing to
  // disk and sealing the vault are things somebody should be able to do from
  // wherever they are, including from on top of a confirmation they have not
  // answered -- and a lock takes every dialog with it on the way out.
  {
    keys: 'mod+s',
    label: 'Save everything now',
    group: 'Everywhere',
    whileTyping: true,
    when: () => app.screen === 'main',
    // Every store that debounces a write, through the one registry -- not a
    // list of them kept here. This row named four stores and the notes app
    // was never added to it, so the only shortcut in the application whose
    // whole promise is "everything, now" quietly did not write notes.
    run: () => void app.flushAll(),
  },
  {
    id: 'app:lock',
    keys: 'mod+l',
    label: 'Lock this screen',
    group: 'Everywhere',
    keywords: ['sign out', 'seal', 'away'],
    icon: 'lock',
    whileTyping: true,
    when: () => app.screen === 'main',
    run: () => void app.lockScreen(),
  },
  // `?` is Gmail's, `Ctrl/Cmd /` Slack's and Claude's.
  ...['?', 'mod+/'].map((keys): Row => ({
    id: 'app:keys',
    keys,
    label: 'Keyboard shortcuts',
    group: 'Everywhere',
    keywords: ['keys', 'help', 'hotkeys', 'cheat sheet'],
    whileTyping: keys !== '?',
    // Opens when nothing is over the window, and closes when the thing over
    // the window is this sheet -- which is what makes it a toggle rather
    // than a key that only works in one direction.
    when: () => app.screen === 'main' && (panels.shortcuts || anywhere()),
    run: () => panels.toggleShortcuts(),
  })),

  // F1 is help on Windows and Linux; a Mac's F1 dims the screen, and its own
  // key for help is Cmd ?. Both work while typing, and on every screen.
  ...['F1', 'mod+shift+?'].map((keys): Row => ({
    id: 'app:help',
    keys,
    label: 'Help',
    group: 'Everywhere',
    keywords: ['how to', 'documentation', 'manual', 'guide', 'what is', 'support'],
    icon: 'help',
    whileTyping: true,
    run: () => help.toggle(),
  })),

  // ── Journal ─────────────────────────────────────────────────────────
  ...listKeys('journal', 'entry', stepEntry),
  ...pressKeys('journal', ['Enter'], 'edit', 'Write in this entry', () => app.selectedEntry),
  {
    id: 'journal:star',
    keys: 's',
    label: 'Star this entry',
    group: 'Journal',
    when: () => here('journal')() && !!app.selectedEntry,
    run: () => void app.toggleStar(app.selectedEntry!),
  },
  {
    id: 'journal:today',
    keys: 't',
    label: 'Today’s entry',
    group: 'Journal',
    when: here('journal'),
    run: () => void app.newEntry(),
  },
  ...pressKeys('journal', ['b'], 'layout', 'Show or hide the month'),
  ...pressKeys('journal', DELETE_KEYS, 'delete', 'Delete this entry…', () => app.selectedEntry),

  // ── Notes ───────────────────────────────────────────────────────────
  //
  // The caret is usually in the note: Escape lets go of it (`RichText`), and
  // then the list moves under `j` and `k`. Enter goes back to it.
  ...rowKeys(
    'notes',
    'note',
    () => notes.selected,
    (id) => notes.openNote(id),
  ),
  ...pressKeys('notes', ['Enter'], 'edit', 'Write in this note', () => notes.selected),
  {
    id: 'notes:pin',
    keys: 's',
    label: 'Pin or unpin this note',
    group: 'Notes',
    when: () => here('notes')() && !!notes.open,
    run: () => void notes.togglePinned(),
  },
  ...pressKeys('notes', DELETE_KEYS, 'delete', 'Delete this note…', () => notes.selected),

  // ── Todo ────────────────────────────────────────────────────────────
  ...rowKeys(
    'todo',
    'task',
    () => todo.selectedTask,
    (id) => todo.open(id),
  ),
  {
    id: 'todo:done',
    keys: 'e',
    label: 'Complete the task',
    group: 'Tasks',
    when: () => here('todo')() && !!todo.selectedTask,
    run: () => todo.toggleDone(todo.selectedTask!),
  },
  {
    id: 'todo:due',
    keys: 'h',
    label: 'Move to another day…',
    group: 'Tasks',
    when: () => here('todo')() && !!todo.selectedTask,
    run: () => (todo.wantsDue = todo.selectedTask),
  },
  ...pressKeys('todo', DELETE_KEYS, 'delete', 'Delete the task…', () => todo.selectedTask),
  // Not while the assistant is being talked to: Escape ends that first.
  {
    id: 'todo:back',
    keys: 'Escape',
    label: 'Close task details',
    group: 'Tasks',
    when: () => here('todo')() && !!todo.selectedTask && !voice.active,
    run: () => void todo.open(null),
  },
  {
    // Not `x`, which ticks a row in every list that has ticks.
    id: 'todo:finished',
    keys: 'f',
    label: 'Show or hide finished tasks',
    group: 'Tasks',
    when: here('todo'),
    run: () => todo.setStatusFilter(todo.statusFilter === 'done' ? 'open' : 'done'),
  },
  {
    id: 'todo:layout',
    keys: 'b',
    label: 'Switch between board and list',
    group: 'Tasks',
    when: () => here('todo')() && todo.boardable,
    run: () => todo.setView(todo.effectiveView === 'board' ? 'list' : 'board'),
  },

  // ── Calendar ────────────────────────────────────────────────────────
  //
  // These were a `<svelte:window>` handler inside `CalendarView`, which is
  // why they are the only group here that is a move rather than an addition.
  {
    keys: 'd',
    label: 'Day view',
    group: 'Calendar',
    when: here('calendar'),
    run: () => calendar.setView('day'),
  },
  {
    keys: 'w',
    label: 'Week view',
    group: 'Calendar',
    when: here('calendar'),
    run: () => calendar.setView('week'),
  },
  {
    keys: 'm',
    label: 'Month view',
    group: 'Calendar',
    when: here('calendar'),
    run: () => calendar.setView('month'),
  },
  ...timeKeys(
    'calendar',
    () => true,
    (by) => calendar.step(by),
    { label: 'Today', run: () => calendar.goToday() },
  ),
  {
    id: 'calendar:rail',
    keys: 'mod+shift+b',
    label: 'Show or hide tasks to schedule',
    group: 'Calendar',
    keywords: ['fold', 'collapse', 'expand', 'panel', 'rail', 'tasks'],
    icon: 'sidebarRight',
    when: () => here('calendar')() && !phone.on,
    run: () => calendar.toggleRail(),
  },
  {
    id: 'calendar:back',
    keys: 'Escape',
    label: 'Close details',
    group: 'Calendar',
    when: () => here('calendar')() && calendar.selection !== null,
    run: () => (calendar.selection = null),
  },
  // A block goes at once; an event, which may have guests, asks in its pane.
  ...DELETE_KEYS.map((keys): Row => ({
    keys,
    label: 'Remove the selected time block',
    group: 'Calendar',
    when: () => here('calendar')() && calendar.selection?.kind === 'block',
    run: () => removeSelectedBlock(),
  })),
  ...pressKeys('calendar', DELETE_KEYS, 'delete', 'Delete the event…'),
  ...pressKeys('calendar', ['Enter'], 'edit', 'Edit the event'),

  // ── Library ─────────────────────────────────────────────────────────
  ...rowKeys(
    'library',
    'item',
    () => library.selected,
    (id) => library.open(id),
  ),
  ...pressKeys('library', ['e'], 'status', 'Start, finish or mark caught up'),
  {
    id: 'library:favourite',
    keys: 's',
    label: 'Favorite this item',
    group: 'Library',
    when: () => here('library')() && !!library.selected,
    run: () => void library.toggleFavourite(library.selected!),
  },
  ...pressKeys('library', ['h'], 'upnext', 'Add to or remove from Up Next'),
  ...pressKeys('library', ['p'], 'listen', 'Listen or pause'),
  ...pressKeys('library', DELETE_KEYS, 'delete', 'Delete this item…', () => library.selected),
  {
    id: 'library:back',
    keys: 'Escape',
    label: 'Close the item',
    group: 'Library',
    when: () => here('library')() && !!library.selected && !voice.active,
    run: () => library.close(),
  },
  {
    // Not `v`, which moves a thing in every list where things can be moved.
    id: 'library:layout',
    keys: 'b',
    label: 'Switch between covers and list',
    group: 'Library',
    when: here('library'),
    run: () => library.setView(library.view === 'grid' ? 'list' : 'grid'),
  },

  // ── Mail ────────────────────────────────────────────────────────────
  //
  // Three deliberate departures from `docs/plans/mail.md`'s own wording,
  // each because the table this file already agreed to collided with it:
  //
  // - `Shift+U`/`Shift+I` (mark unread/read) cannot exist in this table at
  //   all. `chordOf` in `keys.ts` never records Shift on a single printable
  //   character -- "what is typed is what is matched", so `?` works on every
  //   layout -- which means a live Shift+U keypress and a live U keypress
  //   both resolve to the chord `u`, and a binding declared `shift+u` can
  //   never be reached by an actual key. Bare `u`/`i` are used instead:
  //   still Gmail's own mnemonic, just without a modifier that cannot survive
  //   the trip through this file's own matcher.
  // - `a` for reply-all collides with the global "Everywhere" row that
  //   toggles the assistant open, declared earlier in this table and so
  //   always the one `match` picks. Reply-all is `w` here -- arbitrary, kept
  //   short of a better mnemonic once `a` was gone.
  // - `g t` for Sent collides with Todo's own `g t`, declared above and
  //   `when`-gated to nothing narrower than "the backend has tasks", so it
  //   wins from inside Mail too. Sent is `g u` -- also arbitrary, for the
  //   same reason.
  {
    keys: 'j',
    label: 'Next conversation',
    group: 'Mail',
    when: here('mail'),
    run: () => stepThread(1),
  },
  {
    keys: 'k',
    label: 'Previous conversation',
    group: 'Mail',
    when: here('mail'),
    run: () => stepThread(-1),
  },
  // What every mail client with a list beside the message does with them --
  // but only while the list has the keyboard, so the reading pane still
  // scrolls with them once it is the pane last clicked. See `listOwnsArrows`.
  {
    keys: 'ArrowDown',
    label: 'Next conversation',
    group: 'Mail',
    when: () => here('mail')() && listOwnsArrows(),
    run: () => stepThread(1),
  },
  {
    keys: 'ArrowUp',
    label: 'Previous conversation',
    group: 'Mail',
    when: () => here('mail')() && listOwnsArrows(),
    run: () => stepThread(-1),
  },
  {
    keys: 'shift+ArrowDown',
    label: 'Extend selection down',
    group: 'Mail',
    when: () => here('mail')() && listOwnsArrows() && mailListShowing(),
    run: () => mail.extendChecked(1),
  },
  {
    keys: 'shift+ArrowUp',
    label: 'Extend selection up',
    group: 'Mail',
    when: () => here('mail')() && listOwnsArrows() && mailListShowing(),
    run: () => mail.extendChecked(-1),
  },
  {
    keys: 'Enter',
    label: 'Reply all',
    group: 'Mail',
    // A thread already open and still the one under the cursor: Enter starts
    // an answer to everyone on it, ready to type and send. A button or field
    // of its own still owns the key; only its own row in the list counts as
    // the thread itself, never a different row tabbed to or stepped to.
    when: () =>
      anywhere() &&
      inApp('mail')() &&
      !!mail.openThread &&
      sameThread(mail.selectedThread, mail.openThread.thread.id) &&
      !mail.composing &&
      mail.openThread.messages.length > 0 &&
      (!focusIsControl() || focusedThreadRow() === mail.openThread.thread.id),
    run: () => void mail.reply(mail.openThread!.messages.at(-1)!.id, true),
  },
  {
    keys: 'Enter',
    label: 'Open the conversation',
    group: 'Mail',
    // Enter opens the thread under the cursor -- from the list, or from
    // another thread when a picked selection has stepped the cursor on to a
    // row the reading pane has not switched to yet. Not while a button,
    // link or tab has focus: Enter belongs to that control, and taking it
    // here would re-open the thread instead of pressing Reply or Show images.
    when: () =>
      anywhere() &&
      inApp('mail')() &&
      !!mail.selectedThread &&
      !sameThread(mail.selectedThread, mail.openThread?.thread.id) &&
      (!focusIsControl() || focusedThreadRow() === mail.selectedThread),
    run: () => void mail.openThreadById(mail.selectedThread!),
  },
  {
    keys: 'o',
    label: 'Open the conversation',
    group: 'Mail',
    when: () => here('mail')() && !!mail.selectedThread,
    run: () => void mail.openThreadById(mail.selectedThread!),
  },
  // Ahead of "Back to the list": with threads picked, Escape lets go of
  // them first, and only a second press leaves the thread.
  {
    keys: 'Escape',
    label: 'Clear the selection',
    group: 'Mail',
    when: () => here('mail')() && mail.checked.size > 0,
    run: () => mail.clearChecked(),
  },
  {
    id: 'mail:back',
    keys: 'Escape',
    label: 'Back to the list',
    group: 'Mail',
    when: () => here('mail')() && !!mail.openThread,
    run: () => mail.closeThread(),
  },
  // Gmail's own key for "select this one". `x` is Todo's too, but each is
  // gated to its own app, so the two never meet.
  {
    id: 'mail:select',
    keys: 'x',
    label: 'Select the conversation',
    group: 'Mail',
    when: () => here('mail')() && !!mail.selectedThread,
    run: () => mail.toggleChecked(mail.selectedThread!),
  },
  {
    keys: 'mod+a',
    label: 'Select all conversations',
    group: 'Mail',
    when: () => here('mail')() && mailListShowing(),
    run: () => mail.checkAll(),
  },
  // From here to Mod+U, each acts on every picked thread when there are
  // some, and on the selected one otherwise -- see `mail.targets`.
  {
    id: 'mail:archive',
    keys: 'e',
    label: 'Archive',
    group: 'Mail',
    when: () => here('mail')() && mail.targets.length > 0,
    run: () => void mail.archiveMany(mail.targets),
  },
  // `#` is Gmail's; Delete and Backspace are everybody else's, Backspace
  // being the key a Mac labels "delete". In Trash, where moving mail to
  // Trash would change nothing, the same keys ask to delete it for good.
  // Delete and Backspace only from Mail's own panes: see `inMailPanes`.
  ...(['#', 'Delete', 'Backspace'] as const).flatMap((keys) => {
    const reach = () => here('mail')() && mail.targets.length > 0 && (keys === '#' || inMailPanes())
    return [
      {
        id: 'mail:trash',
        keys,
        label: 'Move to Trash',
        group: 'Mail' as const,
        when: () => reach() && mail.emptiableRole !== 'trash',
        run: () => mail.deleteTargets(),
      },
      {
        id: 'mail:delete-forever',
        keys,
        label: 'Delete forever…',
        group: 'Mail' as const,
        when: () => reach() && mail.emptiableRole === 'trash',
        run: () => mail.deleteTargets(),
      },
    ]
  }),
  {
    id: 'mail:star',
    keys: 's',
    label: 'Star',
    group: 'Mail',
    when: () => here('mail')() && mail.targets.length > 0,
    run: () => void mail.toggleStarMany(mail.targets),
  },
  // `!` (Shift+1): free in this table, the same way `#` (Shift+3, Trash)
  // already is -- `chordOf` in `keys.ts` records the character a layout
  // actually produces for a printable key rather than the modifier, so `!`
  // is matched as its own bare chord, not `shift+1`.
  {
    id: 'mail:priority',
    keys: '!',
    label: 'Add to or remove from Priority',
    group: 'Mail',
    when: () => here('mail')() && mail.targets.length > 0,
    run: () => void togglePriority(mail.targets),
  },
  {
    id: 'mail:mark-unread',
    keys: 'u',
    label: 'Mark unread',
    group: 'Mail',
    when: () => here('mail')() && mail.targets.length > 0,
    run: () => void mail.markUnreadMany(mail.targets),
  },
  {
    id: 'mail:mark-read',
    keys: 'i',
    label: 'Mark read',
    group: 'Mail',
    when: () => here('mail')() && mail.targets.length > 0,
    run: () => void mail.markReadMany(mail.targets),
  },
  {
    id: 'mail:snooze',
    keys: 'h',
    label: 'Snooze…',
    group: 'Mail',
    when: () => here('mail')() && mail.targets.length > 0,
    run: () => (mail.wantsSnooze = mail.targets),
  },
  {
    id: 'mail:label',
    keys: 'l',
    label: 'Label…',
    group: 'Mail',
    when: () => here('mail')() && mail.targets.length > 0,
    run: () => openLabelPicker(),
  },
  {
    id: 'mail:move',
    keys: 'v',
    label: 'Move to…',
    group: 'Mail',
    when: () => here('mail')() && mail.targets.length > 0,
    run: () => moveMenu(),
  },
  // Superhuman's key for it, and free here. Not while typing, like every
  // chord without `whileTyping`: in a reply Mod+U is the editor's underline,
  // which takes the key before this table sees it.
  {
    id: 'mail:unsubscribe',
    keys: 'mod+u',
    label: 'Unsubscribe…',
    group: 'Mail',
    // Not in Sent or Drafts, whose conversations are the person's own words
    // -- as the menus have it.
    when: () =>
      anywhere() &&
      inApp('mail')() &&
      mail.targets.length > 0 &&
      mail.mailbox?.role !== 'sent' &&
      mail.mailbox?.role !== 'drafts',
    run: () => (mail.wantsUnsubscribe = mail.targets),
  },
  {
    id: 'mail:reply',
    keys: 'r',
    label: 'Reply',
    group: 'Mail',
    when: () => here('mail')() && !!mail.openThread,
    run: () => void mail.reply(mail.openThread!.messages.at(-1)!.id, false),
  },
  {
    id: 'mail:reply-all',
    keys: 'w',
    label: 'Reply all',
    group: 'Mail',
    when: () => here('mail')() && !!mail.openThread,
    run: () => void mail.reply(mail.openThread!.messages.at(-1)!.id, true),
  },
  // The desktop clients' own spellings of the two above -- Outlook's,
  // Thunderbird's and Apple Mail's alike.
  {
    keys: 'mod+r',
    label: 'Reply',
    group: 'Mail',
    when: () => here('mail')() && !!mail.openThread,
    run: () => void mail.reply(mail.openThread!.messages.at(-1)!.id, false),
  },
  {
    keys: 'mod+shift+r',
    label: 'Reply all',
    group: 'Mail',
    when: () => here('mail')() && !!mail.openThread,
    run: () => void mail.reply(mail.openThread!.messages.at(-1)!.id, true),
  },
  {
    id: 'mail:forward',
    keys: 'f',
    label: 'Forward',
    group: 'Mail',
    when: () => here('mail')() && !!mail.openThread,
    run: () => void mail.forward(mail.openThread!.messages.at(-1)!.id),
  },
  {
    keys: 'g i',
    label: 'Inbox',
    group: 'Mail',
    when: here('mail'),
    run: () => void selectMailboxByRole('inbox'),
  },
  {
    keys: 'g s',
    label: 'Starred',
    group: 'Mail',
    when: here('mail'),
    run: () => void selectPseudoMailbox('starred'),
  },
  {
    keys: 'g d',
    label: 'Drafts',
    group: 'Mail',
    when: here('mail'),
    run: () => void selectMailboxByRole('drafts'),
  },
  {
    keys: 'g u',
    label: 'Sent',
    group: 'Mail',
    when: here('mail'),
    run: () => void selectMailboxByRole('sent'),
  },
  {
    id: 'mail:only-unread',
    keys: 'g r',
    label: 'Show only unread',
    group: 'Mail',
    // Only where the toggle is on screen to show for it.
    when: () =>
      anywhere() &&
      inApp('mail')() &&
      !!mail.selectedMailbox &&
      !mail.sendsView &&
      !mail.searchQuery.trim(),
    run: () => mail.toggleOnly('unread'),
  },
  // (p) TODO: the split inbox's own two, checked against every other
  // binding above before being added. `Tab` and `Shift+Tab` are free in
  // this table -- nothing else in Mail, or anywhere else, claims them -- and
  // gating them to the inbox with nothing open means they never fight the
  // browser's own Tab-to-next-focusable-element while a dialog (the
  // compose sheet, a picker) is on screen: `anywhere()` is already false
  // whenever `dialogOpen()` is, and the thread list has no text field of
  // its own for a reader to expect to Tab out of. Opening a thread hands
  // Tab back to the browser, since there is a reply box and its own
  // buttons worth tabbing through there.
  {
    keys: 'Tab',
    label: 'Next category',
    group: 'Mail',
    // Finding 1: tabs only ever show for the inbox (`MailView.svelte`'s own
    // `showTabs`), so this must not fire in a mailbox with no tab strip on
    // screen to be stepping -- and must leave Tab to whatever has focus
    // once that focus is a control or a field, `focusIsControl` now covers
    // both.
    when: () =>
      anywhere() &&
      inApp('mail')() &&
      mailboxHasTabs(mail.mailbox) &&
      !mail.openThread &&
      !focusIsControl(),
    run: () => mail.stepCategory(1),
  },
  {
    keys: 'shift+Tab',
    label: 'Previous category',
    group: 'Mail',
    when: () =>
      anywhere() &&
      inApp('mail')() &&
      mailboxHasTabs(mail.mailbox) &&
      !mail.openThread &&
      !focusIsControl(),
    run: () => mail.stepCategory(-1),
  },
  // `y`, the last letter of "summary", as in the Feed: `s` stars in every app,
  // and `z` undoes.
  {
    id: 'mail:summarise',
    keys: 'y',
    label: 'Summarize',
    group: 'Mail',
    when: () => here('mail')() && !!mail.openThread,
    run: () => void mail.summarizeOpenThread(),
  },
  ...pressKeys('mail', ['p'], 'listen', 'Listen or stop'),
  // The three suggested replies beside Reply -- `MailQuickReplies` offers
  // them through `mailwrite` while they are showing. Digits are free here:
  // nothing else in the table is a bare number.
  {
    keys: '1',
    label: 'Use suggested reply 1',
    group: 'Mail',
    when: () => suggestedReplyKey(1),
    run: () => mailwrite.chooseSuggestion(0),
  },
  {
    keys: '2',
    label: 'Use suggested reply 2',
    group: 'Mail',
    when: () => suggestedReplyKey(2),
    run: () => mailwrite.chooseSuggestion(1),
  },
  {
    keys: '3',
    label: 'Use suggested reply 3',
    group: 'Mail',
    when: () => suggestedReplyKey(3),
    run: () => mailwrite.chooseSuggestion(2),
  },

  // ── Feed ────────────────────────────────────────────────────────────
  //
  // One departure from `docs/plans/feed.md`'s table, for the reason Mail's
  // section above gives for `Shift+U`: `chordOf` never records Shift on a
  // printable key, so `Shift+A` is the chord `a` -- already the assistant's,
  // declared earlier and so always the one `match` picks -- and a row spelt
  // `shift+a` could never be reached by a live press. "Mark everything in
  // view read" is `m` here.
  ...listKeys('feed', 'story', (by) => feed.move(by)),
  {
    keys: 'Enter',
    label: 'Open the story',
    group: 'Feed',
    // Not while a button, link or chip has focus: Enter belongs to that
    // control, and taking it here would re-open the story instead of
    // pressing Save or switching the filter.
    when: () => here('feed')() && !!feed.selected && !focusIsControl(),
    run: () => void feed.open(feed.selected!),
  },
  {
    keys: 'o',
    label: 'Open the story',
    group: 'Feed',
    when: here('feed'),
    // With nothing open yet it opens the first, which is what `j` does.
    run: () => void (feed.selected ? feed.open(feed.selected) : feed.move(1)),
  },
  {
    id: 'feed:back',
    keys: 'Escape',
    label: 'Back to the list',
    group: 'Feed',
    when: () => here('feed')() && !!feed.selected,
    run: () => feed.close(),
  },
  {
    id: 'feed:original',
    keys: 'v',
    label: 'Open the original',
    group: 'Feed',
    when: () => here('feed')() && !!feed.selected,
    run: () => void feed.openOriginal(feed.selected!),
  },
  {
    id: 'feed:save',
    keys: 's',
    label: 'Save the story',
    group: 'Feed',
    when: () => here('feed')() && !!feed.selected,
    run: () => void feed.toggleSaved(feed.selected!),
  },
  {
    id: 'feed:unread',
    keys: 'u',
    label: 'Mark unread',
    group: 'Feed',
    when: () => here('feed')() && !!feed.selected,
    run: () => void feed.markRead([feed.selected!], false),
  },
  // `i` as in Mail, and `e`: done with it, as everywhere.
  ...['i', 'e'].map((keys): Row => ({
    id: 'feed:read',
    keys,
    label: 'Mark read',
    group: 'Feed',
    when: () => here('feed')() && !!feed.selected,
    run: () => void feed.markRead([feed.selected!], true),
  })),
  ...pressKeys('feed', ['h'], 'upnext', 'Add to or remove from Up Next'),
  ...pressKeys('feed', ['p'], 'listen', 'Listen or pause'),
  ...pressKeys('feed', ['y'], 'summarise', 'Summarize'),
  // Delete and Backspace only when no button, field or chip has focus --
  // Backspace belongs to a field, and Delete to a checkbox in the sidebar's
  // picking.
  ...DELETE_KEYS.map((keys) => ({
    id: 'feed:delete',
    keys,
    label: 'Delete the story',
    group: 'Feed' as const,
    when: () => here('feed')() && !!feed.selected && (keys === '#' || onOpenThing(feed.selected)),
    run: () => void feed.deleteStories([feed.selected!], { advance: !phone.on }),
  })),
  {
    id: 'feed:mark-read',
    keys: 'm',
    label: 'Mark all shown as read',
    group: 'Feed',
    when: here('feed'),
    run: () => void feed.markAllRead(),
  },
  {
    id: 'feed:library',
    keys: 'l',
    label: 'Add to Library',
    group: 'Feed',
    when: () => here('feed')() && !!feed.selected && app.canShow('library'),
    run: () => void feed.addToLibrary(feed.selected!),
  },
  {
    id: 'feed:refresh',
    keys: 'r',
    label: 'Refresh',
    group: 'Feed',
    when: here('feed'),
    run: () => void feed.refresh(),
  },

  // ── Money ───────────────────────────────────────────────────────────
  //
  // The Feed's shape where the two agree: `j` and `k` through the list,
  // Escape back out of the detail, `r` to ask the network. The arrows step
  // the month, as they step the calendar's week, and `t` comes back to this
  // one, as it comes back to today there.
  ...listKeys(
    'money',
    'transaction',
    (by) => money.move(by),
    () => money.view === 'transactions',
  ),
  {
    id: 'money:tick',
    keys: 'x',
    label: 'Select the transaction',
    group: 'Money',
    when: () => here('money')() && money.view === 'transactions' && !!money.openId,
    run: () => money.toggleSelect(money.openId!),
  },
  {
    id: 'money:tick-all',
    keys: 'mod+a',
    label: 'Select all transactions',
    group: 'Money',
    when: () => here('money')() && money.view === 'transactions',
    run: () => money.selectAll(),
  },
  ...pressKeys('money', ['l'], 'categorise', 'Categorize…'),
  ...pressKeys('money', DELETE_KEYS, 'delete', 'Delete it…', () => money.openId),
  // The ticks first, and only a second press closes the open one: as in Mail.
  {
    id: 'money:untick',
    keys: 'Escape',
    label: 'Clear the selection',
    group: 'Money',
    when: () => here('money')() && money.selected.length > 0,
    run: () => money.clearSelection(),
  },
  {
    id: 'money:back',
    keys: 'Escape',
    label: 'Close the transaction',
    group: 'Money',
    when: () => here('money')() && !!money.openId,
    run: () => money.open(null),
  },
  ...timeKeys('money', monthly, (by) => money.shiftMonth(by), {
    label: 'This month',
    run: () => money.setMonth(thisMonth()),
  }),
  {
    id: 'money:sync',
    keys: 'r',
    label: 'Sync banks',
    group: 'Money',
    when: () => here('money')() && money.links.length > 0,
    run: () => void money.syncNow(),
  },

  // ── Screen time ─────────────────────────────────────────────────────
  //
  // Money's shape: the arrows step the range on the summary (and the day on
  // the timeline) and `t` comes back to today.
  ...timeKeys(
    'screentime',
    stepsInTime,
    stepScreenTime,
    { label: 'Today', run: () => screentime.goToday() },
    () => !atScreenPresent(),
  ),

  // ── Files ───────────────────────────────────────────────────────────
  //
  // With the keyboard in the grid or the list, its own arrows, Shift and
  // Enter come first: see `FilesGrid`. These are the same things from
  // wherever the keyboard is.
  ...listKeys(
    'files',
    'file',
    (by) => filesUi.step?.(by),
    () => filesUi.step !== null,
  ),
  ...['Enter', 'o'].map((keys): Row => ({
    id: 'files:open',
    keys,
    label: 'Open the file',
    group: 'Files',
    when: () => here('files')() && !!files.focused && (keys === 'o' || !focusIsControl()),
    run: () => files.open(files.focused!),
  })),
  {
    id: 'files:favourite',
    keys: 's',
    label: 'Favorite the file',
    group: 'Files',
    when: () => here('files')() && !!files.focused,
    run: () => void files.toggleFavourite(files.focused!),
  },
  {
    id: 'files:move',
    keys: 'v',
    label: 'Move to…',
    group: 'Files',
    when: () => here('files')() && files.selection.length > 0 && files.view !== 'trash',
    run: () => filesUi.pickFolder([...files.selection]),
  },
  ...pressKeys('files', ['p'], 'play', 'Play or pause'),
  {
    id: 'files:select-all',
    keys: 'mod+a',
    label: 'Select all files',
    group: 'Files',
    when: here('files'),
    run: () => files.selectAll(),
  },
  ...DELETE_KEYS.map((keys): Row => ({
    id: 'files:delete',
    keys,
    label: 'Delete',
    group: 'Files',
    when: () =>
      here('files')() && files.selection.length > 0 && (keys === '#' || !focusIsControl()),
    run: () => removeSelection(),
  })),
  {
    id: 'files:back',
    keys: 'Escape',
    label: 'Clear the selection',
    group: 'Files',
    when: () => here('files')() && files.selection.length > 0 && !voice.active,
    run: () => files.clearSelection(),
  },
  ...pressKeys('files', ['b'], 'layout', 'Switch between grid and list'),

  // ── Health ──────────────────────────────────────────────────────────
  ...timeKeys(
    'health',
    () => health.view === 'today' || HEALTH_RANGE_VIEWS.includes(health.view),
    (by) => (health.view === 'nutrition' ? health.stepDay(by) : health.step(by)),
    {
      label: 'Today',
      run: () => (health.view === 'nutrition' ? health.setDate(todayIso()) : health.goToday()),
    },
    () => (health.view === 'nutrition' ? health.date < todayIso() : !health.atPresent),
  ),

  // ── Assistant ───────────────────────────────────────────────────────
  ...rowKeys(
    'assistant',
    'chat',
    () => agent.conversationId,
    (id) => agent.openThread(id),
    () => !agent.busy,
  ),
  // While chats are being picked in the list. None of these is there
  // otherwise: a stray Backspace never costs the chat that is open.
  {
    id: 'assistant:select-all',
    keys: 'mod+a',
    label: 'Select all chats',
    group: 'Assistant',
    when: () => here('assistant')() && agent.selecting,
    run: () => agent.checkAll(),
  },
  ...DELETE_KEYS.map((keys): Row => ({
    id: 'assistant:delete',
    keys,
    label: 'Delete the selected chats',
    group: 'Assistant',
    when: () => here('assistant')() && agent.selecting && offered('delete') !== null,
    run: () => pressOffered('delete'),
  })),
  // Not while the assistant is being talked to: Escape ends that first.
  {
    id: 'assistant:stop-selecting',
    keys: 'Escape',
    label: 'Stop selecting chats',
    group: 'Assistant',
    when: () => here('assistant')() && agent.selecting && !voice.active,
    run: () => agent.stopSelecting(),
  },

  // ── Practice ────────────────────────────────────────────────────────
  //
  // In a session. A card that is turned over takes Space and then a grade,
  // which goes on by itself. One answered in words takes the grade, once the
  // strong answer is showing, and Enter.
  {
    id: 'practice:show',
    keys: 'Space',
    label: 'Show the answer',
    group: 'Practice',
    // Not from a focused button, whose own Space is a press of it.
    when: () => anywhere() && turningCard() && !focusIsControl(),
    run: () => practice.showCardAnswer(),
  },
  ...GRADES.map(({ grade, label }, i): Row => ({
    id: `practice:grade${i + 1}`,
    keys: String(i + 1),
    label: `Grade it “${label}”`,
    group: 'Practice',
    when: () => anywhere() && gradingCard(),
    run: () => {
      if (practice.sessionCard!.flip) void practice.gradeCard(grade)
      else practice.session!.answering.grade = grade
    },
  })),
  // An Undo offered elsewhere keeps the key while it is up: see `app:undo`.
  ...['z', 'mod+z'].map((keys): Row => ({
    id: 'practice:undo',
    keys,
    label: 'Take back the last grade',
    group: 'Practice',
    when: () =>
      anywhere() &&
      inApp('practice')() &&
      practice.place.at === 'session' &&
      !!practice.session?.last &&
      undoable() === null,
    run: () => void practice.undoAnswer(),
  })),
  ...pressKeys('practice', ['p'], 'replay', 'Play the sound again'),
  {
    keys: 'Enter',
    label: 'Next card',
    group: 'Practice',
    // Not from a focused button, whose own Enter is a press of it.
    when: () =>
      anywhere() && gradingCard() && !!practice.session!.answering.grade && !focusIsControl(),
    run: () => void practice.settleCard(),
  },

  // ── Quick actions ───────────────────────────────────────────────────
  //
  // The rows the tray and the app bar's right-click menus offer as well, and
  // the ones that have no shortcut at all. They are here rather than beside
  // each store for the reason the whole table exists: four surfaces read this
  // list -- the keyboard, the tray, the app bar and the palette -- and an
  // action declared anywhere else reaches at most one of them.
  //
  // `tray` is for the few worth doing from outside the window: starting
  // something, the timer, the lock. `quick` is an app's own menu only --
  // refreshing the Feed is worth a right-click on the Feed and not a line in
  // the menu bar. A tray row needs an `id`, because the shell sends a
  // description across to Rust and gets an id back; everything else stays on
  // this side. `group` is what decides where it sits in the menu, so the
  // menu's shape is this table's reading order.
  {
    id: 'journal:new-entry',
    label: 'New journal entry',
    group: 'Journal',
    keywords: ['write', 'today', 'note'],
    icon: 'pencil',
    tray: true,
    // A vault with no journal in it has nowhere to put an entry.
    when: () => app.screen === 'main' && app.journals.length > 0,
    run: async () => {
      if (await app.goTo('journal')) await app.newEntry()
    },
  },
  {
    id: 'todo:add',
    label: 'Add a task',
    group: 'Tasks',
    keywords: ['todo', 'capture'],
    icon: 'plus',
    tray: true,
    // A backend that holds journals only has no task domain, so the action is
    // not hidden behind a disabled item -- it is not there.
    when: () => app.screen === 'main' && app.canShow('todo'),
    run: async () => {
      if (await app.goTo('todo')) todo.focusCapture()
    },
  },
  {
    id: 'calendar:book-now',
    // "New event", not "Set an hour aside": it goes to the default calendar,
    // which may be an account's, where it is a meeting rather than an hour.
    label: 'New event',
    group: 'Calendar',
    keywords: ['book', 'time', 'schedule', 'event', 'meeting', 'hour'],
    icon: 'calendar',
    tray: true,
    when: () => app.screen === 'main' && app.canShow('calendar'),
    run: async () => {
      if (await app.goTo('calendar')) await calendar.bookNow()
    },
  },
  {
    id: 'calendar:timer',
    // One row that is also a state, rather than two that are sometimes greyed
    // out. A tray is where you glance to find out whether you left the timer
    // running, so the tick has to be readable without opening anything
    // further -- and the elapsed figure is deliberately *not* in the label,
    // because a menu you have to open is not a clock and putting it there
    // would rebuild the menu once a second.
    label: 'Track time',
    group: 'Calendar',
    keywords: ['timer', 'stopwatch', 'stop'],
    icon: 'clock',
    tray: true,
    checked: () => calendar.timer !== null,
    // Starting or stopping a timer is a thing you do on your way past.
    raise: false,
    when: () => app.screen === 'main' && app.canShow('calendar'),
    run: () => (calendar.timer ? calendar.stopTimer() : calendar.startTimer({ type: 'adhoc' })),
  },
  {
    id: 'overview:page',
    // The Overview used to offer four rows here, one per pane. There are no
    // panes: it is one page of whatever somebody put on it, so it is one row
    // -- in the palette only. In the tray it was a way to open the window,
    // which "Open" already is, and in the app bar's menu it sat under "Open
    // Overview" saying the same thing twice.
    label: 'Open Home',
    group: 'Home',
    keywords: ['now', 'day', 'week', 'balance', 'dashboard', 'chart', 'progress'],
    icon: 'compass',
    when: () => app.screen === 'main' && app.canShow('overview'),
    run: () => void app.goTo('overview'),
  },
  {
    id: 'overview:log',
    label: 'Log a habit',
    group: 'Home',
    keywords: ['tracker', 'habit', 'dose', 'tick'],
    icon: 'pencil',
    tray: true,
    when: () => app.screen === 'main' && app.canShow('overview'),
    run: async () => {
      // Straight to the page, and the field opens itself. A quick action from
      // the menu bar has no component to reach for, which is the same problem
      // `focusCapture` solves for the todo app's line.
      if (await app.goTo('overview')) overview.wantsLog = 'habit'
    },
  },
  {
    id: 'overview:arrange',
    label: 'Arrange the cards on Home',
    group: 'Home',
    keywords: ['widget', 'dashboard', 'layout', 'customise', 'customize'],
    icon: 'grip',
    when: () => app.screen === 'main' && app.canShow('overview'),
    run: async () => {
      if (await app.goTo('overview')) overview.editing = true
    },
  },
  {
    id: 'todo:goals',
    label: 'Goals',
    group: 'Tasks',
    keywords: ['goal', 'aim', 'intention', 'purpose', 'area', 'role'],
    icon: 'target',
    quick: true,
    when: () => app.screen === 'main' && app.supportsOverview && app.canShow('todo'),
    run: async () => {
      if (await app.goTo('todo')) await todo.setScope({ kind: 'goals' })
    },
  },
  {
    // Palette-only: the todo app's menu already offers the pane, and one more
    // row for the thing that pane opens with would be two ways to say the
    // same thing.
    label: 'Add a goal',
    group: 'Tasks',
    keywords: ['new goal', 'aim'],
    icon: 'plus',
    when: () => app.screen === 'main' && app.supportsOverview && app.canShow('todo'),
    run: () => void newGoal(),
  },
  {
    id: 'library:add',
    // The action a tray is for: something was recommended to you while you
    // were doing something else, and it needs to land somewhere before you
    // forget it.
    label: 'Add to Library',
    group: 'Library',
    keywords: [
      'shelf',
      'book',
      'film',
      'movie',
      'tv',
      'read',
      'watch',
      'place',
      'contact',
      'people',
    ],
    icon: 'plus',
    tray: true,
    when: () => app.screen === 'main' && app.canShow('library'),
    run: async () => {
      if (await app.goTo('library')) library.focusCapture()
    },
  },
  {
    id: 'mail:compose',
    label: 'New message',
    group: 'Mail',
    keywords: ['email', 'new', 'write'],
    icon: 'plus',
    tray: true,
    when: () => app.screen === 'main' && app.canShow('mail'),
    run: async () => {
      if (await app.goTo('mail')) await mail.compose()
    },
  },
  {
    id: 'feed:add',
    label: 'Follow a source',
    group: 'Feed',
    keywords: ['feed', 'add', 'follow', 'rss', 'subscribe', 'newsletter', 'hacker news', 'site'],
    icon: 'plus',
    quick: true,
    when: () => app.screen === 'main' && app.canShow('feed'),
    run: async () => {
      if (await app.goTo('feed')) feed.openAdd()
    },
  },
  {
    id: 'feed:refresh',
    label: 'Refresh sources',
    group: 'Feed',
    keywords: ['feeds', 'fetch', 'update', 'news', 'check', 'rss'],
    icon: 'refresh',
    quick: true,
    // Asking the network is a thing you do on your way past; the window has
    // nothing to show for it until you look.
    raise: false,
    when: () => app.screen === 'main' && app.canShow('feed'),
    run: () => void feed.refresh(),
  },
  {
    id: 'money:sync',
    label: 'Sync banks',
    group: 'Money',
    keywords: ['bank', 'transactions', 'plaid', 'update', 'refresh', 'money'],
    icon: 'refresh',
    quick: true,
    // The Feed's refresh, for the same reason: nothing to look at until you
    // choose to.
    raise: false,
    when: () => app.screen === 'main' && app.canShow('money'),
    run: () => void money.syncNow(),
  },
  {
    // Palette-only: it opens a page in the browser, which is a thing to
    // choose with the window in front, not from a menu bar in passing.
    label: 'Connect a bank',
    group: 'Money',
    keywords: ['link', 'plaid', 'account', 'bank', 'money'],
    icon: 'landmark',
    when: () => app.screen === 'main' && app.canShow('money'),
    run: async () => {
      if (!(await app.goTo('money'))) return
      money.setView('accounts')
      await money.connectBank()
    },
  },
  {
    id: 'screentime:today',
    label: 'Today’s screen time',
    group: 'Screen time',
    keywords: ['usage', 'apps', 'sites', 'how long', 'today', 'screen time'],
    icon: 'hourglass',
    quick: true,
    when: () => app.screen === 'main' && app.canShow('screentime'),
    run: async () => {
      if (!(await app.goTo('screentime'))) return
      screentime.setView('summary')
      screentime.setRange('day')
      screentime.goToday()
    },
  },
  {
    id: 'files:photos',
    label: 'Photos',
    group: 'Files',
    keywords: ['pictures', 'images', 'camera', 'timeline', 'albums', 'files'],
    icon: 'image',
    quick: true,
    when: () => app.screen === 'main' && app.canShow('files'),
    run: async () => {
      if (!(await app.goTo('files'))) return
      files.setView('photos')
    },
  },
  {
    id: 'files:add',
    label: 'Add files',
    group: 'Files',
    keywords: ['upload', 'import', 'save', 'picture', 'document', 'files'],
    icon: 'upload',
    quick: true,
    when: () => app.screen === 'main' && app.canShow('files'),
    run: async () => {
      if (!(await app.goTo('files'))) return
      files.create()
    },
  },
  {
    id: 'health:today',
    label: 'Today’s health',
    group: 'Health',
    keywords: ['steps', 'sleep', 'heart', 'medication', 'doses', 'glucose', 'today', 'health'],
    icon: 'heart-pulse',
    quick: true,
    when: () => app.screen === 'main' && app.canShow('health'),
    run: async () => {
      if (!(await app.goTo('health'))) return
      health.setView('today')
      health.goToday()
    },
  },
  {
    id: 'practice:start',
    label: 'Start a practice session',
    group: 'Practice',
    keywords: ['cards', 'quiz', 'review', 'learn', 'practice'],
    icon: 'flashcards',
    quick: true,
    when: () => app.screen === 'main' && app.canShow('practice'),
    run: async () => {
      if (await app.goTo('practice')) await practice.startSession(null)
    },
  },
  {
    id: 'assistant:runs',
    label: 'Background work',
    group: 'Assistant',
    keywords: ['assistant', 'what jatayu did', 'runs', 'log', 'routine', 'brief', 'report'],
    icon: 'inbox',
    quick: true,
    when: () => app.screen === 'main' && app.supportsAssistant,
    // Activity's tab rather than the app: the app is the conversation.
    run: () => assistant.setPane('runs'),
  },
  // The three ways in from anywhere in the window. Palette only (no `quick`,
  // no `tray`): they are for the person who has the bar open already.
  {
    id: 'assistant:new-conversation',
    label: 'New chat',
    group: 'Assistant',
    keywords: ['chat', 'new chat', 'start', 'ask', 'assistant'],
    icon: 'wing',
    when: () => app.screen === 'main' && !pinned && agent.supported,
    run: async () => {
      // In its own app the thread is the page; elsewhere it is the rail.
      if (app.section !== 'assistant' && !agent.open) await agent.toggle()
      await agent.startThread()
    },
  },
  {
    id: 'assistant:select-chats',
    label: 'Delete chats…',
    group: 'Assistant',
    keywords: ['chat', 'clear', 'history', 'select', 'remove', 'clean up', 'bulk'],
    icon: 'trash',
    when: () => app.screen === 'main' && !pinned && agent.supported && app.canShow('assistant'),
    // To the list, with its rows ready to be picked: which ones is the person's
    // to say.
    run: async () => {
      if (!(await app.goTo('assistant'))) return
      // A phone's page opens on a chat as it appears; the list is wanted here.
      await tick()
      if (phone.on) details.close('assistant')
      else if (sidebar.folded('assistant')) sidebar.toggle('assistant')
      agent.startSelecting()
    },
  },
  {
    id: 'assistant:talk',
    label: 'Talk to Jatayu',
    group: 'Assistant',
    keywords: ['voice', 'speak', 'say', 'dictate', 'listen', 'chat'],
    icon: 'wing',
    // Only where there is a microphone to hold: not a browser on web access.
    when: () => app.screen === 'main' && !pinned && agent.supported && voice.available,
    run: () => void voice.start(),
  },
  {
    id: 'assistant:ask-about-this',
    label: 'Ask about this',
    group: 'Assistant',
    keywords: ['assistant', 'what am i looking at', 'explain', 'help with', 'chat'],
    icon: 'wing',
    // Not in the Assistant's own app, where there is nothing else on screen
    // to ask about. The rail sends what is showing with the next message.
    when: () =>
      app.screen === 'main' &&
      !pinned &&
      agent.supported &&
      app.section !== 'assistant' &&
      panels.settings === null,
    run: async () => {
      if (!agent.open) await agent.toggle()
      agent.focusComposer()
    },
  },
  {
    id: 'assistant:new-routine',
    label: 'New routine',
    group: 'Assistant',
    keywords: ['schedule', 'standing', 'every day', 'automate'],
    icon: 'clock',
    quick: true,
    when: () => app.screen === 'main' && app.supportsRoutines,
    run: () => void assistant.draft(),
  },
  {
    label: 'What Jatayu remembers',
    group: 'Assistant',
    keywords: ['memory', 'facts', 'forget'],
    icon: 'sparkle',
    when: () => app.screen === 'main' && app.supportsAssistant,
    run: () => assistant.setPane('memory'),
  },
  {
    id: 'notes:new',
    label: 'New note',
    group: 'Notes',
    keywords: ['write', 'jot', 'memo', 'draft'],
    icon: 'pencil',
    tray: true,
    when: () => app.screen === 'main' && app.canShow('notes'),
    run: async () => {
      if (await app.goTo('notes')) await notes.create()
    },
  },
  {
    label: 'Search notes',
    group: 'Notes',
    keywords: ['find', 'note'],
    icon: 'search',
    when: () => app.screen === 'main' && app.canShow('notes'),
    run: async () => {
      if (await app.goTo('notes')) focusSearch()
    },
  },
  {
    id: 'vault:lock-all',
    label: 'Lock the vault everywhere',
    group: 'Vault',
    keywords: ['sign out', 'seal', 'forget', 'key', 'everywhere', 'all'],
    icon: 'lock',
    tray: true,
    // The one action in the tray about *not* coming back to the window.
    raise: false,
    // The heavier of the two, and worth spelling out where it is offered:
    // this drops the key. Every other window looking at this vault goes to
    // its lock screen, and the assistant stops until somebody types the
    // password again. What the app bar's Lock does too.
    when: () => app.screen === 'main' && app.status?.encrypted === true,
    run: () => void app.lock({ byHand: true }),
  },

  // ── Palette only ────────────────────────────────────────────────────
  //
  // Worth doing and not worth a key. There are more things than there are
  // comfortable chords, and a palette is where the rest live -- which is also
  // what stops the shortcut table growing a second tier of unmemorable
  // three-key sequences.
  {
    label: 'Refresh subscribed calendars',
    group: 'Calendar',
    keywords: ['sync', 'feed', 'ics'],
    when: () => app.screen === 'main' && app.canShow('calendar'),
    run: () => calendar.syncAll(),
  },
  {
    label: 'Lock this app with Face ID or a passcode',
    group: 'Vault',
    keywords: ['face id', 'touch id', 'fingerprint', 'biometrics', 'passcode', 'cover', 'privacy'],
    icon: 'lock',
    when: () => app.screen === 'main' && mobileShell,
    run: () => panels.openSettings('vault'),
  },
  {
    label: 'Export your data',
    group: 'Vault',
    keywords: ['export', 'download', 'markdown', 'csv', 'backup', 'leave', 'zip'],
    icon: 'upload',
    when: () => app.screen === 'main',
    run: () => panels.openSettings('data'),
  },
  {
    label: 'Import from a file',
    group: 'Vault',
    keywords: ['import', 'restore', 'markdown', 'csv', 'zip', 'read in'],
    icon: 'upload',
    when: () => app.screen === 'main',
    run: () => panels.openSettings('data'),
  },
  {
    label: 'Use a vault on another computer',
    group: 'Vault',
    keywords: ['remote', 'server', 'connect', 'pair'],
    icon: 'monitor',
    // Only where Devices has the way in: not in a browser.
    when: () => app.screen === 'main' && !app.remote && (!servesNothing() || app.vaultOnThisPhone),
    run: () => panels.openSettings('devices', null, 'Use Jatayu from another computer'),
  },
  {
    label: 'Stop using the other computer',
    group: 'Vault',
    keywords: ['disconnect', 'local', 'remote'],
    icon: 'monitor',
    // The main window's to do, as every way into and out of a vault is.
    when: () => app.screen === 'main' && !pinned && !!app.remote,
    run: () => app.disconnectRemote(),
  },
  // A row for each page of Settings, found by the name of anything on it:
  // "quiet hours" offers Notifications, and opens it at them. Read from the
  // same map as the pages, so a page added there is offered here.
  ...SETTINGS_PAGES.filter((page) => !page.elsewhere).map((page): Row => ({
    label: `Settings: ${page.label}`,
    group: 'Everywhere',
    keywords: SETTINGS_ENTRIES.filter((e) => e.tab === page.id).flatMap((e) => [
      e.label.toLowerCase(),
      ...(e.words ?? '').split(' '),
    ]),
    icon: 'settings',
    when: () => app.screen === 'main' && settingsTabShown(page.id),
    run: (typed) => {
      const found = typed ? settingOn(page.id, typed, settingsEntryShown) : undefined
      panels.openSettings(page.id, found?.part ?? null, found?.at ?? null)
    },
  })),
]

/**
 * What "the next thing" means in the app that is open.
 *
 * On a page with a + of its own it is that: a rule in Money's Rules, a
 * condition in Health's Conditions, and not the app's usual transaction or
 * reading, which would leave the page to make something else. One that is off
 * just now is not passed over for the usual one either. A + that asks which
 * of several is left to the app, which has a usual one.
 *
 * Reads `apps.ts`'s own `create` per app rather than a table kept here: that
 * used to be an `if`/`else` chain with the journal on the end of it, so a
 * new app that forgot to add a clause did not fail to compile, it silently
 * opened a fresh journal entry instead -- the one answer that is right
 * nowhere else.
 */
function create() {
  const here = offeredNew()
  if (here && !here.menu) {
    if (!here.disabled) void here.run?.()
    return
  }
  void APPS[app.section].create({
    app,
    notes,
    todo,
    calendar,
    library,
    mail,
    feed,
    money,
    screentime,
    files,
    health,
    practice,
    overview,
    assistant,
    agent,
    focusNewGoal,
  })
}

/**
 * "The next thing" in the todo app's goals pane is a goal.
 *
 * The composer belongs to that pane and there is one per area, so this goes
 * there and puts the caret in the first of them. Reaching it by selector is
 * what this file already does for the search field. One goal's own pane
 * marks its new-project line the same way, so Ctrl/Cmd N there adds a
 * project under the goal.
 */
async function newGoal() {
  if (!(await app.goTo('todo'))) return
  await todo.setScope({ kind: 'goals' })
  focusNewGoal()
}

function focusNewGoal() {
  setTimeout(() => document.querySelector<HTMLInputElement>('[data-newgoal]')?.focus(), 0)
}

function removeSelectedBlock() {
  const selection = calendar.selection
  if (selection?.kind === 'block') void calendar.removeBlock(selection.id)
}

/** `g i`/`g d`/`g u`: the "All accounts" row for this role when there is one
 *  and Mail is not narrowed to one account -- every inbox, not whichever
 *  account's happens to load first -- else the first mailbox of this role
 *  in the currently loaded set. */
function selectMailboxByRole(role: 'inbox' | 'drafts' | 'sent') {
  const unified =
    mail.selectedAccount === null
      ? mail.unifiedMailboxes.find((m) => m.id === unifiedMailboxId(role))
      : undefined
  const box = unified ?? mail.mailboxes.find((m) => m.role === role)
  if (box) void mail.selectMailbox(box.id)
}

/** `g s`: the pseudo-mailbox by name -- see `mock-mail.ts`'s own note on
 *  why "Starred" is not a real IMAP mailbox yet. */
/** By `Mailbox.pseudo`, not by name -- a real folder called "Starred" is a
 *  folder, not the view this shortcut means. */
function selectPseudoMailbox(pseudo: 'starred' | 'snoozed') {
  const box = mail.mailboxes.find((m) => m.pseudo === pseudo)
  if (box) void mail.selectMailbox(box.id)
}

/**
 * `l`: open the label picker (`MailLabelPicker.svelte`), the same way `h`
 * opens the snooze one -- a store field a component with no keyboard
 * handler of its own can still react to. Replaces the `window.prompt` this
 * app used to fall back to; see that component's own doc for why it is
 * still a text field rather than a list of existing labels.
 */
function openLabelPicker() {
  const ids = mail.targets
  if (ids.length > 0) mail.wantsLabel = ids
}

/**
 * `v`: move to another mailbox, offered as a menu -- but with no row to
 * click, since this is the keyboard's own path to it. `menu.showAt` opens
 * one at a fixed point with no event behind it at all, which is the proper
 * picker in place of the synthetic `MouseEvent` this app used to build just
 * to give `menu.show` something to read a position out of.
 */
function moveMenu() {
  const ids = mail.targets
  const id = ids[0]
  if (!id) return
  const accountId =
    mail.threads.find((t) => t.id === id)?.accountId ?? mail.openThread?.thread.accountId
  const boxes = mail.mailboxes.filter((m) => m.accountId === accountId && m.role !== 'other')
  const items = boxes.map((box) => ({
    label: mailboxDisplayName(box),
    run: () => void mail.moveManyTo(ids, box.id),
  }))
  menu.showAt(window.innerWidth / 2, window.innerHeight / 2, items)
}

/** Where the pointer last went down -- see `Shortcuts.pointerDown`. */
let pressedIn: Element | null = null

/**
 * Is the keyboard in the part of the window `selector` names?
 *
 * Where focus is, when it is anywhere. Focus on nothing at all is the usual
 * state just after a row has gone (trashed, archived) or after a click on
 * plain text, and there the place the pointer last went down decides. Pressed
 * somewhere no longer on screen -- the row just trashed -- or nowhere yet
 * counts as in it.
 */
function keyboardIn(selector: string): boolean {
  const el = document.activeElement
  if (el && el !== document.body) return el.closest(selector) !== null
  return !pressedIn?.isConnected || pressedIn.closest(selector) !== null
}

/**
 * Do the arrow keys belong to the list right now?
 *
 * Whichever pane has the keyboard has them, as in any mail client with a
 * list beside the message: the list column, and they move through its rows;
 * the reading pane, and it scrolls with them.
 */
function listOwnsArrows(): boolean {
  return keyboardIn('[data-key-list]')
}

/**
 * Is the keyboard in Mail's own panes -- its sidebar, the list, the reading
 * pane? What Delete and Backspace ask before they trash anything: both are
 * pressed by reflex, as a correction a moment after a field let go of the
 * caret, and that must not reach the open thread from the assistant's rail
 * or a button somewhere else in the window.
 */
function inMailPanes(): boolean {
  return keyboardIn('[data-mail-pane]')
}

/**
 * `j`/`k` and the arrows: move through the list, taking the keyboard focus
 * along when it was on a row. Left behind, it would be on the row just
 * left, and Enter or Space pressed next would open that one again.
 */
function stepThread(step: 1 | -1) {
  const onRow = document.activeElement?.closest('[data-thread]') != null
  void mail.moveSelection(step)
  if (!onRow) return
  // Once the list has drawn the row -- it scrolls to the selection itself.
  requestAnimationFrame(() => {
    const id = mail.selectedThread
    if (!id) return
    document
      .querySelector<HTMLElement>(`[data-thread="${CSS.escape(id)}"]`)
      ?.focus({ preventScroll: true })
  })
}

/** Is a thread list on screen for Mod+A to select from -- a mailbox's, its
 *  follow-ups at the top included, or a search's -- rather than the
 *  Scheduled list, which has no threads. */
function mailListShowing(): boolean {
  return !mail.sendsView && mail.shownThreads.length > 0
}

/** Is suggested reply `n` (1-3) offered right now, with nothing else the
 *  digit could mean -- see `mailwrite.svelte.ts`'s `offerSuggestions`. The
 *  open conversation's own row may have the focus, as it does after the click
 *  that opened it. */
function suggestedReplyKey(n: number): boolean {
  return (
    anywhere() &&
    inApp('mail')() &&
    !!mail.openThread &&
    !mail.composing &&
    mailwrite.suggestionCount >= n &&
    (!focusIsControl() || focusedThreadRow() === mail.openThread.thread.id)
  )
}

/**
 * `!`: flip priority on or off -- on for all of `ids` unless every one is
 * already priority, the way Star treats a mixed selection. Reads whichever
 * of `mail.threads`/`mail.searchResults`/the open thread's own copy
 * actually has each row -- the selected thread is not always in the first
 * of those, the same reason `mail.toggleStar` falls back the same way.
 */
function togglePriority(ids: string[]) {
  const isPriority = (id: string) =>
    (
      mail.threads.find((t) => t.id === id) ??
      mail.searchResults.find((t) => t.id === id) ??
      (mail.openThread?.thread.id === id ? mail.openThread.thread : undefined)
    )?.category === 'priority'
  void mail.setPriorityMany(ids, !ids.every(isPriority))
}

/**
 * The dispatcher: one window handler, and the half-finished sequence.
 *
 * The pending chords are `$state` so the window can show what has been
 * pressed -- `g …` in the corner -- which is the difference between a
 * sequence that feels deliberate and one that feels like the keyboard
 * stopped responding for a second.
 */
class Shortcuts {
  /** The chords pressed so far, when a sequence is half done. */
  pending = $state<string[]>([])
  #timer: ReturnType<typeof setTimeout> | null = null

  /** Note where the pointer went down, for the arrow keys to read -- see
   *  `listOwnsArrows`. Called by the window's own `pointerdown`. */
  pointerDown(target: EventTarget | null) {
    pressedIn = target instanceof Element ? target : null
  }

  /** Handle a key press. Returns true if a shortcut took it. */
  press(event: KeyboardEvent): boolean {
    // Something nearer the key has already dealt with it. The assistant's
    // resize handle answers the arrow keys, and without this the same
    // ArrowLeft both narrowed the rail and paged the calendar behind it.
    if (event.defaultPrevented) return false
    const chord = chordOf(event)
    if (chord === null) return false

    // Escape always abandons a half-finished sequence first, and is then
    // matched on its own. It is never part of a sequence and never
    // swallowed on a miss: what it usually closes is whatever is open, and
    // that is the business of the thing that is open.
    if (chord === 'Escape') this.#clear()

    const typing = isTyping(event.target)
    const pressed = chord === 'Escape' ? [chord] : [...this.pending, chord]
    // One pass over the table, and -- see `oneSweep` -- one answer to the
    // dialog question for the whole of it. `run` is deliberately outside:
    // what it opens must be visible to the next press, not to this one.
    // Ctrl+Shift+K with nothing bound to it as typed is Ctrl+K: see
    // `withoutShift`.
    const { hit, pending } = oneSweep(() => {
      const found = match(ACTIONS, pressed, typing)
      const loose = found.hit || found.pending ? null : withoutShift(chord)
      return loose ? match(ACTIONS, [...pressed.slice(0, -1), loose], typing) : found
    })

    if (hit) {
      this.#clear()
      event.preventDefault()
      timeToPaint(hit)
      hit.run()
      return true
    }

    if (pending) {
      this.pending = pressed
      // Swallowed, because the `g` of `g j` must not also reach the page.
      event.preventDefault()
      this.#arm()
      return true
    }

    // Not a shortcut. If a sequence was in progress it is abandoned here,
    // and the key is *not* re-interpreted on its own: pressing `g` and then
    // `q` should do nothing, rather than doing whatever `q` does.
    if (this.pending.length > 0) {
      this.#clear()
      event.preventDefault()
      return true
    }
    return false
  }

  #arm() {
    if (this.#timer) clearTimeout(this.#timer)
    this.#timer = setTimeout(() => {
      this.#timer = null
      this.pending = []
    }, SEQUENCE_MS)
  }

  #clear() {
    if (this.#timer) clearTimeout(this.#timer)
    this.#timer = null
    if (this.pending.length > 0) this.pending = []
  }
}

export const shortcuts = new Shortcuts()

/**
 * Every action that applies right now, in the order the table declares them.
 *
 * What the palette draws. `panels.listing` is raised for the duration for the
 * same reason the help sheet raises it -- the palette is a dialog, and without
 * this every `when` that asks "is a dialog open" would answer yes and the
 * palette would offer nothing at all.
 */
export function applicableActions(): Binding[] {
  panels.listing = true
  try {
    return distinct(ACTIONS.filter((a) => !a.when || a.when()))
  } finally {
    panels.listing = false
  }
}

/**
 * One row per thing somebody can do, in declaration order.
 *
 * Two chords for one action -- `c` and Ctrl+N, `/` and Ctrl+F -- are one
 * offer, not two, and the first declared is the one that carries it. Both
 * surfaces that *list* the table have to agree about that, and until this was
 * shared only the help sheet did it: the palette drew each pair twice under
 * one key, which Svelte refuses outright.
 */
function distinct(bindings: Binding[]): Binding[] {
  const seen = new Set<string>()
  return bindings.filter((b) => {
    const key = `${b.group}\u0000${b.label}`
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

/**
 * The bindings that apply right now, grouped, for the help sheet.
 *
 * `panels.listing` is raised for the duration, so the sheet does not
 * disqualify the very shortcuts it exists to list -- see the field's own
 * comment. It is lowered in a `finally`, because a `when` closure reads the
 * apps' stores and a throw from any of them would otherwise leave the window
 * believing no dialog is open.
 */
export function applicableBindings(): { group: string; items: Binding[] }[] {
  panels.listing = true
  try {
    return group(ACTIONS.filter((a) => a.keys !== undefined))
  } finally {
    panels.listing = false
  }
}

/**
 * The applicable bindings, under their headings, in [`GROUPS`] order.
 *
 * A heading nothing applies to is left out rather than drawn empty: on a
 * vault whose backend holds journals and nothing else, most of them are.
 */
function group(bindings: Binding[]): { group: string; items: Binding[] }[] {
  const items = new Map<string, Binding[]>()
  for (const binding of distinct(bindings.filter((b) => !b.when || b.when()))) {
    const under = items.get(binding.group)
    if (under) under.push(binding)
    else items.set(binding.group, [binding])
  }
  return GROUPS.filter((g) => items.has(g)).map((g) => ({ group: g, items: items.get(g)! }))
}

/**
 * The keys an action is declared with, by its id, for a button's tooltip --
 * so a hint is read from the table and never typed beside the button, where
 * it goes stale the first time a key is rebound. `undefined` for an action
 * with no id or no keys. Doesn't ask `when`: a tooltip is for a button that
 * is already on screen.
 */
export function hintFor(id: string): string | undefined {
  return (
    ACTIONS.find((a) => a.id === id && a.keys !== undefined)?.keys ??
    EDITOR_KEYS.find((k) => k.id === id)?.keys[0] ??
    SCREEN_KEYS[id]
  )
}
provideKeys(hintFor)

/** Every spelling of one action, for the row the sheet draws. */
export function spellings(binding: Binding): string[] {
  panels.listing = true
  try {
    return ACTIONS.filter(
      (b) =>
        b.keys !== undefined &&
        b.group === binding.group &&
        b.label === binding.label &&
        (!b.when || b.when()),
    ).map((b) => b.keys!)
  } finally {
    panels.listing = false
  }
}

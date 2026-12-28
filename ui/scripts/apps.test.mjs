// The regression net for Phase 3 of docs/plans/architecture-refactor.md:
// pulling the per-app facts scattered across `state.svelte.ts`,
// `AppBar.svelte`, `App.svelte` and `shortcuts.svelte.ts` into one registry,
// `lib/apps.ts`.
//
// Everything below is a literal, by-hand transcription of what those files
// said *before* the registry existed -- the tray menu each app offers, the
// keyboard table's ids/keys/labels/groups in order, and the app bar's own
// order, labels, icons and accents. The whole point of a registry is that a
// later change to any of those is a one-line edit in `apps.ts`; this file is
// what notices if that edit changed something nobody meant to touch.
//
// `tray.entriesFor` reads live state through `when()`, so the state a vault
// with every domain switched on would have is built by hand here rather than
// through a real unlock -- the same reason `actions.test.mjs` beside this
// file stubs a document instead of mounting one.

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: true,
  localStorage: true,
  matchMedia: true,
  document: true,
  navigator: true,
  location: true,
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [shortcutsModule, stateModule, trayModule, appsModule],
  close,
} = await load(
  [
    '/src/lib/shell/shortcuts.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/shell/tray.svelte.ts',
    '/src/lib/apps.ts',
  ],
  { svelte: true },
)
const { ACTIONS, GROUPS } = shortcutsModule
const { app } = stateModule
const { tray } = trayModule
const { APPS, APP_ORDER, BAR_ORDER, hasSidebar } = appsModule

// A vault with every domain on, so every app's tray row and "Go to" binding
// is offered -- the state `canShow` needs to say yes to everything.
const FULL_CAPABILITIES = {
  blobs: true,
  transactional: true,
  humanReadable: true,
  tasks: true,
  calendars: true,
  library: true,
  trackers: true,
  purpose: true,
  notes: true,
  routines: true,
  proposals: true,
  agent: true,
  accounts: true,
  mail: true,
  news: true,
  money: true,
  screentime: true,
  files: true,
  health: true,
  practice: true,
}
const FULL_STATUS = {
  name: 'Test',
  backend: 'sqlite',
  unlocked: true,
  encrypted: true,
  autoLockSeconds: 0,
  forgetKeySeconds: 0,
  path: '/tmp/x',
  writable: true,
  capabilities: FULL_CAPABILITIES,
}

app.screen = 'main'
app.journals = [{ id: 'j1', name: 'Journal', color: null }]
app.status = FULL_STATUS

// ── the app registry itself ─────────────────────────────────────────

assert.deepEqual(
  APP_ORDER,
  [
    'overview',
    'notes',
    'todo',
    'calendar',
    'library',
    'mail',
    'feed',
    'money',
    'screentime',
    'files',
    'health',
    'practice',
    'assistant',
    'journal',
  ],
  'APP_ORDER must match the order app.nextSection has always cycled in',
)

const EXPECTED_APPS = {
  overview: { label: 'Home', icon: 'compass' },
  notes: { label: 'Notes', icon: 'pencil' },
  todo: { label: 'Tasks', icon: 'check' },
  calendar: { label: 'Calendar', icon: 'calendar' },
  library: { label: 'Library', icon: 'book' },
  mail: { label: 'Mail', icon: 'mail' },
  feed: { label: 'Feed', icon: 'rss' },
  money: { label: 'Money', icon: 'wallet' },
  screentime: { label: 'Screen time', icon: 'hourglass' },
  files: { label: 'Files', icon: 'folder' },
  health: { label: 'Health', icon: 'heart-pulse' },
  practice: { label: 'Practice', icon: 'flashcards' },
  assistant: { label: 'Assistant', icon: 'wing' },
  journal: { label: 'Journal', icon: 'quote' },
}
for (const [section, want] of Object.entries(EXPECTED_APPS)) {
  const got = APPS[section]
  assert.equal(got.label, want.label, `${section}'s label changed`)
  assert.equal(got.icon, want.icon, `${section}'s icon changed`)
}

// The accent: `journal`, `todo`, `library`, `feed`, `money`, `screentime`,
// `files`, `health` and `practice` read a live colour -- the Feed's, Money's,
// Screen time's, Files', Health's and Practice's fixed ones of their own, so
// the window is not the vault's orange there; every other app is the vault's
// own accent regardless of what it is handed.
const accentDeps = {
  app: { accent: 'J' },
  todo: { accent: 'T' },
  library: { accent: 'L' },
  feed: { accent: 'F' },
  money: { accent: 'M' },
  screentime: { accent: 'S' },
  files: { accent: 'Fi' },
  health: { accent: 'H' },
  practice: { accent: 'P' },
}
const EXPECTED_ACCENTS = {
  overview: 'var(--accent)',
  notes: 'var(--accent)',
  todo: 'T',
  calendar: 'var(--accent)',
  library: 'L',
  mail: 'var(--accent)',
  feed: 'F',
  money: 'M',
  screentime: 'S',
  files: 'Fi',
  health: 'H',
  practice: 'P',
  assistant: 'var(--accent)',
  journal: 'J',
}
for (const [section, want] of Object.entries(EXPECTED_ACCENTS)) {
  assert.equal(APPS[section].accent(accentDeps), want, `${section}'s accent changed`)
}

assert.deepEqual(
  APP_ORDER.filter((section) => !hasSidebar(section)),
  ['overview', 'practice'],
  'the apps that are one page, with no sidebar to fold',
)

// `canShow` now reads the registry; it must still say no to everything but
// the journal until the vault says otherwise, and yes to everything once it
// has -- the same two ends `state.svelte.ts`'s own switch used to cover.
app.status = null
for (const section of APP_ORDER) {
  assert.equal(
    app.canShow(section),
    section === 'journal',
    `${section} should ${section === 'journal' ? '' : 'not '}be offered with no vault open`,
  )
}

// ── the keyboard table ──────────────────────────────────────────────

const EXPECTED_GROUPS = [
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
]
assert.deepEqual(GROUPS, EXPECTED_GROUPS, 'GROUPS must keep the tray/help-sheet menu order')

const actionShape = (a) => ({
  id: a.id ?? null,
  keys: a.keys ?? null,
  label: a.label,
  group: a.group,
  tray: a.tray === true,
  quick: a.quick === true,
})

// Every app has its `g` letter, and the bar's order has the digits.
const go = (id, keys, label) => ({ id, keys, label, group: 'Go to', tray: false, quick: false })
const EXPECTED_GO_TO = [
  go('go:overview', 'g o', 'Home'),
  go('go:notes', 'g n', 'Notes'),
  go('go:todo', 'g t', 'Tasks'),
  go('go:calendar', 'g c', 'Calendar'),
  go('go:library', 'g l', 'Library'),
  go('go:mail', 'g m', 'Mail'),
  go('go:feed', 'g f', 'Feed'),
  go('go:money', 'g b', 'Money'),
  go('go:screentime', 'g h', 'Screen time'),
  go('go:files', 'g e', 'Files'),
  go('go:health', 'g p', 'Health'),
  go('go:practice', 'g q', 'Practice'),
  go('go:journal', 'g j', 'Journal'),
  go('go:assistant', 'g a', 'Assistant'),
  // Not an app: the page behind the bell.
  go('app:activity', 'g v', 'Activity'),
  go('go:back', 'mod+[', 'Previous app'),
  go('go:forward', 'mod+]', 'Next app in history'),
  go(null, 'mod+j', 'Cycle through apps'),
]
app.status = FULL_STATUS
const goTo = ACTIONS.filter((a) => a.group === 'Go to')
const byNumber = goTo.filter((a) => /^mod\+\d$/.test(a.keys))
assert.deepEqual(goTo.filter((a) => !byNumber.includes(a)).map(actionShape), EXPECTED_GO_TO)
assert.deepEqual(
  byNumber.map((a) => a.label),
  BAR_ORDER.slice(0, 9).map((section) => APPS[section].label),
  'Ctrl/Cmd 1 to 9 must follow the bar',
)

// Every tray row, in table order, id/key/label/group intact. Only what is
// worth starting from outside the window, and one lock: a menu with every
// app's every action in it was too long to find anything in.
const tray_ = (id, label, group) => ({ id, keys: null, label, group, tray: true, quick: false })
const EXPECTED_TRAY_ROWS = [
  tray_('journal:new-entry', 'New journal entry', 'Journal'),
  tray_('todo:add', 'Add a task', 'Tasks'),
  tray_('calendar:book-now', 'New event', 'Calendar'),
  tray_('calendar:timer', 'Track time', 'Calendar'),
  tray_('overview:log', 'Log a habit', 'Home'),
  tray_('library:add', 'Add to Library', 'Library'),
  tray_('mail:compose', 'New message', 'Mail'),
  tray_('notes:new', 'New note', 'Notes'),
  tray_('vault:lock-all', 'Lock the vault everywhere', 'Vault'),
]
assert.deepEqual(ACTIONS.filter((a) => a.tray === true).map(actionShape), EXPECTED_TRAY_ROWS)

// The rows only an app's own menu offers, in table order.
const quick_ = (id, label, group) => ({ id, keys: null, label, group, tray: false, quick: true })
const EXPECTED_QUICK_ROWS = [
  quick_('todo:goals', 'Goals', 'Tasks'),
  quick_('feed:add', 'Follow a source', 'Feed'),
  quick_('feed:refresh', 'Refresh sources', 'Feed'),
  quick_('money:sync', 'Sync banks', 'Money'),
  quick_('screentime:today', 'Today’s screen time', 'Screen time'),
  quick_('files:photos', 'Photos', 'Files'),
  quick_('files:add', 'Add files', 'Files'),
  quick_('health:today', 'Today’s health', 'Health'),
  quick_('practice:start', 'Start a practice session', 'Practice'),
  quick_('assistant:runs', 'Background work', 'Assistant'),
  quick_('assistant:new-routine', 'New routine', 'Assistant'),
]
assert.deepEqual(ACTIONS.filter((a) => a.quick === true).map(actionShape), EXPECTED_QUICK_ROWS)

// ── the menu each app offers in the app bar, fully booted ──────────

const trayShape = (e) => ({ id: e.id, label: e.label })

const EXPECTED_APP_MENUS = {
  Journal: [{ id: 'journal:new-entry', label: 'New journal entry' }],
  Notes: [{ id: 'notes:new', label: 'New note' }],
  Tasks: [
    { id: 'todo:add', label: 'Add a task' },
    { id: 'todo:goals', label: 'Goals' },
  ],
  Calendar: [
    { id: 'calendar:book-now', label: 'New event' },
    { id: 'calendar:timer', label: 'Track time' },
  ],
  Library: [{ id: 'library:add', label: 'Add to Library' }],
  Mail: [{ id: 'mail:compose', label: 'New message' }],
  Feed: [
    { id: 'feed:add', label: 'Follow a source' },
    { id: 'feed:refresh', label: 'Refresh sources' },
  ],
  Money: [{ id: 'money:sync', label: 'Sync banks' }],
  // Glancing at today is the thing worth doing from a menu bar; whether this
  // computer records is a switch in Settings.
  'Screen time': [{ id: 'screentime:today', label: 'Today’s screen time' }],
  // The Photos view is the one pane worth jumping to from outside; the rest
  // is the app's own sidebar. Adding files is the bar's "+" as well.
  Files: [
    { id: 'files:photos', label: 'Photos' },
    { id: 'files:add', label: 'Add files' },
  ],
  // Glancing at today, as Screen time's is: a reading, a meal and a dose are
  // each entered in the pane that shows them.
  Health: [{ id: 'health:today', label: 'Today’s health' }],
  Practice: [{ id: 'practice:start', label: 'Start a practice session' }],
  // "Go to Home" is the palette's alone: here it said what "Open Home"
  // above it already does.
  Home: [{ id: 'overview:log', label: 'Log a habit' }],
  Assistant: [
    { id: 'assistant:runs', label: 'Background work' },
    { id: 'assistant:new-routine', label: 'New routine' },
  ],
  // One lock: the key, which is what the app bar's Lock drops too. Locking
  // only the screen is the palette's and Ctrl+L's.
  Vault: [{ id: 'vault:lock-all', label: 'Lock the vault everywhere' }],
  // Neither belongs to an app; both come back empty, the way `actions.test`
  // already checks the tray skips them rather than drawing an empty group.
  Everywhere: [],
  'Go to': [],
}

app.status = FULL_STATUS

for (const group of GROUPS) {
  assert.deepEqual(
    tray.entriesFor(group).map(trayShape),
    EXPECTED_APP_MENUS[group],
    `${group}'s app bar menu changed`,
  )
}

// ── the tray's own menu, fully booted ──────────────────────────────
//
// The apps' rows in one run, a rule, the lock. No rule between one app and
// the next: with one or two rows each, the rules were most of the menu.
const menuShape = (e) => ('separator' in e ? '---' : e.label)
assert.deepEqual(tray.menu().map(menuShape), [
  'New journal entry',
  'New note',
  'Add a task',
  'New event',
  'Track time',
  'Add to Library',
  'New message',
  'Log a habit',
  '---',
  'Lock the vault everywhere',
])

await close()
console.log('apps: all checks passed')

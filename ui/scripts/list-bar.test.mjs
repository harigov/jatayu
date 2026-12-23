// The list bar: its fixed order, the phone's top bar made from the same
// spec (`list-bar.ts`), and that no app's list draws a header of its own.

import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { load, makeCheck } from './harness.mjs'

const { module: m, close } = await load('/src/lib/list-bar.ts')
const { check, finish } = makeCheck()

const act = (id, extra = {}) => ({ id, label: id, icon: 'plus', run: () => {}, ...extra })
const view = (id, on = false) => ({ id, label: id, on, run: () => {} })
const ids = (list) => list.map((a) => a.id).join(' ')

const spec = {
  title: 'All inboxes',
  detail: '9 unread',
  views: [view('all', true), view('news')],
  filter: () => [{ label: 'Unread', run() {} }],
  sort: { label: 'Newest', menu: () => [] },
  layout: act('layout'),
  main: act('compose'),
  actions: [act('sync'), null, act('compose')],
  more: () => [{ label: 'Settings', run() {} }],
}

check('the fixed order', ids(m.barActions(spec)), 'compose filter sort layout sync')
check('the main one is primary', m.barActions(spec)[0].primary, true)
check('no filter, no button', ids(m.barActions({ main: act('add') })), 'add')

const on = { ...spec, active: [{ id: 'u', label: 'Unread', clear() {} }], clear() {} }
const filter = m.filterAction(on)
check('the badge counts the filters in force', [filter.count, filter.on], [1, true])
check('and its menu ends with a way out of them', filter.menu().at(-1).label, 'Clear filters')
check('none in force, no badge', m.filterAction(spec).count, undefined)

const top = m.toTopBar(on)
check(
  'a phone: the views behind the title',
  top.views().map((r) => r.label),
  ['all', 'news'],
)
check('and the open one ticked', top.views()[0].checked, true)
check(
  'the filters in force said under the title, before its own line',
  top.detail,
  'Unread · 9 unread',
)
check('else its own line', m.toTopBar(spec).detail, '9 unread')
check('the same actions', ids(top.actions.filter(Boolean)), 'compose filter sort layout sync')
check('one view is no choice', m.toTopBar({ views: [view('a', true)] }).views, undefined)
const more = { ...view('more'), menu: () => [{ label: 'Receipts', run() {} }] }
check(
  "a view standing for more is its menu's rows on a phone",
  m.viewsMenu([view('all', true), more]).map((r) => r.label),
  ['all', 'Receipts'],
)
const stepped = m.toTopBar({
  step: {
    prev: { label: 'p', run() {} },
    next: { label: 'n', run() {} },
    today: { label: 'Today', run() {} },
  },
})
check('Today is an action on a phone', ids(stepped.actions.filter(Boolean)), 'today')
const there = m.toTopBar({
  step: {
    prev: { label: 'p', run() {} },
    next: { label: 'n', run() {} },
    today: { label: 'Today', run() {}, disabled: true },
  },
})
check('and gone while already there', there.actions.filter(Boolean).length, 0)

// Every app's list: its header is the list bar, and nothing of its own.
const LISTS = [
  'MailView',
  'StoryList',
  'NotesNav',
  'EntryList',
  'TodoView',
  'CalendarView',
  'LibraryView',
  'FilesToolbar',
  'PhotosBar',
  'MoneyView',
  'MoneyTransactions',
  'HealthView',
  'ScreenTimeView',
  'ScreenTimeApps',
  'OverviewView',
  'PracticeView',
]
// A header of its own: a filter row, a native sort or filter dropdown, a
// view switch, show-only toggles.
const OWN = [
  /class="toolbar[ "]/,
  /<select\b/,
  /class="views"/,
  /class="layout"/,
  /class="sort"/,
  /only-toggle/,
  /class="filters/,
]
const here = join(dirname(fileURLToPath(import.meta.url)), '../src/components')
for (const name of LISTS) {
  const src = readFileSync(join(here, `${name}.svelte`), 'utf8')
  check(`${name} uses the list bar`, /<ListBar\b/.test(src), true)
  check(
    `${name} draws no header of its own (docs/mobile.md, "The list bar")`,
    OWN.filter((re) => re.test(src)).map(String),
    [],
  )
}

await close()
finish('list-bar')

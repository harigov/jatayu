// The map of Settings: every page is listed once and drawn, every link and
// every search hit lands on a page and a tab that exist, and the control a
// choice is drawn with follows its choices. See docs/plans/settings.md.

import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { load } from './harness.mjs'

const {
  modules: [map, choice, page],
  close,
} = await load([
  '/src/lib/settings/settings-map.ts',
  '/src/lib/settings/settings-choice.ts',
  '/src/lib/notices/notices.ts',
])
const {
  SETTINGS_ENTRIES,
  SETTINGS_GROUPS,
  SETTINGS_PAGES,
  SETTINGS_TABS,
  isSettingsTarget,
  searchSettings,
  settingOn,
  settingsParts,
  settingsPlace,
} = map

// Each tab has one page, in one of the groups, and the groups are together.
assert.deepEqual(
  SETTINGS_PAGES.map((p) => p.id),
  [...SETTINGS_TABS],
)
const order = SETTINGS_PAGES.map((p) => SETTINGS_GROUPS.findIndex((g) => g.id === p.group))
assert.ok(
  order.every((g, i) => g >= 0 && (i === 0 || g >= order[i - 1])),
  'groups in order',
)
for (const p of SETTINGS_PAGES) {
  assert.ok((p.parts?.length ?? 0) <= 5, `${p.id}: at most five tabs`)
  assert.equal(new Set(p.parts?.map((x) => x.id)).size, p.parts?.length ?? 0)
  assert.ok(p.about.length <= 80, `${p.id}: one short line under the title`)
}

// Old names land where the thing is now.
const place = (tab, part = null) => {
  const at = settingsPlace(tab, part)
  return at.part ? `${at.tab}/${at.part}` : at.tab
}
assert.equal(place('runs'), 'activity/work')
assert.equal(place('proposals'), 'activity/recent')
assert.equal(place('activity', 'needs'), 'activity/recent')
assert.equal(place('activity', 'did'), 'activity/work')
assert.equal(place('activity', 'mail'), 'activity/changes')
assert.equal(place('activity', 'recent'), 'activity/recent')
assert.equal(place('activity', 'row:a1'), 'activity/row:a1')
assert.equal(place('notices'), 'notices')
assert.equal(place('notices', 'needs'), 'activity/recent')
assert.equal(place('notices', page.noticePart('n1')), 'activity/notice:n1')
assert.equal(place('notices', 'reach'), 'notices/sources')
assert.equal(place('vault', 'security'), 'vault')
assert.equal(place('vault', 'sharing'), 'devices')
assert.equal(place('vault', 'about'), 'general')
assert.equal(place('web', 'access'), 'web/access')
assert.ok(isSettingsTarget('runs') && isSettingsTarget('web'))
assert.ok(!isSettingsTarget('nowhere') && !isSettingsTarget(null))

// The source of every page and what it draws, to check titles and links against.
const files = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((f) =>
    f.isDirectory() ? files(join(dir, f.name)) : [join(dir, f.name)],
  )
const src = files(new URL('../src', import.meta.url).pathname)
  .filter((f) => /\.(svelte|ts)$/.test(f))
  .map((f) => [f, readFileSync(f, 'utf8')])
const components = src.filter(([f]) => f.includes('/components/')).map(([, s]) => s)

for (const entry of SETTINGS_ENTRIES) {
  const name = `${entry.tab}: ${entry.label}`
  assert.ok(SETTINGS_TABS.includes(entry.tab), name)
  const parts = settingsParts(entry.tab).map((p) => p.id)
  if (entry.part) assert.ok(parts.includes(entry.part), `${name}: no tab ${entry.part}`)
  if (entry.at)
    assert.ok(
      components.some((s) => s.includes(`title="${entry.at}"`)),
      `${name}: no section is titled “${entry.at}”`,
    )
}
assert.equal(
  new Set(SETTINGS_ENTRIES.map((e) => `${e.tab}/${e.label}`)).size,
  SETTINGS_ENTRIES.length,
  'every entry is told apart',
)

// Every link into Settings names a page that exists, and a tab of it.
for (const [file, text] of src) {
  for (const m of text.matchAll(/openSettings\('([a-z]+)'(?:,\s*'([a-z]+)')?/g)) {
    assert.ok(isSettingsTarget(m[1]), `${file}: no page ${m[1]}`)
    const at = settingsPlace(m[1], m[2] ?? null)
    if (at.part)
      assert.ok(
        settingsParts(at.tab).some((p) => p.id === at.part),
        `${file}: no tab ${m[1]}/${m[2]}`,
      )
  }
  for (const m of text.matchAll(/<LinkRow\b[^>]*?\btab="([a-z]+)"[^>]*?>/gs)) {
    assert.ok(isSettingsTarget(m[1]), `${file}: no page ${m[1]}`)
    const part = /\bpart="([a-z]+)"/.exec(m[0])?.[1]
    if (part)
      assert.ok(
        settingsParts(m[1]).some((p) => p.id === part),
        `${file}: no tab ${m[1]}/${part}`,
      )
  }
}

// The words somebody would type.
const first = (q) => searchSettings(q)[0]
// Activity is not in the rail, and is still found from Settings.
assert.deepEqual(
  SETTINGS_PAGES.filter((p) => p.elsewhere).map((p) => p.id),
  ['activity'],
)
assert.equal(first('activity').tab, 'activity')
assert.equal(first('notification history').part, 'notifications')
assert.ok(searchSettings('undo').some((e) => e.part === 'changes'))
assert.equal(first('web search').tab, 'web')
assert.equal(first('dark mode').tab, 'appearance')
assert.equal(first('api key').tab, 'models')
assert.equal(first('face id').tab, 'vault')
for (const tab of ['accounts', 'keepintouch'])
  assert.ok(
    searchSettings('contacts').some((e) => e.tab === tab),
    tab,
  )
assert.equal(first('address book').tab, 'accounts')
assert.equal(first('im away').tab, 'notices')
assert.equal(first('push to talk').part, 'typing')
assert.ok(searchSettings('mcp').some((e) => e.part === 'agents'))
assert.deepEqual(searchSettings('   '), [])

// The bar at the top offers a page by the name of anything on it, and opens
// the page at that thing; by its own name, it opens the page.
const opens = (tab, q) => {
  const at = settingOn(tab, q)
  return at && [at.part, at.at]
}
assert.deepEqual(opens('notices', 'quiet hours'), ['quiet', 'Quiet hours'])
assert.deepEqual(opens('notices', 'dnd'), ['quiet', 'Quiet hours'])
assert.equal(opens('notices', 'notif'), undefined)
assert.equal(opens('notices', 'zzzz'), undefined)
assert.equal(opens('appearance', 'quiet hours'), undefined)
assert.deepEqual(searchSettings('zzzz'), [])
assert.ok(!searchSettings('tray', (e) => e.only !== 'desktop').some((e) => e.only === 'desktop'))

// Segments when they fit a phone, a menu when they do not.
const { drawsAsSegments } = choice
assert.ok(drawsAsSegments(['Never', '1 min', '5 min', '15 min', '1 hour']))
assert.ok(drawsAsSegments(['kg', 'lb']))
assert.ok(drawsAsSegments(['Press on, press off', 'Hold to talk']))
assert.ok(!drawsAsSegments(['Press to start and stop', 'Hold to talk']))
assert.ok(!drawsAsSegments(['a', 'b', 'c', 'd', 'e', 'f']))
assert.ok(!drawsAsSegments(['Only']))

await close()
console.log('settings map: ok')

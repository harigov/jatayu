// Help (`src/help/*.md`, `lib/help/help.ts`): every page is whole, every app
// and every page of Settings has one, every link goes somewhere and says the
// name of where it goes, and plain questions find the page that answers them.
// The assistant reads the same files, from a list of its own that has to name
// them all.

import { readFileSync, readdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { load, makeCheck } from './harness.mjs'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const {
  modules: [
    { PAGES, pageFor },
    { searchHelp, anchorOf },
    { APPS },
    settings,
    { VIDEOS, fileOf, videoAfter },
    { SYMBOLS },
  ],
  close,
} = await load([
  '/src/lib/help/pages.ts',
  '/src/lib/help/help.ts',
  '/src/lib/apps.ts',
  '/src/lib/settings/settings-map.ts',
  '/src/lib/help/videos.ts',
  '/src/lib/symbols.ts',
])
const { check, ok, finish } = makeCheck()

const files = readdirSync(join(root, 'src/help')).map((f) => f.replace(/\.md$/, ''))
check('every file is a page', PAGES.map((p) => p.id).sort(), files.sort())
const rust = readFileSync(join(root, '../crates/jatayu-assistant/src/tools/help.rs'), 'utf8')
const known = /FILES[^[]*\[?[^!]*!\[([\s\S]*?)\]/.exec(rust)[1].match(/"([a-z-]+)"/g)
check('the assistant has them all', known.map((s) => s.slice(1, -1)).sort(), files)

const byId = new Map(PAGES.map((p) => [p.id, p]))
const tabs = new Set(settings.SETTINGS_TABS)

for (const section of Object.keys(APPS))
  ok(`${section} has a page`, !!pageFor({ settings: null, app: section }))
for (const tab of tabs) ok(`Settings → ${tab} has a page`, !!pageFor({ settings: tab, app: null }))

for (const p of PAGES) {
  ok(`${p.id}: says what it is about`, p.about.length > 0 && p.about.length <= 100)
  ok(`${p.id}: names something related`, p.related.length > 0)
  for (const r of p.related) ok(`${p.id}: related ${r} exists`, byId.has(r) && r !== p.id)
  for (const s of p.settings) ok(`${p.id}: settings ${s} exists`, tabs.has(s))
  ok(
    `${p.id}: no heading twice`,
    new Set(p.sections.map((s) => s.anchor)).size === p.sections.length,
  )
  for (const [, label, to] of p.body.matchAll(/\[([^\]]*)\]\(([^)]*)\)/g)) {
    const [kind, rest = ''] = to.split(':')
    if (kind === 'https') continue
    const [id, anchor] = rest.split('#')
    if (kind === 'settings') {
      ok(`${p.id}: ${to} exists`, tabs.has(id))
      const page = settings.SETTINGS_PAGES.find((s) => s.id === id)
      if (label.startsWith('Settings →'))
        check(`${p.id}: ${to} by its name`, label, `Settings → ${page?.label}`)
    } else {
      ok(`${p.id}: ${to} exists`, kind === 'help' && byId.has(id))
      if (anchor)
        ok(
          `${p.id}: ${to} is a heading`,
          byId.get(id)?.sections.some((s) => s.anchor === anchor),
        )
    }
  }
  // Said in words and not linked, the name still has to be right.
  for (const [, name] of p.body.matchAll(
    /Settings → ([A-Z][\w&’ -]*?)(?=[\]*.,;:)]|\s(?:and|or|to|for|when|if|under)\b)/g,
  ))
    ok(
      `${p.id}: “Settings → ${name}” is a page`,
      settings.SETTINGS_PAGES.some((s) => s.label === name.trim()),
    )
}
// One page is read on every device, and by the assistant answering on any of
// them: a paragraph or list item that names a pointer or a corner of the window
// says what a phone does too.
for (const p of PAGES) {
  for (const block of p.body.split(/\n\s*\n|\n(?=\s*(?:[-*]|\d+\.) )/)) {
    const said = block.replace(/\s+/g, ' ').trim()
    const where = `${p.id}: “${said.slice(0, 60)}”`
    if (/right[- ]click/i.test(said))
      ok(
        `${where} says press and hold, or On a computer`,
        /press and hold|on a computer/i.test(said),
      )
    if (/top[- ](right|left)/i.test(said)) ok(`${where} says where on a phone`, /phone/i.test(said))
  }
}
// The videos: each on a page, each whole, and only ever from the one site the
// window's policy lets media come from.
const csp = JSON.parse(readFileSync(join(root, '../crates/jatayu-app/tauri.conf.json'), 'utf8')).app
  .security.csp['media-src']
check('no video twice', new Set(VIDEOS.map((v) => v.id)).size, VIDEOS.length)
for (const v of VIDEOS) {
  ok(`video ${v.id}: is on a page`, v.help.length > 0 && v.help.every((h) => byId.has(h)))
  ok(`video ${v.id}: has a symbol and a color`, !!SYMBOLS[v.symbol] && v.app in APPS)
  ok(`video ${v.id}: says how long`, v.seconds > 30 && v.seconds < 240)
  ok(`video ${v.id}: starts at its first part`, v.chapters[0]?.at === 0)
  ok(
    `video ${v.id}: its parts are in order`,
    v.chapters.every((c, i) => c.title && c.at < v.seconds && c.at >= (v.chapters[i - 1]?.at ?? 0)),
  )
  ok(`video ${v.id}: may be played`, csp.split(' ').includes(new URL(fileOf(v.id, 'mp4')).origin))
}
check('the last has none after it', videoAfter(VIDEOS.at(-1).id), undefined)

check('anchors', anchorOf('If you’re stuck, and why'), 'if-youre-stuck-and-why')

// What people ask, in their words, and the page that should be among the first.
const ASKED = [
  ['how do I snooze an email', 'mail'],
  ['unsubscribe from newsletters', 'mail'],
  ['app password for gmail', 'getting-started'],
  ['connect outlook', 'getting-started'],
  ['forgot my password', 'privacy'],
  ['is my data encrypted', 'privacy'],
  ['recovery code', 'privacy'],
  ['what is karma', 'karma'],
  ['change the morning brief time', 'briefs'],
  ['connect my phone', 'devices'],
  ['back up to google drive', 'backup'],
  ['export everything', 'backup'],
  ['restore something I deleted', 'backup'],
  ['dark mode', 'appearance'],
  ['which model should I use', 'ai-models'],
  ['openrouter credit', 'ai-models'],
  ['run ai offline with ollama', 'ai-models'],
  ['keyboard shortcuts', 'search-and-shortcuts'],
  ['swipe gestures', 'touch'],
  ['pinch to zoom a picture', 'touch'],
  ['record a meeting', 'meetings'],
  ['add a budget', 'money'],
  ['plaid', 'money'],
  ['block an app after an hour', 'screen-time'],
  ['log my medication', 'health'],
  ['apple health', 'health'],
  ['flash cards', 'practice'],
  ['follow a podcast', 'feed'],
  ['repeat a task every week', 'tasks'],
  ['add a google calendar', 'calendar'],
  ['android calendar', 'calendar'],
  ['make it stop sending notifications', 'notifications'],
  ['connect slack', 'connections'],
  ['share with my family', 'sharing'],
  ['what does it remember about me', 'memory'],
]
for (const [question, page] of ASKED) {
  const found = [...new Set(searchHelp(PAGES, question).map((h) => h.page.id))].slice(0, 3)
  ok(`“${question}” finds ${page}, not ${found.join(', ') || 'nothing'}`, found.includes(page))
}

await close()
finish('help')

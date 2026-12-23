// `panelreads.ts`: the Overview's Refresh reaching the panels that load
// themselves.
//
// Quiet when it is wrong: the Overview's own cards move, and an app's panel
// beside them goes on showing what it read an hour ago. So what is checked is
// which app's store is asked, and that it is asked once.

import { load, makeCheck, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  matchMedia: true,
  document: {
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})

const {
  modules: [
    { rereadPanels },
    { widget },
    { health },
    { mailHome },
    { feedHome },
    { screentimeHome },
    { moneyHome },
    { stocks },
  ],
  close,
} = await load(
  [
    '/src/lib/boards/panelreads.ts',
    '/src/lib/boards/dashboard.ts',
    '/src/lib/health/health.svelte.ts',
    '/src/lib/mail/mailhome.svelte.ts',
    '/src/lib/feed/feedhome.svelte.ts',
    '/src/lib/screentime/screentimehome.svelte.ts',
    '/src/lib/money/moneyhome.svelte.ts',
    '/src/lib/money/stocks.svelte.ts',
  ],
  { svelte: true },
)
const { check, finish } = makeCheck()

const asked = []
health.ensureDashboard = async () => void asked.push('health')
mailHome.refresh = async () => void asked.push('mail')
feedHome.refresh = async () => void asked.push('feed')
screentimeHome.refresh = async () => void asked.push('screentime')
moneyHome.refreshSoon = () => void asked.push('money')
stocks.refreshSoon = () => void asked.push('stocks')

/** Which apps are read again for a page of these cards. */
async function reread(...types) {
  asked.length = 0
  await rereadPanels(types.map((type) => widget(type, null, type)))
  return [...asked].sort()
}

check('an empty page asks nobody', await reread(), [])
check(
  "the Overview's own cards are its store's to read",
  await reread('screenToday', 'dueToday'),
  [],
)
check(
  'each app with a panel there is asked',
  await reread('screenWhen', 'mailCounts', 'feedGlance', 'healthActivity', 'moneyPace', 'dueToday'),
  ['feed', 'health', 'mail', 'money', 'screentime', 'stocks'],
)
check('once, however many panels it has', await reread('screenWhen', 'screenTop', 'screenGlance'), [
  'screentime',
])

await close()
finish('panelreads')
process.exit(0)

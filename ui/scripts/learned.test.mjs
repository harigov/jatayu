// "What Jatayu has learned": the page's words and small decisions, the store,
// and the mock that stands in for the service under it.
//
// The components are not mounted; what they do is call these.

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
  modules: [rules, storeModule, stateModule, notifyModule, mock],
  close,
} = await load(
  [
    '/src/lib/assistant/learned.ts',
    '/src/lib/assistant/learned.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/ui/notify.svelte.ts',
    '/src/lib/mock/mock-learned.ts',
  ],
  { svelte: true },
)
const { check, ok, finish } = makeCheck()
const { learned } = storeModule
const { app } = stateModule
const { notify } = notifyModule

// ── The words ────────────────────────────────────────────────────────

check(
  'why and since when, on one line',
  rules.whyLine('You changed four that way.', 'Dec 12'),
  'You changed four that way · since Dec 12',
)
check('with no reason, since when', rules.whyLine(' ', 'Dec 12'), 'Since Dec 12')
check(
  'the month in one line',
  rules.countsLine({ kept: 12, changed: 4, dismissed: 3 }),
  'In the last month: 12 kept, 4 changed, 3 dismissed',
)
check('nothing counted says nothing', rules.countsLine({ kept: 0, changed: 0, dismissed: 0 }), null)

// ── The store, over the mock ─────────────────────────────────────────

await app.start()
await learned.start()

const view = (prompt) => learned.views.find((v) => v.prompt === prompt)
const last = () => notify.toasts.at(-1)
/** An Undo is not waited for by the button that runs it, and the mock takes its time. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 400))

check(
  'the five prompts, in order',
  learned.views.map((v) => v.prompt),
  ['meetingSteps', 'mailReplies', 'dayPlan', 'weekPlan', 'suggestions'],
)

ok('a line of their own is added', (await learned.addOwn('dayPlan', 'No  mornings')) === null)
check(
  'as one line',
  view('dayPlan').own.map((l) => l.text),
  ['No mornings'],
)
ok('an empty one is refused, with why', (await learned.addOwn('dayPlan', '  ')) !== null)

const mine = view('dayPlan').own[0]
await learned.removeOwn('dayPlan', mine.id, mine.text)
check('removed', view('dayPlan').own, [])
last().action.run()
await settle()
check(
  'and Undo writes it again',
  view('dayPlan').own.map((l) => l.text),
  ['No mornings'],
)

const first = view('meetingSteps').lines[0]
await learned.strike('meetingSteps', first.id)
ok('struck out', !view('meetingSteps').lines.some((l) => l.id === first.id))
check('and listed', view('meetingSteps').struck[0].id, first.id)
last().action.run()
await settle()
ok(
  'Undo brings it back',
  view('meetingSteps').lines.some((l) => l.id === first.id),
)

const second = view('meetingSteps').lines[0]
await learned.change('meetingSteps', second.id, 'In my words')
ok('a changed line is theirs', !view('meetingSteps').lines.some((l) => l.id === second.id))
ok(
  'under their own',
  view('meetingSteps').own.some((l) => l.text === 'In my words'),
)

const version = view('meetingSteps').versions[0]
await learned.undo('meetingSteps', version.number, 0)
ok('one change is marked undone', !!view('meetingSteps').versions[0].changes[0].undoneAt)

const waiting = view('mailReplies').waiting.changes[0].line
await learned.strike('mailReplies', waiting.id)
ok('a waiting line can be struck out', !view('mailReplies').waiting)

await learned.learnNow('dayPlan')
check('a pass with nothing says so', last().title, 'Nothing new to learn')
check('and is no longer running', learned.learning, [])

await learned.switch('dayPlan', false)
ok('switched off', !view('dayPlan').on)

await learned.forget('meetingSteps')
check('forgotten', view('meetingSteps').lines, [])
ok('their own lines stay', view('meetingSteps').own.length > 0)

await learned.changed()
ok('a change reads them again', !view('dayPlan').on)

learned.reset()
check('nothing is kept over a lock', learned.views, [])

notify.clear()
mock.resetMockLearned()
await close()
finish('learned')
// Unlocking arms the app's idle-vault poll, and a toast has its own timer.
process.exit(process.exitCode ?? 0)

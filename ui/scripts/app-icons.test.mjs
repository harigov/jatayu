// An app's own icon on this computer: which apps are offered one, what is said
// when it is added and removed, and that Settings' search finds it.

import { load, makeCheck, stubBrowser } from './harness.mjs'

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
  modules: [rules, storeModule, apiModule, stateModule, notifyModule, map],
  close,
} = await load(
  [
    '/src/lib/shell/app-icons.ts',
    '/src/lib/shell/app-icons.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/ui/notify.svelte.ts',
    '/src/lib/settings/settings-map.ts',
  ],
  { svelte: true },
)
const { appIcons } = storeModule
const { api } = apiModule
const { app } = stateModule
const { notify } = notifyModule
const { check, ok, finish } = makeCheck()

// ── the rules ───────────────────────────────────────────────────────────

ok('an app is offered one', rules.iconOffered('applications', 'todo', true))
ok('not where there are none', !rules.iconOffered(null, 'todo', true))
ok('not for Home', !rules.iconOffered('applications', 'overview', true))
ok('not for the Assistant', !rules.iconOffered('startMenu', 'assistant', true))
ok('not for an app that cannot be shown', !rules.iconOffered('applications', 'mail', false))
check('its name', rules.iconName('Tasks'), 'Jatayu Tasks')
check('adding, on Linux', rules.addIconLabel('applications'), 'Add to your applications')
check('removing, on Windows', rules.removeIconLabel('startMenu'), 'Remove from the Start menu')
check('added', rules.iconAddedSentence('startMenu', 'Tasks'), 'Jatayu Tasks is in your Start menu.')
check(
  'removed',
  rules.iconRemovedSentence('applications', 'Tasks'),
  'Jatayu Tasks is no longer in your applications.',
)
check('failed', rules.iconFailedSentence('Tasks', true), 'Couldn’t add Jatayu Tasks.')

// ── the store ───────────────────────────────────────────────────────────

app.canShow = () => true
let asked = 0
let added = []
let refuse = null
const answer = () => ({ place: 'applications', added: [...added], problem: refuse })
api.appIcons = async () => {
  asked += 1
  return answer()
}
api.setAppIcon = async (section, on) => {
  if (!refuse) added = on ? [...added, section] : added.filter((s) => s !== section)
  return answer()
}
const said = () => notify.toasts.at(-1)

ok('nothing is offered before the shell has answered', !appIcons.offered('todo'))
await Promise.all([appIcons.load(), appIcons.load()])
check('asked once', asked, 1)
ok('offered after', appIcons.offered('todo'))

await appIcons.set('todo', true)
ok('added', appIcons.has('todo'))
check('said so', said().title, 'Jatayu Tasks is in your applications.')
check('with a way in', said().action.label, 'Open')

await appIcons.set('todo', false)
ok('removed', !appIcons.has('todo'))
check('with an Undo', said().action.label, 'Undo')

refuse = 'The folder cannot be written.'
await appIcons.set('todo', true)
check('a failure', [said().title, said().body], ['Couldn’t add Jatayu Tasks.', refuse])

// ── Settings' search ────────────────────────────────────────────────────

for (const word of ['dock', 'taskbar', 'icon', 'shortcut', 'launcher'])
  ok(
    `found by ${word}`,
    map.searchSettings(word).some((e) => e.label === 'Apps with their own icon'),
  )

await close()
finish('app icons')
process.exit(process.exitCode ?? 0)

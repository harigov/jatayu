// Behaviour checks for how Settings saves the assistant's settings:
// `agent.svelte.ts`'s `change`, against the mock backend.
//
// What is pinned: that a change is drawn at once and stored over what the
// vault holds, that changes refused one after another leave what the vault
// holds and not the first of them, that a lock in the middle of a save leaves
// nothing behind the lock screen and writes nothing after it, and that search
// offers no tab a window does not draw.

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
  modules: [storeModule, stateModule, apiModule, shownModule, mapModule],
  close,
} = await load(
  [
    '/src/lib/assistant/agent.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/settings/settings-shown.ts',
    '/src/lib/settings/settings-map.ts',
  ],
  { svelte: true },
)
const { agent } = storeModule
const { app } = stateModule
const { api } = apiModule
const { check, ok, finish } = makeCheck()

const entry = (label) => mapModule.SETTINGS_ENTRIES.find((e) => e.label === label)
ok(
  'with no assistant, search offers neither quiet hours nor safe websites',
  !shownModule.settingsEntryShown(entry('Quiet hours')) &&
    !shownModule.settingsEntryShown(entry('Safe websites')),
)
ok('but still the search engine', shownModule.settingsEntryShown(entry('Search engine')))

await app.start()
await agent.loadSettings()
ok('the settings are there', !!agent.settings)
ok('with one, quiet hours are offered', shownModule.settingsEntryShown(entry('Quiet hours')))

const web = agent.settings.web
const steps = agent.settings.maxSteps

// Drawn at once, then stored.
const saving = agent.change({ web: !web })
check('drawn before it is stored', agent.settings.web, !web)
check('saved', await saving, true)
check('and stored', (await api.agentSettings()).web, !web)
await agent.change({ web })

// Both refused: what the vault holds is drawn, not the first change.
const read = api.agentSettings
api.agentSettings = () => Promise.reject(new Error('gone'))
const both = await Promise.all([agent.change({ web: !web }), agent.change({ maxSteps: steps + 1 })])
api.agentSettings = read
check('both refused', both, [false, false])
check('the first is taken back', agent.settings.web, web)
check('and the second', agent.settings.maxSteps, steps)

// A lock while the settings are read: nothing is written, and nothing drawn.
let wrote = false
const save = api.saveAgentSettings
api.saveAgentSettings = (s) => {
  wrote = true
  return save(s)
}
api.agentSettings = async () => {
  const s = await read()
  agent.reset()
  return s
}
const waiting = [agent.change({ web: !web }), agent.change({ maxSteps: steps + 1 })]
check('neither is saved', await Promise.all(waiting), [false, false])
api.agentSettings = read
api.saveAgentSettings = save
check('nothing is written after a lock', wrote, false)
check('and no settings are left behind it', agent.settings, null)

await close()
finish('agent settings')
// `app.start()` arms the idle-vault poll, which would otherwise hold this
// process open for ever.
process.exit(process.exitCode ?? 0)

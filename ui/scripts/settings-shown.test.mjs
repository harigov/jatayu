// Which tabs a phone offers: what is the vault's computer's to set is offered
// on a phone paired with it, and what needs a desk here is not.

import { load, makeCheck, stubBrowser } from './harness.mjs'

stubBrowser({
  // A phone's page also listens for its window changing size.
  window: Object.assign(globalThis, { addEventListener: () => {} }),
  localStorage: true,
  matchMedia: true,
  navigator: { userAgent: 'node', language: 'en-GB' },
  location: new URL('http://localhost/?mobile=1'),
})

const {
  modules: [shownModule, stateModule],
  close,
} = await load(['/src/lib/settings/settings-shown.ts', '/src/lib/state.svelte.ts'], {
  svelte: true,
})
const { settingsEntryShown, settingsPartShown } = shownModule
const { app } = stateModule
const { ok, finish } = makeCheck()

// Paired: the capabilities are the computer's.
app.boot = { local: false, capabilities: { runPrograms: true, recordMeetings: true } }
// Models is the assistant's, so its sections need one.
app.status = { capabilities: { agent: true } }
ok('a paired phone offers when calls start', settingsPartShown('meetings', 'calls'))
ok('and no desk of its own', !settingsPartShown('assistant', 'computer'))
const sizes = { tab: 'models', part: 'speech', at: 'Speech and voice together' }
ok('a paired phone offers the sizes', settingsEntryShown(sizes))

app.boot = { local: true, capabilities: { runPrograms: false, recordMeetings: false } }
ok('a phone with its own vault records nothing', !settingsPartShown('meetings', 'calls'))
ok('and runs no speech models to size', !settingsEntryShown(sizes))

await close()
finish('settings shown')
process.exit(process.exitCode ?? 0)

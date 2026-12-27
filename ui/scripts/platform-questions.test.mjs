// Which components ask what they are running on for themselves. There are four
// places that answer such questions, and a component that works one out from
// `mobileShell`, `isWeb` or `inShell` tends to get a browser or a second
// computer wrong. The list below is the components that still import one; it
// only shrinks.

import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const components = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'components')

const ALLOWED = new Set([
  'accounts/SignInLink.svelte',
  'admin/AdminTokenSetup.svelte',
  'assistant/InfographicFrame.svelte',
  'library/LibraryView.svelte',
  'library/PhoneContactsRow.svelte',
  'onboarding/Connect.svelte',
  'onboarding/GetMore.svelte',
  'onboarding/PhoneWelcome.svelte',
  'onboarding/Restore.svelte',
  'onboarding/Welcome.svelte',
  'settings/SettingsView.svelte',
  'settings/pages/AccountsPanel.svelte',
  'settings/pages/AppearancePanel.svelte',
  'settings/pages/BackupPanel.svelte',
  'settings/pages/ConnectionsPanel.svelte',
  'settings/pages/DevicesPanel.svelte',
  'settings/pages/FilesSettingsPanel.svelte',
  'settings/pages/GeneralPanel.svelte',
  'settings/pages/KeysPanel.svelte',
  'settings/pages/NoticesPanel.svelte',
  'settings/pages/SecurityPanel.svelte',
  'settings/parts/DestinationFields.svelte',
  'settings/parts/DeviceSpeechCard.svelte',
  'settings/parts/NoticesPhones.svelte',
  'settings/parts/PanelSettingsSection.svelte',
  'settings/parts/ThemePicker.svelte',
  'shell/ErrorScreen.svelte',
  'shell/LockScreen.svelte',
  'shell/Notices.svelte',
  'shell/VersionGap.svelte',
])

const QUESTIONS = new Set(['mobileShell', 'isWeb', 'inShell'])

const imports = (text) =>
  [...text.matchAll(/import\s+(?:type\s+)?\{([^}]*)\}\s*from/g)].some((m) =>
    m[1].split(',').some((name) => QUESTIONS.has(name.trim().split(/\s+as\s+/)[0])),
  )

const found = new Set(
  readdirSync(components, { recursive: true })
    .map((f) => join(components, f))
    .filter((f) => /\.(svelte|ts)$/.test(f) && imports(readFileSync(f, 'utf8')))
    .map((f) => relative(components, f).replaceAll('\\', '/')),
)

for (const file of found) {
  assert.ok(
    ALLOWED.has(file),
    `components/${file} asks what it runs on: use app.can(…), app.vaultHere and its neighbours, meetings.canRecord or handheld() instead`,
  )
}
for (const file of ALLOWED) {
  assert.ok(found.has(file), `components/${file} no longer asks: take it off the list`)
}
console.log(`ok: ${found.size} components still ask what they run on`)

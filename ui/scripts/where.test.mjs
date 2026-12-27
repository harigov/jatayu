// Where the vault is, for every way of looking at one, and what is said where
// a destination cannot be changed (`lib/shell/where.ts`).

import { load, makeCheck, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
  localStorage: true,
  document: true,
  navigator: true,
  location: true,
})

const {
  modules: [w, web],
  close,
} = await load(['/src/lib/shell/where.ts', '/src/lib/web.ts'])
const { check, finish } = makeCheck()

const at = (over = {}) => ({ web: false, mobile: false, remote: false, local: true, ...over })

for (const [name, where, here, long, short] of [
  ['the desktop app', at(), true, 'this computer', 'this computer'],
  ['a shell that does not say', at({ local: undefined }), true, 'this computer', 'this computer'],
  ['a phone with its own vault', at({ mobile: true }), true, 'this phone', 'this phone'],
  [
    'a paired phone',
    at({ mobile: true, remote: true, local: false }),
    false,
    'the computer that holds your vault',
    'that computer',
  ],
  [
    'a window on another computer',
    at({ remote: true }),
    false,
    'the computer that holds your vault',
    'that computer',
  ],
  [
    'a browser',
    at({ web: true, local: false }),
    false,
    'the computer that holds your vault',
    'that computer',
  ],
]) {
  check(`${name}: here`, w.vaultIsHere(where), here)
  check(`${name}: place`, w.vaultPlace(where), long)
  check(`${name}: short`, w.vaultPlaceShort(where), short)
}

const note = (shared, computerShell) =>
  w.destinationNote('Where backups go', { shared, computerShell, lend: 'Lend' })

check(
  'a phone or browser on one person’s vault',
  note(false, false),
  'Where backups go can be changed only on the computer that holds your vault.',
)
check(
  'a computer app on one person’s vault',
  note(false, true),
  'Where backups go can’t be changed from this connection. Change it on that computer, or connect again with its “Connect a computer Jatayu can use” link.',
)
check(
  'a computer app on a shared server',
  note(true, true),
  'Where backups go can’t be changed from this connection. Sign in again and check “Lend”.',
)

// A browser's boot says the vault is elsewhere, and passes on what the
// computer holding it says it can do.
const capabilities = { runPrograms: true, recordMeetings: true, serveOthers: false }
globalThis.fetch = async () =>
  new Response(
    JSON.stringify({
      name: 'Journal',
      protocol: 5,
      signedIn: false,
      mediaToken: null,
      status: null,
      allowUnlock: true,
      capabilities,
    }),
  )
const boot = await web.webInvoke('bootstrap')
check('a browser does not hold the vault', boot.local, false)
check('what the computer can do is its own answer', boot.capabilities, capabilities)

// On a server of several people, the screen lock ends the session and then
// asks for a password alone: whose it is has to have been kept.
const logins = []
globalThis.fetch = async (url, init) => {
  if (String(url).includes('/web/login')) logins.push(JSON.parse(init.body))
  const answer = String(url).includes('/web/login')
    ? { mediaToken: 'm', status: { name: 'Journal', unlocked: true } }
    : { name: 'Journal', protocol: 5, signedIn: false, status: null, multiUser: true }
  return new Response(JSON.stringify(answer))
}
await web.webInvoke('bootstrap')
await web.webInvoke('unlock', { password: 'first', user: 'asha' })
await web.signOut()
await web.webInvoke('verify_password', { password: 'again' })
// Or the event stream it opened keeps this running.
await web.signOut()
check('the name outlives the screen lock', logins, [
  { user: 'asha', password: 'first' },
  { user: 'asha', password: 'again' },
])

await close()
finish()

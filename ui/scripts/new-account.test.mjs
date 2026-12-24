// Adding a mailbox from its address (`src/lib/accounts/new-account.ts`): who
// runs it, what is cleaned off a pasted password, and the record that is
// saved. A wrong guess here sends somebody to the wrong company's page, and a
// wrong record grants what nobody was asked about.

import { load, makeCheck } from './harness.mjs'

const {
  modules: [a],
  close,
} = await load(['/src/lib/accounts/new-account.ts'])
const { check, finish } = makeCheck()

check('gmail', a.providerOf(' Alma@GMail.com '), 'google')
check('icloud', a.providerOf('alma@me.com'), 'iCloud')
check('yahoo elsewhere', a.providerOf('alma@yahoo.co.uk'), 'yahoo')
check('outlook elsewhere', a.providerOf('alma@hotmail.de'), 'microsoft')
check('a company’s own domain says nothing', a.providerOf('alma@studio.example'), null)
check('a name that only starts the same', a.providerOf('alma@outlooks.example'), null)
check('not an address', ['alma', 'alma@studio', 'a b@c.de', ''].map(a.isAddress), [
  false,
  false,
  false,
  false,
])
check('an address', a.isAddress(' alma@studio.example '), true)

// The spaces Google shows an app password with are for reading.
check('google', a.cleanPassword('google', ' abcd efgh ijkl mnop '), 'abcdefghijklmnop')
check('anybody else’s is as typed', a.cleanPassword('custom', ' two words '), 'two words')

const preset = (provider, more = {}) => ({
  provider,
  imap: { host: 'imap.example', port: 993, security: 'tls' },
  smtp: { host: 'smtp.example', port: 465, security: 'tls' },
  caldav: 'https://caldav.example',
  oauth: { authUrl: 'https://auth.example', tokenUrl: 'https://token.example' },
  ...more,
})
const base = {
  id: 'a1',
  address: ' alma@studio.example ',
  name: 'Alma',
  now: '2026-01-02T00:00:00Z',
  services: { mail: true, calendar: true },
}

// A Google app password opens mail and nothing else, so no calendar is promised.
check(
  'a password and calendars',
  ['google', 'microsoft', 'iCloud', 'fastmail'].map(
    (p) => a.passwordAccount({ ...base, preset: preset(p) }).services.calendar,
  ),
  [false, false, true, true],
)
check(
  'no calendar address, no calendar',
  a.passwordAccount({ ...base, preset: preset('custom', { caldav: null }) }).services.calendar,
  false,
)

const made = a.passwordAccount({ ...base, preset: preset('iCloud') })
check('address', made.address, 'alma@studio.example')
check('who the mail says it is from', made.identities, [
  { name: 'Alma', address: 'alma@studio.example', signatureHtml: '' },
])
check(
  'no name, no identity',
  a.passwordAccount({ ...base, name: ' ', preset: preset('iCloud') }).identities,
  [],
)

const none = (access) => Object.values(access).every((v) => v === false)
check('nothing is granted by connecting', none(made.assistantAccess) && none(made.mcpAccess), true)
check('nor any provider agreed to', made.assistantProviderAcknowledged, null)

const yes = a.allowed(made, 'OpenRouter')
check('agreed to by name', yes.assistantProviderAcknowledged, 'OpenRouter')
check('reading is allowed', yes.assistantAccess.read, true)
check('sending is not', yes.assistantAccess.send, false)
check('drafting ahead is a choice of its own', yes.mailAi.autoDraft, false)
check('other AI tools still get nothing', none(yes.mcpAccess), true)

// Setup can be gone through again, with another provider: what somebody turned
// off since stays off, and only whose models may read it changes.
const picky = {
  ...yes,
  assistantProviderAcknowledged: null,
  assistantAccess: { ...yes.assistantAccess, remove: false, archive: false },
  mailAi: { ...yes.mailAi, categorize: false },
}
const again = a.allowed(picky, 'Google')
check('a second yes names the new provider', again.assistantProviderAcknowledged, 'Google')
check('and grants nothing that was taken away', again.assistantAccess, picky.assistantAccess)
check('nor turns a switch back on', again.mailAi, picky.mailAi)

const oauth = a.oauthAccount({
  ...base,
  preset: preset('microsoft'),
  clientId: 'id',
  scopes: ['mail'],
})
check('signed in on the provider’s page', oauth.auth, {
  type: 'oAuth',
  clientId: 'id',
  authUrl: 'https://auth.example',
  tokenUrl: 'https://token.example',
  scopes: ['mail'],
})
check('and its calendar with it', oauth.services.calendar, true)

for (const [provider, guide] of Object.entries(a.APP_PASSWORDS)) {
  check(`${provider}: opens a page`, /^https:\/\//.test(guide.page), true)
  check(
    `${provider}: says what to do there`,
    guide.steps.length > 0 && guide.first.length > 0,
    true,
  )
}

await close()
finish('new-account')

// `lib/phone/phone-notify-text.ts`: the words and small rules of the phone's
// notification settings -- the one line saying how they stand, why a phone is
// not reached, what to take from an Apple key file, and what the routines'
// "Your phone" choice needs to know.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/phone/phone-notify-text.ts')
const {
  stateLine,
  switchedOn,
  notReachedWhy,
  kindLabel,
  mayOffer,
  cleanAppleId,
  isAppleId,
  keyIdFromFileName,
  keyLine,
  looksLikeKey,
  phoneDelivery,
  previewChoices,
  previewShown,
  wantsKey,
} = module

const status = (extra = {}) => ({
  supported: true,
  push: true,
  permission: 'granted',
  on: true,
  registered: true,
  problem: null,
  own: false,
  ...extra,
})

// ── the line ──
assert.equal(stateLine(status(), true, true), 'Allowed.')
assert.equal(
  stateLine(status({ permission: 'denied' }), true, true),
  'Turn them on in iOS Settings → Notifications → Jatayu.',
)
assert.match(stateLine(status({ permission: 'denied' }), false, null), /Android Settings/)
assert.equal(
  stateLine(status(), true, false),
  'Allowed. Waiting for your Apple push key, below.',
  'allowed, but no key to send with',
)
assert.equal(stateLine(status(), true, null), 'Allowed.', 'the key is not known yet: no complaint')
assert.equal(stateLine(status({ problem: 'No network.' }), true, true), 'No network.')
assert.equal(
  stateLine(status({ permission: 'denied', problem: 'No network.' }), true, true),
  'Turn them on in iOS Settings → Notifications → Jatayu.',
  'the refusal is what to fix first',
)
assert.equal(stateLine(status({ on: false }), true, true), 'Off.')
assert.equal(stateLine(status({ permission: 'ask' }), true, true), 'Not allowed yet.')
assert.equal(
  stateLine(status({ supported: false }), true, true),
  'This phone can’t show notifications.',
)
assert.equal(
  stateLine(status({ push: false }), false, null),
  'Allowed while the app is open.',
  'Android: no push to a closed app',
)
assert.match(stateLine(status({ registered: false }), true, true), /doesn’t know this phone/)

assert.equal(
  stateLine(status({ own: true, push: false, registered: false }), false, null),
  'Allowed.',
  'its own vault: the phone reminds itself',
)

assert.ok(switchedOn(status()))
assert.ok(!switchedOn(status({ on: false })))
assert.ok(!switchedOn(status({ permission: 'denied' })), 'refused is not on, whatever was chosen')

// ── the list ──
const app = { kind: 'app', reachable: false }
assert.equal(notReachedWhy(app, false), 'Needs your Apple push key')
assert.equal(notReachedWhy(app, true), 'Not answering')
assert.equal(notReachedWhy(app, null), 'Not answering', 'no news about the key: do not blame it')
assert.equal(notReachedWhy({ kind: 'app', reachable: true }, false), null)
assert.equal(
  notReachedWhy({ kind: 'web', reachable: false }, false),
  null,
  'a browser has no Apple key',
)
assert.equal(kindLabel({ kind: 'app' }), 'The app')
assert.equal(kindLabel({ kind: 'web' }), 'Browser')
assert.equal(kindLabel({ kind: 'android' }), 'The app')
assert.equal(notReachedWhy({ kind: 'android', reachable: false }, false), 'Not answering')
assert.ok(!wantsKey([{ id: 'd', kind: 'android' }], null, false), 'no Apple key for an Android')
assert.ok(mayOffer('ask', true))
assert.ok(!mayOffer('ask', false))
assert.ok(!mayOffer('denied', true), 'never offered what the system already refused')
assert.ok(!mayOffer('granted', true))

// ── the key ──
assert.equal(keyIdFromFileName('AuthKey_ABCDE12345.p8'), 'ABCDE12345')
assert.equal(keyIdFromFileName('AuthKey_abcde12345.p8'), 'ABCDE12345')
assert.equal(keyIdFromFileName('AuthKey_ABCDE12345 (1).p8'), 'ABCDE12345', 'a second download')
assert.equal(keyIdFromFileName('key.p8'), '')
assert.equal(keyIdFromFileName('AuthKey_SHORT.p8'), '')
assert.equal(keyIdFromFileName('AuthKey_ABCDE12345.pem'), '')
assert.equal(cleanAppleId('  abcde12345 '), 'ABCDE12345')
assert.ok(isAppleId(' abcde12345 '))
assert.ok(!isAppleId('ABCDE1234'))
assert.ok(!isAppleId('ABCDE1234!'))
assert.equal(
  keyLine({ keyId: 'ABCDE12345', teamId: 'XYZ1234567' }),
  'Key ABCDE12345, team XYZ1234567',
)

const body = 'MIGTAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBHkwdwIBAQQg'.repeat(4)
assert.ok(looksLikeKey(`-----BEGIN PRIVATE KEY-----\n${body}\n-----END PRIVATE KEY-----\n`))
assert.ok(looksLikeKey(body), 'the bare base64 too')
assert.ok(!looksLikeKey(''))
assert.ok(!looksLikeKey('hello world, this is not a key'))
assert.ok(!looksLikeKey('-----BEGIN PRIVATE KEY-----\nshort\n-----END PRIVATE KEY-----'))

// ── where a routine's result can go ──
const web = { kind: 'web', reachable: true }
assert.deepEqual(phoneDelivery([], false), { offer: false, reached: false })
assert.deepEqual(phoneDelivery([web], false), { offer: true, reached: true }, 'a browser alone')
assert.deepEqual(
  phoneDelivery([app], false),
  { offer: true, reached: false },
  'an app waiting for its key',
)
assert.deepEqual(phoneDelivery([{ kind: 'app', reachable: true }], false), {
  offer: true,
  reached: true,
})
assert.deepEqual(
  phoneDelivery([], true),
  { offer: true, reached: false },
  'already chosen stays offered',
)

// ── what they show ──
assert.deepEqual(
  previewChoices().map((c) => c.value),
  ['full', 'careful', 'hidden'],
)
assert.equal(
  previewChoices().at(-1).label,
  'Only “Something new in Jatayu”',
  'the choice names what the phone will say',
)
assert.equal(previewShown('careful'), 'careful')
assert.equal(previewShown('hidden'), 'hidden')
assert.equal(previewShown(undefined), 'careful', 'an older computer says nothing')

// ── the relay, which needs no key ──
const iphone = { push: true, relayed: true, phone: 'a' }
assert.equal(stateLine(status({ relayed: true }), true, false), 'Allowed.')
assert.equal(notReachedWhy({ ...app, relayed: true }, false), 'Not answering')
assert.equal(notReachedWhy({ ...app, newPass: true }, false), 'Open Jatayu on that phone')
assert.ok(!wantsKey([{ id: 'a', kind: 'app', relayed: true }], null, false))
assert.ok(!wantsKey([{ id: 'a', kind: 'app' }], iphone, false), 'this phone will get a pass')
assert.ok(wantsKey([{ id: 'b', kind: 'app' }], iphone, false), 'another app without one')
assert.ok(wantsKey([], { push: true, relayed: false, phone: null }, false))
assert.ok(!wantsKey([{ id: 'w', kind: 'web' }], null, false))
assert.ok(wantsKey([], iphone, true), 'a saved key can be changed')

// The card promises a closed app only where one can be reached.
assert.match(module.offerLine(true, false), /even when the app is closed/)
assert.match(module.offerLine(true, true), /while Jatayu is open/)
assert.match(module.offerLine(false, false), /while Jatayu is running/)

await close()
console.log('phone-notify: all checks passed')

// `lib/shell/open-address.ts`: the address a notification opens the app on. It
// comes from outside the page, so what matters is what it refuses: another
// site, another scheme, an id that is not shaped like one.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/shell/open-address.ts')
const { openedBy, withoutOpening, hasOpening, addressForKey } = module

const BASE = 'tauri://localhost'
const WEB = 'https://home.tailnet.ts.net:7400'

// A notice, a conversation, a call with and without the web app's token.
assert.deepEqual(openedBy('/?notice=0194abc-def', BASE), { notice: '0194abc-def' })
assert.deepEqual(openedBy('/?conversation=c_1', BASE), { conversation: 'c_1' })
assert.deepEqual(openedBy('/?app=mail', BASE), { app: 'mail' })
assert.deepEqual(openedBy('/?call=0a1b2c', BASE), { call: { id: '0a1b2c', token: null } })
assert.deepEqual(openedBy('/?call=0a1b2c&token=s3cret-_x', BASE), {
  call: { id: '0a1b2c', token: 's3cret-_x' },
})
assert.deepEqual(
  openedBy(`${WEB}/?notice=n1`, WEB),
  { notice: 'n1' },
  "the page's own full address",
)
assert.deepEqual(openedBy('?notice=n1', WEB), { notice: 'n1' }, 'a bare query')

// A call wins over the rest, as the card is the urgent thing.
assert.deepEqual(openedBy('/?notice=n1&call=c1', BASE), { call: { id: 'c1', token: null } })

// Nothing to open.
assert.equal(openedBy('/', BASE), null)
assert.equal(openedBy('/?other=1', BASE), null)
assert.equal(openedBy('/?notice=', BASE), null)

// Only this page's own: never another site, scheme or host.
assert.equal(openedBy('https://evil.example/?notice=n1', WEB), null)
assert.equal(openedBy('//evil.example/?notice=n1', WEB), null)
assert.equal(
  openedBy('/\\evil.example/?notice=n1', WEB)?.notice,
  undefined,
  'a backslash host is not this page',
)
assert.equal(openedBy('javascript:alert(1)', WEB), null)
assert.equal(
  openedBy('http://home.tailnet.ts.net:7400/?notice=n1', WEB),
  null,
  'not the same origin',
)

// Ids are held to the shape ids have.
assert.equal(openedBy('/?notice=a/b', BASE), null)
assert.equal(openedBy('/?notice=' + 'x'.repeat(101), BASE), null)
assert.equal(openedBy('/?conversation=<script>', BASE), null)
assert.equal(openedBy('/?app=../mail', BASE), null)
assert.equal(openedBy('/?call=c1&token=a b', BASE), null, 'a token that is not one')

// A notification the app posts itself goes where its key says.
assert.equal(addressForKey('notice:0194abc'), '/?notice=0194abc')
assert.equal(addressForKey('mail-new:42'), '/?app=mail')
assert.equal(addressForKey('reminder:t1'), '/?app=todo')
assert.equal(addressForKey('job:j1'), '/?app=assistant')
assert.equal(addressForKey('calendars'), '/?app=calendar')
assert.equal(addressForKey('practice:i1'), '/?app=practice&item=i1')
assert.deepEqual(openedBy('/?app=practice&item=i1', BASE), { app: 'practice', item: 'i1' })
assert.deepEqual(openedBy('/?app=mail&item=i1', BASE), { app: 'mail' }, 'no other app takes one')
assert.equal(withoutOpening('?app=practice&item=i1'), '')
for (const nowhere of [null, '', 'timer:1', 'constructor:x', 'notice:a/b'])
  assert.equal(addressForKey(nowhere), null, String(nowhere))

// The page's own address afterwards.
assert.equal(withoutOpening('?notice=n1'), '')
assert.equal(withoutOpening('?call=c&token=t&mobile=1'), '?mobile=1')
assert.equal(withoutOpening('?app=mail&mobile=1'), '?mobile=1')
assert.equal(withoutOpening(''), '')
assert.ok(hasOpening('?notice=n1'))
assert.ok(hasOpening('?x=1&conversation=c'))
assert.ok(hasOpening('?app=mail'))
assert.ok(!hasOpening('?x=1'))

await close()
console.log('open-address: all checks passed')

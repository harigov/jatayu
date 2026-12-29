// `lib/shell/open-address.ts`: the address a notification opens the app on. It
// comes from outside the page, so what matters is what it refuses: another
// site, another scheme, an id that is not shaped like one. And what each
// notification's key is turned into, for what the page posts itself.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/shell/open-address.ts')
const { openedBy, withoutOpening, hasOpening, addressForKey, RECENT } = module

const BASE = 'tauri://localhost'
const WEB = 'https://home.tailnet.ts.net:7400'

// A notice, a conversation, a call with and without the web app's token.
assert.deepEqual(openedBy('/?notice=0194abc-def', BASE), { notice: '0194abc-def' })
assert.deepEqual(openedBy('/?conversation=c_1', BASE), { conversation: 'c_1' })
assert.deepEqual(openedBy('/?app=mail', BASE), { app: 'mail' })
assert.deepEqual(openedBy('/?sessions=1', BASE), { sessions: true })
assert.equal(openedBy('/?sessions=all', BASE), null)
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

// The notice the notification was about rides beside what is opened, when it
// is shaped like an id, and opens nothing by itself.
assert.deepEqual(openedBy('/?app=todo&item=t1&from=n_1', BASE), {
  app: 'todo',
  item: 't1',
  from: 'n_1',
})
assert.deepEqual(openedBy('/?conversation=c_1&from=n1', BASE), {
  conversation: 'c_1',
  from: 'n1',
})
assert.deepEqual(openedBy('/?settings=money&from=n1', BASE), {
  settings: { tab: 'money', part: null },
  from: 'n1',
})
assert.deepEqual(openedBy('/?app=mail&from=a/b', BASE), { app: 'mail' })
assert.deepEqual(openedBy('/?app=mail&from=', BASE), { app: 'mail' })
assert.equal(openedBy('/?from=n1', BASE), null)
assert.equal(withoutOpening('?app=todo&item=t&from=n1&mobile=1'), '?mobile=1')
assert.ok(!hasOpening('?from=n1'))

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

// A notification the app posts itself goes where its key says: the same table
// the computer's own side is tested against.
const rows = JSON.parse(
  readFileSync(
    new URL('../../crates/jatayu-core/tests/fixtures/notice_addresses.json', import.meta.url),
    'utf8',
  ),
)
assert.ok(rows.length > 30)
for (const { key, domain, address } of rows) {
  assert.equal(addressForKey(key, domain), address, `${key} in ${domain}`)
  if (address) assert.ok(openedBy(address, BASE), `${address} opens something`)
}
for (const nowhere of [null, '', 'timer:1', 'constructor:x', 'notice:'])
  assert.equal(addressForKey(nowhere), null, String(nowhere))
assert.equal(addressForKey(null, 'constructor'), null)
assert.equal(addressForKey(`event-new:cal:${'x'.repeat(600)}`), '/?app=calendar')

// A record, in whatever app.
assert.deepEqual(openedBy('/?app=mail&item=message%3Am1', BASE), {
  app: 'mail',
  item: 'message:m1',
})
assert.deepEqual(openedBy('/?app=calendar&item=uid%3Ac%3Aa%2Fb%20c%40d', BASE), {
  app: 'calendar',
  item: 'uid:c:a/b c@d',
})
assert.deepEqual(openedBy('/?app=todo&item=a%0Ab', BASE), { app: 'todo' }, 'a control character')
assert.deepEqual(openedBy(`/?app=todo&item=${'x'.repeat(301)}`, BASE), { app: 'todo' })

// A page of Settings, and only one there is.
assert.deepEqual(openedBy(RECENT, BASE), { settings: { tab: 'activity', part: 'recent' } })
for (const part of ['row:a1', 'notice:n1'])
  assert.deepEqual(openedBy(`/?settings=activity&part=${part}`, BASE), {
    settings: { tab: 'activity', part },
  })
assert.deepEqual(openedBy('/?settings=money', BASE), { settings: { tab: 'money', part: null } })
assert.deepEqual(openedBy('/?settings=money&part=a/b', BASE), {
  settings: { tab: 'money', part: null },
})
assert.equal(openedBy('/?settings=nonsense', BASE), null)
assert.equal(withoutOpening('?app=todo&item=t&mobile=1'), '?mobile=1')
assert.equal(withoutOpening('?settings=activity&part=recent'), '')
assert.ok(hasOpening('?settings=backup'))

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

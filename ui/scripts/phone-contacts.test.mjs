// The contacts already on a phone (`src/lib/phone/phone-contacts.svelte.ts`):
// that looking asks nothing, that turning it on brings them once, that turning
// it off keeps the cards unless asked, and who is offered to be given a circle.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { load, stubBrowser } from './harness.mjs'

stubBrowser({
  window: globalThis,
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
  location: new URL('http://localhost/?unlocked=1&mobile&ios'),
})
globalThis.addEventListener = () => {}
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US' },
  configurable: true,
})

const {
  modules: [
    { PhoneContacts, phoneContacts },
    { unchosen, personLine, personMatches, circleOptions },
    { api },
    { app },
    { onboarding },
  ],
  close,
} = await load(
  [
    '/src/lib/phone/phone-contacts.svelte.ts',
    '/src/lib/library/keepintouch.ts',
    '/src/lib/api.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/onboarding/onboarding.svelte.ts',
  ],
  { svelte: true },
)

const shelf = (await api.kinds()).find((k) => k.slug === 'contact')
const people = () => api.items({ kindId: shelf.id, limit: null })
const fromPhone = async () => (await people()).filter((i) => i.source === 'phone')
const before = (await people()).length

// Looking asks nothing; turning it on asks, and brings them.
{
  const contacts = new PhoneContacts()
  await contacts.load()
  assert.equal(contacts.available, true)
  assert.equal(contacts.status.access, 'ask')
  assert.equal(contacts.status.on, false)
  assert.equal((await fromPhone()).length, 0)
  assert.equal(await contacts.turnOn(), true)
  assert.equal(contacts.status.access, 'granted')
  assert.equal(contacts.status.on, true)
  assert.equal(contacts.status.count, 5)
  assert.ok(contacts.status.lastAt)
  assert.equal((await people()).length, before + 5)

  assert.equal(await contacts.turnOff(false), true)
  assert.equal(contacts.status.on, false)
  assert.equal((await fromPhone()).length, 5, 'the cards stay')
  assert.equal(await contacts.turnOn(), true)
  assert.equal((await fromPhone()).length, 5, 'and nobody comes twice')

  const [kept] = await fromPhone()
  await api.saveItems([{ ...kept, facts: { ...kept.facts, circle: 'Close' } }])
  assert.equal(await contacts.turnOff(true), true)
  assert.deepEqual(
    (await fromPhone()).map((i) => i.id),
    [kept.id],
    'only somebody given a circle is left',
  )
}

// A phone that says no is left off, and says why when something fails.
{
  const real = { ...api }
  const contacts = new PhoneContacts()
  let kept = 0
  const no = { available: true, access: 'ask', on: false, count: 0 }
  api.phoneContacts = async () => no
  api.phoneContactsAllow = async () => ({ ...no, access: 'denied' })
  api.phoneContactsKeep = async () => {
    kept += 1
    return no
  }
  await contacts.load()
  assert.equal(await contacts.turnOn(), false)
  assert.equal(contacts.status.access, 'denied')
  assert.equal(kept, 0)
  api.phoneContacts = async () => {
    throw new Error('refused')
  }
  await contacts.load()
  assert.match(contacts.error, /refused/i)
  Object.assign(api, real)
}

// Asking for them turns Library on, where they go, and says so; and setup on a
// phone has the accounts screen for them alone.
{
  app.status = await api.status()
  app.setup = { done: [], skipped: [], appsOff: ['library', 'mail', 'calendar'] }
  const step = onboarding.shown.find((s) => s.id === 'accounts')
  assert.equal(step?.todo, 'Add your contacts')
  await phoneContacts.load()
  assert.equal(await phoneContacts.turnOn(), true)
  assert.equal(onboarding.isAppOff('library'), false)
  assert.equal(phoneContacts.turnedOnLibrary, true)
}

// A shelf made again is the one a vault is given: the same fields, in the same
// order, as `contacts_kind` in Rust.
{
  const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8')
  const rust = read('../../crates/jatayu-core/src/library.rs')
  const body = (name) => rust.slice(rust.indexOf(`fn ${name}()`)).split('\n}\n')[0]
  const labelsIn = (code) => [...code.matchAll(/FieldDef::new\([^,]+, "([^"]+)"/g)].map((m) => m[1])
  const seeded = body('contacts_kind')
    .split('\n')
    .flatMap((line) => {
      const helper = /^\s+(\w+_field)\(\),$/.exec(line)?.[1]
      return labelsIn(helper ? body(helper) : line)
    })
  const here = read('../src/lib/phone/phone-contacts.svelte.ts')
  const again = [...here.matchAll(/^\s+field\('\w+', '([^']+)'/gm)].map((m) => m[1])
  assert.equal(seeded.length, 12)
  assert.deepEqual(again, seeded)
}

// Who is offered a circle: nobody who has one, or days, or was given up on.
{
  const person = (title, facts = {}, status = 'active') => ({ title, facts, status })
  const list = [
    person('Zed'),
    person('Ada', { circle: 'Close' }),
    person('Bea', { every_days: '0' }),
    person('Cal', {}, 'abandoned'),
    person('Amy', { circle: '  ' }),
  ]
  assert.deepEqual(
    unchosen(list).map((p) => p.title),
    ['Amy', 'Zed'],
  )
  assert.equal(personLine(person('x', { company: 'Fern', email: 'a@b.c' })), 'Fern')
  assert.equal(personLine(person('x', { email: 'a@b.c, d@e.f', phone: '1' })), 'a@b.c')
  assert.equal(personLine(person('x', { phone: '+1 555' })), '+1 555')
  assert.equal(personLine(person('x')), '')
  assert.ok(personMatches(person('Jonah', { company: 'Fern & Co' }), ' fern '))
  assert.ok(!personMatches(person('Jonah'), 'amy'))
  assert.equal(circleOptions([{ name: 'Close', everyDays: 30 }])[0].label, 'Close (every 30 days)')
  assert.equal(circleOptions([]).length, 3)
}

await close()
console.log('ok — phone contacts')

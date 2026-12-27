// The calendars already on an iPhone (`src/lib/phone/phone-calendars.svelte.ts`):
// what is checked before anybody says anything, that only the chosen ones come,
// and that an account added later takes the place of the phone's copy.

import assert from 'node:assert/strict'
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
  modules: [{ PhoneCalendarPicker, firstChoice, byAccount }, { Mailbox }, { api }, { onboarding }],
  close,
} = await load(
  [
    '/src/lib/phone/phone-calendars.svelte.ts',
    '/src/lib/accounts/mailbox.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/onboarding/onboarding.svelte.ts',
  ],
  { svelte: true },
)

const offered = [
  { id: '1', name: 'Family', account: 'iCloud', kind: 'own' },
  { id: '2', name: 'Work', account: 'Exchange', kind: 'own' },
  { id: '3', name: 'Holidays', account: 'iCloud', kind: 'subscribed' },
  { id: '4', name: 'Birthdays', account: 'Other', kind: 'birthdays' },
]
assert.deepEqual(firstChoice(offered, []), ['1', '2', '3'], 'all but the birthdays')
assert.deepEqual(
  firstChoice(offered, [
    { name: 'work ', origin: { type: 'account' } },
    { name: 'Family', origin: { type: 'device' } },
  ]),
  ['1', '3'],
  'nor one that is here another way; a phone’s own is not another way',
)
assert.deepEqual(
  byAccount(offered).map((g) => [g.account, g.calendars.map((c) => c.id)]),
  [
    ['iCloud', ['1', '3']],
    ['Exchange', ['2']],
    ['Other', ['4']],
  ],
)

const fromPhone = async () =>
  (await api.calendars()).filter((c) => c.origin.type === 'device').map((c) => c.name)

// Looking asks nothing; allowing shows the list; saving brings what is checked.
{
  const picker = new PhoneCalendarPicker()
  assert.equal(picker.available, false, 'nothing is offered until the phone has said')
  await picker.load()
  assert.equal(picker.available, true)
  assert.equal(picker.status.access, 'ask')
  assert.deepEqual(picker.checked, [])
  assert.equal(await picker.allow(), true)
  assert.equal(picker.status.access, 'granted')
  assert.ok(picker.checked.length > 0)
  assert.ok(!picker.checked.includes('ek-bday'))
  picker.checked = ['ek-home', 'ek-gmail']
  assert.equal(await picker.save(), true)
  assert.deepEqual(await fromPhone(), ['Family', 'Climbing'])
  picker.toggle('ek-home')
  assert.equal(await picker.save(), true)
  assert.deepEqual(await fromPhone(), ['Climbing'], 'one unchecked is taken away')
  picker.toggle('ek-home')
  assert.equal(await picker.save(), true)
}

// Signing in to the account itself brings the same calendar, which can be
// changed: the phone's copy goes, and only when its own calendar came.
{
  const real = { ...api }
  const box = new Mailbox({ mail: true, calendar: true })
  box.address = 'alma@icloud.com'
  box.choose('iCloud')
  api.listAccountCalendars = async () => [
    { remoteId: 'climbing', name: 'Climbing', subscribed: false },
    { remoteId: 'family', name: 'Family', subscribed: false },
  ]
  api.subscribeAccountCalendar = async () => {
    throw new Error('refused')
  }
  await box.bringCalendars()
  assert.deepEqual((await fromPhone()).sort(), ['Climbing', 'Family'], 'nothing came, nothing goes')
  api.subscribeAccountCalendar = async () => ({})
  await box.bringCalendars()
  assert.deepEqual(await fromPhone(), ['Climbing'], 'Gmail’s Climbing is not iCloud’s')
  Object.assign(api, real)
}

// Only a copy that is surely this account's goes: each of these would take
// somebody else's events with it.
{
  const real = { ...api }
  const copy = (id, account, provider, name = 'Calendar') => ({
    id,
    name,
    provider,
    origin: { type: 'device', device: 'd', remoteId: id, account },
  })
  const gone = async (address, provider, here) => {
    const taken = []
    const box = new Mailbox({ mail: true, calendar: true })
    box.address = address
    box.choose(provider)
    api.calendars = async () => here
    api.listAccountCalendars = async () => [{ remoteId: 'r', name: 'Calendar', subscribed: false }]
    api.subscribeAccountCalendar = async () => ({})
    api.deleteCalendar = async (id) => void taken.push(id)
    // An app password would leave Google's calendars for later.
    Object.defineProperty(box, 'calendarLeft', { value: false })
    await box.bringCalendars()
    return taken
  }
  const at = 'alma@icloud.com'
  assert.deepEqual(await gone(at, 'iCloud', [copy('a', 'iCloud', 'apple')]), ['a'])
  assert.deepEqual(await gone(at, 'iCloud', [copy('a', 'Alma@iCloud.com ', 'apple')]), ['a'])
  assert.deepEqual(await gone(at, 'iCloud', [copy('a', 'sam@icloud.com', 'apple')]), [])
  assert.deepEqual(await gone(at, 'iCloud', [copy('a', 'On My iPhone', 'apple')]), [])
  const two = [copy('a', 'iCloud', 'apple'), copy('b', 'iCloud', 'apple')]
  assert.deepEqual(await gone(at, 'iCloud', two), [], 'two of one name')
  const work = 'alma@work.example'
  assert.deepEqual(await gone(work, 'microsoft', [copy('a', 'Exchange', 'outlook')]), [])
  assert.deepEqual(await gone(work, 'microsoft', [copy('a', work, 'outlook')]), ['a'])
  Object.assign(api, real)
}

// A choice that was kept is saved, whatever one calendar then said.
{
  const real = { ...api }
  const picker = new PhoneCalendarPicker()
  await picker.load()
  const status = { ...picker.status, lastError: '“Work” isn’t on this iPhone any more' }
  api.phoneCalendarsChoose = async () => status
  assert.equal(await picker.save(), true)
  assert.equal(picker.error, null)
  api.phoneCalendarsChoose = async () => {
    throw new Error('refused')
  }
  assert.equal(await picker.save(), false)
  assert.match(picker.error, /refused/i)
  Object.assign(api, real)
}

// Calendars chosen with Calendar turned off turn it on, or there would be
// nowhere to see them.
{
  const picker = new PhoneCalendarPicker()
  await picker.load()
  await onboarding.setAppOff('calendar', true)
  assert.equal(await picker.save(), true)
  assert.equal(onboarding.isAppOff('calendar'), false)
  assert.equal(picker.turnedOnCalendar, true)
}

await close()
console.log('ok — phone calendars')

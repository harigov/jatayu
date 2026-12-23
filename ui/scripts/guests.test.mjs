// Which people at an event can be written to (`lib/calendar/guests.ts`).
import { load, makeCheck } from './harness.mjs'

const { check, finish } = makeCheck()
const { module: m, close } = await load('/src/lib/calendar/guests.ts')

const emails = (g) => g.map((x) => x.email)

// Every shape of attendee, the organiser first, each person once.
{
  const got = m.guestsWithAddress({
    organizer: 'Org Aniser <ORG@x.com>',
    attendees: [
      'Ann Lee <ann@x.com>',
      'mailto:bob@y.org',
      'cy@z.net',
      'Dee Without Address',
      '"Org Aniser" <org@x.com>',
      'ANN@x.com',
    ],
  })
  check('every shape, once each', emails(got), ['org@x.com', 'ann@x.com', 'bob@y.org', 'cy@z.net'])
  check('a name where there was one', [got[1].name, got[2].name], ['Ann Lee', 'bob@y.org'])
}

// Not the person themself, not rooms, not those who declined.
check(
  'left out: me, rooms, declined',
  emails(
    m.guestsWithAddress(
      {
        attendees: [
          'Me <me@home.org>',
          'room@resource.calendar.google.com',
          'Family <family0123@group.calendar.google.com>',
          'Ann <ann@x.com>',
          'No <no@x.com>',
        ],
        guests: [
          { email: 'no@x.com', name: 'No', response: 'declined' },
          { email: 'Yes@x.com', name: 'Yes', response: 'accepted' },
        ],
      },
      ['ME@home.org'],
    ),
  ),
  ['ann@x.com', 'yes@x.com'],
)

// A name found later improves an address-only sighting.
check(
  'a later name replaces a bare address',
  m.guestsWithAddress({
    attendees: ['ann@x.com'],
    guests: [{ email: 'ann@x.com', name: 'Ann Lee' }],
  }),
  [{ name: 'Ann Lee', email: 'ann@x.com' }],
)

check(
  'nobody with an address',
  m.guestsWithAddress({ attendees: ['Just A Name'], organizer: 'Somebody' }),
  [],
)
check('an empty event', m.guestsWithAddress({}), [])
check(
  'pasteable',
  m.addressList(m.guestsWithAddress({ attendees: ['A <a@x.com>', 'b@y.org'] })),
  'a@x.com, b@y.org',
)

check(
  'an address',
  // The server is the judge of a host with no dot in it.
  ['a@x.com', ' a.b+c@x.co.uk ', 'ann@intranet'].map(m.looksLikeEmail),
  [true, true, true],
)
check(
  'not an address',
  ['a', '@x.com', 'a b@x.com', 'a@x.com, b@y.org', ''].map(m.looksLikeEmail),
  [false, false, false, false, false],
)

await close()
finish('guests')

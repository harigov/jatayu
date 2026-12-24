// The first run's rules (`src/lib/onboarding/first-run.ts`, `more.ts`): the
// apps offered, the town guessed from a time zone, what is written into
// "About you", and which suggestions Home makes afterwards. Each suggestion is
// shown only while it would do something.

import { load, makeCheck } from './harness.mjs'

const {
  modules: [f, m, apps],
  close,
} = await load([
  '/src/lib/onboarding/first-run.ts',
  '/src/lib/onboarding/more.ts',
  '/src/lib/apps.ts',
])
const { check, finish } = makeCheck()

// Every app is offered once, but the three that are always there.
const offered = f.OFFERED.map((o) => o.section)
check('offered once', new Set(offered).size, offered.length)
check(
  'and nothing left out',
  Object.keys(apps.APPS)
    .filter((s) => !offered.includes(s))
    .sort(),
  ['assistant', 'journal', 'overview'],
)

check('a town', f.townOf('America/Los_Angeles'), 'Los Angeles')
check('three deep', f.townOf('America/Argentina/Buenos_Aires'), 'Buenos Aires')
check('no place', ['UTC', 'Etc/GMT+3', '', undefined].map(f.townOf), ['', '', '', ''])

check('sizes', [480_000_000, 1_200_000_000, 1_000_000_000, 1].map(f.aboutBytes), [
  '480 MB',
  '1.2 GB',
  '1 GB',
  '10 MB',
])

const fresh = {
  firstRun: true,
  done: [],
  ai: true,
  phone: false,
  canShare: true,
  local: true,
  feed: true,
  calendar: true,
  briefWritten: false,
  mail: true,
  googleByPassword: true,
  googleCalendar: false,
  outlook: false,
}
const more = (change) => m.moreFor({ ...fresh, ...change })

check('set up before this existed: nothing', more({ firstRun: false }), [])
check('a brief once mail is here', more({ mail: false }).includes('more:brief'), false)
check('no brief without a provider', more({ ai: false }).includes('more:brief'), false)
check('nor an interview', more({ ai: false }).includes('more:interview'), false)
check('google calendar, by its address', more({}).includes('more:google-calendar'), true)
check('not once it is here', more({ googleCalendar: true }).includes('more:google-calendar'), false)
check('outlook only when it was put off', more({}).includes('more:outlook'), false)
const later = { done: [m.WANT_OUTLOOK] }
check('and then it is', more(later).includes('more:outlook'), true)
check('until it is connected', more({ ...later, outlook: true }).includes('more:outlook'), false)
check('a phone does not offer itself', more({ phone: true }).includes('more:phone'), false)
check('a vault elsewhere is backed up there', more({ local: false }).includes('more:backup'), false)
check('done is done', more({ done: Object.keys(m.MORE) }), [])

await close()
finish('first-run')

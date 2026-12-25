// What is filled in from the computer's locale and time zone
// (`src/lib/locale.ts`), and the account's name parted for setup.

import { load, makeCheck } from './harness.mjs'

const {
  modules: [l, f],
  close,
} = await load(['/src/lib/locale.ts', '/src/lib/onboarding/first-run.ts'])
const { check, finish } = makeCheck()

check('the locale names the region', l.region('en-GB', 'Asia/Tokyo'), 'GB')
check('or else the zone does', l.region('en', 'Asia/Calcutta'), 'IN')
check('or nothing does', l.region('en', 'UTC'), '')
check('a bad locale is no region', l.region('', 'Europe/Paris'), 'FR')

check(
  'the currency there',
  [
    l.localCurrency('en-IN', 'UTC'),
    l.localCurrency('de', 'Europe/Zurich'),
    l.localCurrency('pt-BR', 'UTC'),
    l.localCurrency('en', 'Etc/UTC'),
    l.localCurrency('en-AQ', 'Europe/London'),
  ],
  ['INR', 'CHF', 'BRL', 'USD', 'USD'],
)

check(
  'the language, unless it is English',
  ['fr-CA', 'de', 'pt-BR', 'en-US', 'en', '', 'qaa'].map((x) => l.languageName(x)),
  ['French', 'German', 'Portuguese', '', '', '', ''],
)

check('a week ending Saturday and Sunday', l.workingDays('en-US'), [
  'mon',
  'tue',
  'wed',
  'thu',
  'fri',
])
check('a week ending Friday and Saturday', l.workingDays('he-IL'), [
  'mon',
  'tue',
  'wed',
  'thu',
  'sun',
])
check('no locale is Monday to Friday', l.workingDays(''), ['mon', 'tue', 'wed', 'thu', 'fri'])

check('a full name', f.splitName('Alma de la Cruz'), { first: 'Alma', last: 'de la Cruz' })
check('one word is a first name', f.splitName('Prince'), { first: 'Prince', last: '' })
check('none', f.splitName(undefined), { first: '', last: '' })

await close()
finish('locale')

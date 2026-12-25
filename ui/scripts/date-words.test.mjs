// The words a date field and a time field understand (`lib/ui/date-words.ts`).

import { load, makeCheck } from './harness.mjs'

const { module, close } = await load('/src/lib/ui/date-words.ts')
const { dateFromWords, timeFromWords, dayInWords } = module
const { check, finish } = makeCheck()

// A Wednesday.
const TODAY = '2026-11-25'
const day = (s) => dateFromWords(s, TODAY)

for (const [said, iso] of [
  ['today', '2026-11-25'],
  ['Tomorrow', '2026-11-26'],
  ['yesterday', '2026-11-24'],
  ['fri', '2026-11-27'],
  ['this fri', '2026-11-27'],
  ['next fri', '2026-12-04'],
  ['next week', '2026-11-30'],
  ['next month', '2026-12-25'],
  ['weekend', '2026-11-28'],
  ['in 3 days', '2026-11-28'],
  ['2 weeks', '2026-12-09'],
  ['dec 4', '2026-12-04'],
  ['4 December', '2026-12-04'],
  ['Dec 4th', '2026-12-04'],
  ['Dec. 4, 2027', '2027-12-04'],
  // Gone by this year: the next one.
  ['jan 5', '2027-01-05'],
  ['2026-12-31', '2026-12-31'],
  ['feb 30', null],
  ['blue', null],
  ['', null],
])
  check(`"${said}"`, day(said), iso)

// A day that can only be a past one: a birthday, when a sample was taken.
for (const [said, iso] of [
  ['nov 12', '2026-11-12'],
  ['dec 4', '2025-12-04'],
  ['4 dec', '2025-12-04'],
  ['12/4', '2025-12-04'],
  ['fri', '2026-11-20'],
  ['yesterday', '2026-11-24'],
  ['dec 4 2027', '2027-12-04'],
  ['tomorrow', '2026-11-26'],
])
  check(`"${said}", at the latest today`, dateFromWords(said, TODAY, TODAY), iso)

for (const [said, time] of [
  ['9', '09:00'],
  ['9:30', '09:30'],
  ['930', '09:30'],
  ['9pm', '21:00'],
  ['9:15 p.m.', '21:15'],
  ['12am', '00:00'],
  ['12pm', '12:00'],
  ['noon', '12:00'],
  // Nobody types "4" for the middle of the night.
  ['4', '16:00'],
  ['4am', '04:00'],
  ['04:00', '04:00'],
  ['1730', '17:30'],
  ['25', null],
  ['9:75', null],
  ['later', null],
])
  check(`the time "${said}"`, timeFromWords(said), time)

check('a field says today', dayInWords(TODAY, TODAY), 'Today')
check('and tomorrow', dayInWords('2026-11-26', TODAY), 'Tomorrow')
check('and leaves this year out', /2026/.test(dayInWords('2026-12-04', TODAY)), false)
check('but not another', /2027/.test(dayInWords('2027-12-04', TODAY)), true)

finish('date-words')
await close()

// What Sam asks for on Friday and what Jatayu makes of it: said in the rail
// before the walk (friday.mjs) and again at the top of the run's chat on the
// phone (friday-phone.mjs), so the two cannot drift apart.
//
// It is a standing request, because a routine is one: a schedule in the app
// repeats, and there is no run-once (crates/jatayu-core/src/routine.rs). Its
// instructions are Sam's own words, as create_routine asks for ("in their
// words where you have them"), and they are what a run's chat begins with.

import { saturdayBrief } from './opening-data.mjs'

export const ASK =
  'Every Friday at three, read the new proposals in my files, check them against our budget and my calendar, and call me with what you find.'
export const REPLY = 'I’ll call you on Fridays at three.'
export const ROUTINE = {
  name: 'New proposals',
  instructions: ASK,
  at: '15:00',
  days: ['fri'],
  call_me: true,
}

// ── Friday's own day ──────────────────────────────────────────────────────
//
// What the week's brief (opening-data.mjs) said of it: no meetings, the
// invoice to Tinta Press, an overcast sky. Sam's evening is dinner at Rui's.

const RUI = { email: 'rui.costa@example.com', name: 'Rui Costa', response: 'accepted' }
export const FRIDAY_EVENTS = [
  {
    key: 'fri-dinner',
    calendarId: 'c-fastmail-home',
    title: 'Dinner at Rui’s',
    location: 'Príncipe Real',
    start: '2026-12-11T19:30:00Z',
    end: '2026-12-11T22:00:00Z',
    attendees: [RUI],
  },
]
/** By the evening the invoice is sent and gone from the card: this is what is left. */
export const FRIDAY_TASKS = [
  { key: 'wine', title: 'Bring a bottle to Rui’s', dueDate: '2026-12-11', priority: 'low', estimateMinutes: 15 },
]
/** The top bar's next event; the counts beside it change over the day. */
export const FRIDAY_GLANCE = {
  nextEvent: {
    id: 'fri-dinner',
    title: 'Dinner at Rui’s',
    start: FRIDAY_EVENTS[0].start,
    end: FRIDAY_EVENTS[0].end,
    day: '2026-12-11',
    allDay: false,
    color: '#9333ea',
  },
}
export const LISBON_FRIDAY = {
  current: { temperature: 12.2, feelsLike: 11.1, humidity: 78, windSpeed: 11, windGusts: 19, condition: 'overcast', windDirectionCompass: 'W', windDirection: 270 },
  days: [
    { condition: 'overcast', high: 15, low: 10, precipitationChance: 20, precipitation: 0, windMax: 15, windGustsMax: 22, sunrise: '07:45', sunset: '17:16' },
    { condition: 'mainly clear', high: 16, low: 8, precipitationChance: 0, precipitation: 0, windMax: 14, windGustsMax: 21, sunrise: '07:46', sunset: '17:16' },
    { condition: 'partly cloudy', high: 15, low: 9, precipitationChance: 10, precipitation: 0, windMax: 16, windGustsMax: 24, sunrise: '07:47', sunset: '17:16' },
  ],
}

/** Friday's morning brief: Saturday's, with a day of its own in it. */
export function fridayBrief() {
  const brief = saturdayBrief()
  const on = (h, m = 0) => `2026-12-11T${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:00.000Z`
  const [dinner] = FRIDAY_EVENTS
  return {
    ...brief,
    day: '2026-12-11',
    headline: 'Nothing until dinner at Rui’s: time to **send the invoice to Tinta Press** and go through the three proposals.',
    parts: [
      { section: 'schedule', title: 'Your day', body: '- **7:30 pm** Dinner at Rui’s, in Príncipe Real\n\nNothing before it.' },
      { section: 'tasks', title: 'Due today', body: '- **Invoice Tinta Press for chapter four.** About half an hour.' },
      { section: 'weather', title: 'Weather', body: 'Overcast and **15°**, with little chance of rain. The sun sets at quarter past five.' },
    ],
    spoken: 'Good morning, Sam. Nothing until dinner at Rui’s: time to send the invoice to Tinta Press and go through the three proposals.',
    digest: {
      ...brief.digest,
      day: '2026-12-11',
      ahead: '2026-12-11',
      madeAt: on(7),
      events: [
        {
          ...brief.digest.events[0],
          id: 'brief-fri-0',
          title: dinner.title,
          start: dinner.start,
          end: dinner.end,
          location: dinner.location,
          guests: [RUI.name],
        },
      ],
      free: [{ start: on(8), end: on(19, 30), minutes: 690 }],
      due: [{ ...brief.digest.due[0], id: 'brief-task-invoice', title: 'Invoice Tinta Press for chapter four', due: '2026-12-11', priority: 'medium', estimateMinutes: 30 }],
      weather: { ...brief.digest.weather, now: 10, nowCondition: 'Overcast', condition: 'Overcast', high: 15, low: 10, rainChance: 20, wind: 11, gusts: 19, sunrise: '07:45', sunset: '17:16' },
    },
  }
}

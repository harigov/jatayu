// What Sam asks for on Friday and what Jatayu makes of it: said in the rail
// before the walk (friday.mjs) and again at the top of the run's chat on the
// phone (friday-phone.mjs), so the two cannot drift apart.
//
// It is a standing request, because a routine is one: a schedule in the app
// repeats, and there is no run-once (crates/jatayu-core/src/routine.rs). Its
// instructions are Sam's own words, as create_routine asks for ("in their
// words where you have them"), and they are what a run's chat begins with.

export const ASK =
  'Every Friday at three, check new proposals in my files against our budget and calendar, then call me.'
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
// What the top bar says over the Files window: Sam's evening is dinner at Rui's.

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

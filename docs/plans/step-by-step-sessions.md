# Sessions, step by step

December 2026. Built. Follows `goals-and-plans.md` (a plan's sessions),
`health-v2.md` (workouts) and `native-audio-player` in `../mobile.md` (what a
phone shows while it is locked). Where the pane stands, and how a saved one is changed, moved
since: `within-reach.md`.

A goal's plan could say "Tuesday: squat 5×5 @ 80 kg", and then left somebody in the
gym with a line of text. The first request was a workout done set by set. The same
shape turned out to be an evening wind-down, rounds of focus, a weekly review, a list
before a trip, and anything said once: "walk me through descaling the coffee machine".

## The rule

**While somebody is in the middle of something, Jatayu keeps what is next, the clock,
the count, the place and the result.** They do the thing.

Three things are kept apart:

| | What it is | Where |
|---|---|---|
| Saved session | A list worth doing again | `SavedSession`; a workout's is Health's saved workout |
| The doing of it | Which step is current, what the clock says, what was done | `Sitting` |
| What came of it | A workout, an hour, a line, a reading, a task done | Health, the calendar, the journal, trackers, tasks |

"Session" was taken in code by a plan's sessions (`task::Session`), so the doing is a
`Sitting` there. The word is never on screen, where it is a **session**.

What it is not, on purpose: no conditions, no branches, no steps inside steps, and no
step that does something outside by itself. A list with an "if" in it is a program, and
nobody edits a program between sets.

- **Every step ends when you say so.** Only a rest moves on by itself. A timed step
  whose time is up says so and waits.
- **Nothing is logged until it is over.** The old logger saved a workout from its first
  set, and with it marked a goal's session done.
- **No press is refused.** A set done already on the phone, or a step taken away on the
  computer, changes nothing. What was pressed with no signal arrives all at once, and
  one stale press must not hold up the rest.

## Changing only today

Change today sits one tap from the current step: as planned, 25% lighter, fewer sets, any
one weight, one exercise for another, a step taken out. It changes this sitting and never
the saved one.

A day made lighter **by choice** is `eased`, and is not held against the next one. A day
that came up short is a miss. The difference matters because of what goes on the bar next:

| Last time, at the same sets and reps | Next time |
|---|---|
| Every rep made, and the plan says that weight still | Up by the exercise's step (2.5 kg, 5 for a deadlift; 5 and 10 lb) |
| Reps missed | The same again |
| Missed three times running | The same again, and it says so |
| Made lighter by choice | It is looked past, to the day before it |
| The plan says another weight | The plan's: somebody put it there. But never up over a miss |

This is worked out from the workouts each time (`sitting/next.rs`), so there is no second
record of a working weight to disagree with them. Only a barbell goes up by itself: a
dumbbell goes up when somebody picks up the next one.

## Presses, not records

A sitting is written to from several sides at once: the pane, a phone's lock screen, the
assistant. So nobody sends a whole one back. What is sent is an `Act`, with the moment it
was pressed and an id of its own; the vault applies it to the sitting as it is now. Sending
one twice does it once. The higher `rev` of two copies is the newer.

The interface has the same rules in TypeScript (`ui/src/lib/sessions/sitting.ts`), so a
press shows at once with no signal. `crates/jatayu-core/tests/fixtures/sittings.json` is
written by the Rust tests and played through both
(`UPDATE_SITTINGS=1 cargo test --profile checked -p jatayu-core --lib sitting::`).

## Where it shows

- **The pane**, on every page, like the player's: today's, the saved ones, "walk me
  through…", or just a clock. With one under way, its current step. (Since
  `within-reach.md`: Tasks has a Sessions page with these on it, and one opens in the
  right-hand column there. The pane elsewhere holds only the one that is open.)
- **A pill in the top bar**, and on a phone a strip above the bottom bar. The counts in the
  bar give way when there is no room.
- **The lock screen**: the exercise, the weight and the reps, Done, and the rest counting
  down. It was asked whether to show these there, and the answer was yes. A phone set to hide
  what notifications say shows only "Step 3 of 15".
- **Start** on a task, a goal's session, a block of time, a calendar event with the name of
  something saved, and a saved workout in Health.

One clock instead of two: the calendar's timer is a sitting with one step. It used to be kept
in one browser's storage, so a clock started on the computer was not there on the phone.

## The lock screen

The page may be asleep and the app not running, so nothing on the lock screen needs either.
Rust writes out the cards from the current step on, as if Done were pressed at each
(`sitting/cards.rs`). The phone shows the first, and on a press moves to the next by itself and
puts the press in a queue it keeps. The app sends the queue when it next runs, and a press
leaves it only when the vault has answered.

A rest has its own alarm on the phone. On an iPhone the card goes stale at the end of the rest,
and a stale rest shows the next set, since nothing may run then to change it.

## Finishing

The workout is written first and under an id kept from the first try, so that a failure can be
tried again without a second workout. A failure of anything after it is a line in the log: the
set of squats is what somebody would miss. A watch that recorded the same hour takes the sets
onto its own record, and the goal's session follows it there.

Left alone for four hours, a session ends at the last thing pressed in it. The task it was for
is marked done only if every step was. A plain clock is never ended this way.

## Left for later

- Starting the lock-screen card on a phone from the computer. Both phones allow it only by a
  push, which the relay does not carry.
- Warm-up sets worked out by themselves.
- Holding back distracting sites during focus: the browser extension has limits, and joining
  the two is a feature of its own.

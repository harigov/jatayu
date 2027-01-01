# Workouts: warm-ups, stretches, kg and pounds, how it's done, Apple Health

December 2026. Built. Follows `step-by-step-sessions.md` (a workout set by set) and
`health-v2.md` (workouts). The wire shapes are in the code.

Five things asked for after using sessions in a gym:

- Apple Health turned on during strength training and stretching.
- An easy switch between kg and pounds.
- Warm-up sets.
- How each step is done, with videos.
- Stretches as part of a session, with timers.

## Warm-ups

A few light sets on the way to the weight of the day, worked out from that weight
(`sitting/warmup.rs`). Only a barbell exercise that moves more than one joint gets them by
itself: a curl or a dumbbell press gets them only when somebody asks.

| The weight, in empty 20 kg bars | Warm-up sets |
|---|---|
| Up to 1.15 | none |
| Under 1.5 | 1 |
| Under 2.5 | 2 |
| Under 4 | 3 |
| 4 and more | 4 |

They go in even steps from the empty bar (20 kg, or 45 lb) to 80% of the weight, rounded to
plates; a single one is 60%. Five reps at the lightest and up to half the weight, three up
to about 70%, two above. A lift from the floor (deadlift, row, clean, snatch) gets one set
fewer and starts at half the weight, or a bar and a half, since an empty bar lies too low.
Rest after one is a minute at most. A number somebody chose is given, up to six.

**A warm-up says nothing of the sets after it.** What is lifted in one is not carried to the
sets to come, does not count as a try or a miss, moves no weight next time, and is left out
of "done" and of every count of sets. Doing a working set, or going on to one, leaves out the
warm-ups still waiting, and Undo brings those back. They are logged as warm-up sets, which
volume and records already pass over. An exercise added in the middle of a session has none
until somebody asks: by then they are warm.

## kg and pounds

**Lifting has a unit of its own** beside body weight's (`HealthUnits::lifting`; unset, it
follows body weight's). The plates of a gym are often in kilograms where the bathroom scale
is in pounds. The unit beside a set's weight is a button, so it is changed where it is
noticed, and it changes everywhere lifting is shown. A planned weight is not rounded to the
new unit: 60 kg reads 132.3 lb, and + and - go to the next plate (135, 130). Warm-ups still
waiting are rounded to the plates at hand, and there are as many of them as before. Jatayu
can be told it too ("I'll use pounds"): `change_session` takes the unit.

## Stretches

A stretch is a set held for a time: an exercise of the library's stretching kind, or one of
somebody's own with "stretch" in its name. It sits anywhere in a workout, a saved workout or
a goal's session, and a workout of nothing else is a look of its own, with a ready-made
**Stretch** of about seven minutes. One done a side at a time is held once for each side, and
says which.

The library files some moves with the stretches that are counted in reps: a split squat, a
leg raise, an inchworm. Those are marked `reps` in `data/exercise-cues.json`, and whatever was
written in reps is counted in reps. In a goal's session, a stretch has to be called one or go
by its own name: "Shoulders, 20 min" is twenty minutes on the shoulders and not a hold.

Its clock starts by itself, **5 seconds after it is come to**, to get into it. Nobody should
have to reach for a phone from the floor. Still, **only rests move on by themselves**: a hold
that is up waits for Done, like every step, and the next stretch's clock then starts alone.
No rest is put between stretches.

## How it's done

On an exercise step: three or four short cues, then all the instructions behind a press, then
a video.

- **Cues were written for 267 exercises**, in `data/exercise-cues.json` beside the exercise
  table. The table is somebody else's, written by `scripts/exercises.py`; a file of our own
  is not written over when the table is made again. The same file says which are done a side
  at a time, and which are counted in reps.
- *Since 1 January 2027 a video is also looked for when a session is saved or started, and
  other steps have a description: see [step-help.md](step-help.md).*
- **A video is looked for on YouTube only on a press** ("Find a video", "Another video"),
  and what YouTube is told is the exercise's name, or the words of a step that is no
  exercise. The one found is kept in the video book in the vault, so it is there the next
  time and on every device, and nobody is asked again. Short videos about the thing itself
  are preferred to whatever is watched most.

## Apple Health

A session that is exercise, in front on an iPhone, is recorded there as a workout: a **live
session from iOS 26**, and a workout **saved when it ends** on an earlier iOS. So is a workout
logged with Health's logger. A stretch-only one is Flexibility. It is on unless switched off
under Settings, Health, Sources.

- **One workout, whatever happens.** It is named by the session's or workout's id, so a retry,
  a crash or a press that arrives late saves it once. Thrown away, there is none.
- **A watch's own wins.** When another app has a workout over at least half of it, Jatayu's
  is not kept. That is why the sheet asks to read workouts as well as to save them: an app
  that may only write is shown its own and nobody else's.
- **No made-up numbers.** Energy and heart rate are what the phone and what is worn with it
  measured, and are left out when nothing did.
- **Never read back.** It carries `JatayuWorkout`, and the phone's reader and the export
  import both pass it over: it is in the vault already, with its sets.

## What it is called, and what it counts for

- A session is **strength training** when what is lifted is mostly a bar, dumbbells or
  machines, **functional** when it is mostly the body, bands and kettlebells, and **core**
  when every exercise is for the abdominals: Apple's own names. A goal or a planned session
  that asks for strength training counts all three (`Activity::counts_as`), so press-ups
  still count towards "three strength sessions a week".
- A watch's workout and the logged one are the same one when the watch's **covers at least
  half of ours**, or at all when both are lifting. Five minutes of walking that a phone noticed do not replace an hour's
  walk. Figures typed in are kept where the watch has none.
- Exercise with no sets counts from a minute to a day. Longer is a clock somebody forgot.

## Left out

- No Watch app, so an Apple Watch is not put into its workout mode.
- Health Connect on Android is not written to.
- A session done only on a computer does not reach Apple Health. *It does since 30 December
  2026: an iPhone finds it in the vault when the app is next open.*
- Not tried on a real iPhone. *The first real try, on 30 December 2026, saved nothing: the
  person had connected Apple Health to read, iOS then called saving refused, and Jatayu only
  asked when iOS said it never had.*

# Measures: one way to keep and read a number, and how you speak in meetings

> Status: built, December 2026. Eloquence scores are not yet checked against
> anybody's ratings, and nothing here has been tried on real calls. Where the
> code differs is at the end; `docs/design.md` says how it works.

## What was asked for

1. For every meeting: how fast people spoke, beside the loudness and share of
   words already shown. For the owner alone: an eloquence score from 1 to 10
   (clarity, concision, structure, word choice).
2. The owner's figures tracked over time, **one value per meeting**, never one
   per day. They are proxies for sleep, mood and overstimulation, and are to be
   used in experiments.
3. Charts work out a day's median (or a week's) when they are drawn. No summary
   is stored.
4. One standard schema for tracked numbers that every app can use, able to carry
   metadata such as which microphone was used. Changing the existing design to
   get there is in scope.

## What exists, and what is in the way

- `Tracker` (a definition the person owns) and `Reading` (one value ticked by
  hand), in tables of their own.
- `TrackerSource`: seven kinds. All but `Manual` are *derived*: worked out when
  asked, never stored, and each yields **one value per day** with no time.
- `TrackerDay { count, sum, max, … }` is what targets, karma, experiments and
  charts are built from, in Rust and again in `ui/src/lib/habits.ts`.
- Health has its own catalogue (`health::Metric`), `Stat` and store.

| Problem | Where |
|---|---|
| Nowhere to say what a number came from or under what conditions | everywhere |
| Derived values are per day | `derived_days` |
| Any tracker not filled in by hand is an amount that adds up, and nought or less is "nothing recorded" | `Tracker::normalize`, `aggregate`, `recorded`; `karma.rs`; `habits.ts`; `dream.rs` |
| Experiments compare one mean per day | `vault/experiments.rs` |
| Scope is checked by each caller, for two apps, and some check nothing | below |

**A gap that is there today.** `experiment_numbers` and `goal_progress`
(`domains/purpose.rs`) ignore their caller, so a token with only the Purpose
scope can read figures from Health and Screen time. `save_reading`,
`delete_reading` and `merge_trackers` (`domains/trackers.rs`) check nothing beyond
the Trackers scope. This is fixed first, whatever becomes of the rest.

## The model

```
Measure       what can be measured       in code       "Speaking pace", wpm, median, Meetings
Observation   one event, all its         in the vault  Tue 10:00 meeting: pace 142, pauses 18%, …
              numbers and conditions                   on the headset mic, 4 people
Tracker       what the person follows    in the vault  "My pace in 1:1s", its icon, its goal
Point         how any of it is read      never stored  one number, its time, conditions and origin
```

### Measure: the catalogue

`jatayu_core::measure`, a closed table in code:

```rust
pub struct MeasureInfo {
    pub key: &'static str,      // "meetings.pace"; never changes once shipped
    pub name: &'static str,
    pub unit: &'static str,
    pub stat: Aggregate,        // how several become one: Sum, Count, Mean, Median, Min, Max, Last
    pub range: (f64, f64),      // a value outside it is dropped and logged, never clamped
    pub domain: Domain,         // agent::tools::Domain: whose data it is
    pub grain: Grain,           // Event: a point per event. Day: a point per day.
    pub unprompted: bool,       // may the assistant bring it up by itself
}
```

Every source there is now has a row: `health.*` (from `Metric::info`),
`screentime.minutes`, `time.minutes`, `workouts.*`, `library.finished`,
`tasks.done`, `meetings.*`. Name, unit, domain and way of adding up are then said
once. The stored forms of `TrackerSource` do not change; `TrackerSource::measure()`
gives the row. A tracker filled in by hand is its own measure. `health::Stat`
stays, because it is stored and has `Auto`, and is mapped to `Aggregate` where a
tracker reads Health.

### Observation: what an app writes down

One row per event, not per number: a meeting's figures share one time, one origin
and one set of conditions, and are written, replaced and deleted together.

```rust
pub struct Observation {
    pub origin: Origin,                         // { kind: RecordKind, id }; also the row's key
    pub at: Timestamp,
    pub until: Option<Timestamp>,
    pub tz: String,
    pub local_date: Date,                       // the day it began, where it began
    pub values: BTreeMap<String, Value>,        // measure key -> { value, method }
    pub context: BTreeMap<String, Circumstance>,
    pub projector: u32,                         // version of the code that worked it out
    pub origin_updated_at: Timestamp,           // what it was worked out from
}
pub enum Circumstance { Text(String), Flag(bool), Mixed }
```

- **Table** `observations`: the origin, the app, the day, and a sealed payload.
  The numbers are sealed; a median needs every value in hand anyway, and ten
  meetings a day for a year is 3,650 small rows. In the clear is that a transcript
  was measured on a day, which `transcripts` and `recordings` already show.
- **Context** is what was true at the time and would change how a number is read.
  Keys come from a list in code (`mic`, `machine`, `group`, `series`, `place`,
  `call_app`, `language`, …) so that two apps never spell one thing two ways. An
  absent key is **unknown**, and unknown is never the same as another unknown.
  `Mixed` changed part way.
- **Method** is per value, because it decides whether two values may be compared.
  A median never spans two methods: the line breaks, and starts again.

Any app can write one. Meetings is the first. An app that already keeps its own
records does not: they are worked out when asked, and never copied.

### Tracker: one new source

```rust
TrackerSource::Measure { measure: String, only: Vec<Only> }   // Only { key, is: Text | Flag }
```

For observed measures only. A workout tracker stays `Workouts`, so no one thing
has two spellings. Several trackers can follow one measure: "Pace" and "Pace in
1:1s" read the same observations.

**`Unknown`.** A source this build cannot read is kept word for word, by a
hand-written reader and writer. It is listed, has no points, cannot be saved over,
earns and costs nothing, and a target on it says the app is out of date and does
not read as missed. Export writes it back as it was (today `parse_source` turns it
into a manual tracker).

### Reading them: one door

`Vault::measured(access, query)` answers `Point`s: value, time, end, method,
context, origin, measure, and the tracker if it was asked through one.

- **`Access`** is a small type in core: which domains are withheld, and whether the
  assistant is speaking unprompted. The service makes it from the caller's scopes,
  tools from `ToolContext`. It is checked there and nowhere else. The same type
  goes to the calls that list trackers, targets and experiment figures, since a
  tracker's name says as much as its number.
- Every reader moves to it: tracker, goal and experiment commands, tools, prompts,
  the digest, briefs, the weekly numbers, karma and the dream. The old calls become
  private to the crate, and a test walks every command and tool with each domain
  withheld.
- Meetings is not added to `PRIVATE_DOMAINS`. Whoever may read Meetings may already
  read the transcript, which says far more. What is held back is *unprompted* use.

**Nothing summarised is stored.** `measure::summary(points, stat, bucket)` works out
a day's, week's or month's number. It is one function, in Rust, and the interface
asks for the answer. For what still reads `TrackerDay`, a measured tracker gives
one row a day already holding that day's median, worked out for the answer, as
Health trackers do. So nothing anywhere adds up words per minute, and
`aggregate`, `recorded`, `karma.rs`, `habits.ts` and `dream.rs` learn that rule in
the same step as the source.

Health samples and screen time answer one point a day over a long range.

## How you speak in meetings

### What is kept from the sound

The audio is deleted once the notes are written, so what is not kept then can never
be had. What is kept should allow a better sum later, so it is the raw material and
not the answer. In a new `parts` list on the `Transcript`, one per recording:

- **An outline of speech** for each track: when there was a voice, to 20 ms, against
  one noise floor for the whole part. Times only; no sound can be made from it.
- When it began and its time zone, whether it is final, whether it was in one room,
  the recogniser, the call app, the machine, and how many were invited.
- **The microphone.** Capture reports its name when recording ends, `Mixed` if it
  changed. One the system only calls "default" is looked up through PipeWire or
  PulseAudio; failing that it is unknown.

And on each `Segment`, beside `level_db`, a small histogram of pitch in semitones,
which adds up over a meeting where percentiles do not.

`append_part` and `truncate_from` build these field by field, and are tested to
carry them.

**This is built first**, before anything reads it.

### Measures

Yours alone:

| Key | Unit | How |
|---|---|---|
| `meetings.pace` | wpm | Words over voiced time, for your lines with 3 s of it or more; median by length; 30 s of such lines at least |
| `meetings.pauses` | % | Quiet inside your own turns, from the outline: up to 2 s, with nobody else speaking |
| `meetings.loudness` | dBFS | Median over your lines, by length, as now |
| `meetings.loudness_range` | dB | 90th less 10th percentile of your lines |
| `meetings.pitch_range` | semitones | Middle half of your pitch |
| `meetings.minutes` | min | Voiced time |
| `meetings.share` | % | Share of the words |
| `meetings.eloquence` | 1–10 | Mean of the four below |
| `meetings.clarity`, `.concision`, `.structure`, `.wording` | 1–10 | The rubric |

- **Loudness only means something against the same microphone.** A loudness tracker
  is for one microphone, and an experiment never compares across two. The card
  draws it as the difference from your usual on that one. `usual_level` reads
  observations for the same microphone, in place of up to thirty transcripts from
  any. Automatic gain can still move it: it is the weakest of these.
- **Pace** is left out where words are written without spaces, judged from the text.
- **Pitch** is kept from the first day, and offered only once checked on real calls,
  Bluetooth ones among them.
- **Enough of you:** your voice is told apart, 150 words, 60 s of voiced time. A
  webinar where only you speak counts. So does a room where your voiceprint was
  matched, marked `place: room`. Otherwise there is no observation.

Everybody else's pace is worked out from the transcript when it is shown, and never
written as an observation.

### From transcript to observation

The transcript is what is true. The observation is a projection of it by one pure
function, and holds nothing that is not on the transcript, **eloquence included**.

- Made only when **every part is final**. While a rejoined call is being written,
  the one from before is left alone. A transcript with no `parts` is final if its
  recording is done or gone.
- Made again when a speaker is named, a part is added or a note is restored.
  `origin_updated_at` shows one that was missed, by an older build or a crash.
- Written and deleted by the store in the transcript's own transaction, so no path
  can forget it. If there is no longer enough of you, it is deleted.
- `name_speaker` marks a voice `Named` even when it was the owner's, which would
  lose them. It keeps `Owner`.
- "Leave this meeting out" is a command on the note. Experiments and charts are
  worked out when shown, so they follow.

**Meetings already recorded** get share, loudness and a pace by line length (its own
method), from one background pass by the copy that has the vault open. It can run
twice, and never replaces a newer `projector`'s work. The store gains a way to list
transcripts, as a recording may have been deleted. Microphone: unknown. Pauses and
pitch: not to be had.

### Eloquence

- Off until turned on, in Settings › Meetings, with a model of its own, so that
  changing the one that writes notes does not break the line. Model and rubric
  version are the method.
- Judged from a sample of 400 to 800 of your words, spread over the meeting; no
  score under 400. What others said just before is given as context, marked not to
  be scored.
- Each area has a described 1, 4, 7 and 10, and must quote a line before it scores.
- Quotes, one suggestion and the four scores are kept on the transcript, with what
  they were judged from. If your lines change, they are cleared and judged again.
- Not scored: fillers and false starts, which recognisers drop.
- **Before it is trusted**, on thirty past meetings: scored twice, meetings must
  differ by at least twice what the two scorings do; the order must broadly agree
  with the owner's own, made without seeing the scores; and the four areas must not
  all be one number. If it fails, the rubric is reworked or the score is dropped.
- `growth.md` says feedback never grades or scores. That stays true: `unprompted`
  is false for these, so no feedback, brief, digest or dream sees them.

### Where it shows

- Notes card and transcript: pace beside loudness, for everybody.
- A **Speaking** card for the Overview: a dot per meeting, a line for the median
  over the days on screen, a filter by context. A dot opens its meeting. A gap where
  the method changed.
- Presets, so a tracker for any of these is one press.

## Experiments

For a measure with a point per event:

- **Every meeting is a point**, drawn as one. Before and during are medians over
  meetings.
- **Is the change more than usual?** Three meetings after one bad night are one
  night's evidence, and weeks differ anyway. So the change is set against how much
  the same measure moved between neighbouring stretches of the same length earlier
  on: "a change this big came up in 2 of your last 14 such stretches". It needs no
  assumption that days are alike, and it can be read by anybody.
- **Enough to say:** 10 days and 10 meetings a side, and 6 earlier moves between
  neighbouring stretches, which is seven stretches in a row. Under that the numbers
  are shown and called too few.
- **Like with like:** the same change among meetings of a kind seen on both sides
  (the same recurring one, or the same size), shown beside it.
- **One measure decides**, named when the experiment starts
  (`Experiment::deciding`). Only it can make the result inconclusive. The rest are
  "also looked at".
- **What else changed**, for each measure: microphone, method, kind of meeting,
  morning or afternoon, when its share moved by 20 percentage points or is unknown
  for that much.

`MeasureComparison` gains one optional block, `events { before, during, change,
usual, alike, else_changed }`. Its present fields keep their meaning for daily
measures.

## Compatibility

- `SCHEMA_VERSION` 12, once, in step 1, which also makes the empty table. An older
  build that opened the vault and saved a transcript would drop what was kept from
  the sound, for good. So every copy that opens the vault itself is updated
  together.
- `PROTOCOL` stays 4: everything on the wire is an addition, and a bump would lock
  out every phone. An older phone draws a measured tracker as daily medians, and a
  loudness one as empty. For a week or a month it adds those medians up, so its
  number for such a target is wrong until it is updated.
- `RecordKind::Observation`, its change event (so the card refreshes) and its seal
  label; `surface.json` and the record schema made again.
- `jatayu-transfer`: a part for observations by measure key, and the new source.
  Transcripts do not travel, so an imported point opens no meeting and says so, and
  the background pass leaves it alone.
- Commands that write readings refuse a tracker that is not filled in by hand.

## Order

Each step ships by itself.

0. **Close the scope gap.**
1. **Keep what the sound can tell:** `parts`, the outline, pitch, the microphone; the
   schema bump and the empty table.
2. **One door:** the catalogue, `Access`, `Vault::measured`, every reader moved, every
   source there is now behind it. Workouts answer with a point each, with time and
   activity, which tests the shape on something that is not a meeting.
3. **Speaking:** observations, the new source and `Unknown`, the measures but pitch,
   pace on the notes card, the Speaking card, presets, past meetings.
4. **Experiments** by meeting.
5. **Targets on measured trackers**, by week and month, over points. Until then none
   can be set. Not for loudness. Karma: none by default.
6. **Eloquence**, if it passes. **Pitch**, once checked.

## Not doing

- Copying Health samples or screen time into `observations`.
- Conditions on readings ticked by hand. The shape they are read as has room, and
  the payload can gain them when something fills them in.
- Tasks, library and time blocks as events, until something needs their times.
- Letting plugins add measures.
- Judging mood. These are drawn beside sleep and mood; nothing says how somebody
  feels.

## What the reviews changed

**First.** App readings were to go into `readings` under a made-up tracker id, which
broke limits, grouping, export, restore and the scope filters: they have a table,
one row per event. Projection fired on drafts and lost eloquence on restore. What
only the audio can give moved to the front. Loudness is compared within one
microphone. Eloquence must show spread and agreement, not only repeatability.

**Second.** A mark on the whole transcript would have let a rejoined call overwrite
finished figures: the mark is on each part. The new trackers would have been added
up until a later step: that is fixed in the same step. Scope could not have kept
eloquence out of the dream: `unprompted` does. An older build could have lost the
sound's figures: the schema bump moved to step 1. Pauses and pitch as drafted could
not be worked out for a whole meeting: the outline and histogram can. The
permutation test assumed days are alike: it gave way to the person's own history,
which **neither reviewer has seen**.

**Not taken.** Leaving the other apps out of the catalogue, or their readers as they
are: one standard for every app is what was asked for. It is a catalogue and a way
of reading, and copies no records.

## What was built differently

- **A condition** is `Circumstance` in the code (`measure/observation.rs`).
- **Blind rating** covers every score that is not yet trusted, not only the
  meetings of the check: the note asks for a rating before it shows one.
- **The check** reads the newest thirty meetings that can be scored and needs 25
  of them scored twice (12 where there are fewer than thirty) and 12 rated. The
  report gives numbers for "at least twice" and "broadly agree": a spread of
  half a mark or more, twice the difference between two scorings, a rank
  correlation of 0.4, and the four areas equal in at most half the meetings.
  Passing does not turn the scores on by itself: the person does.
- **Scoring one meeting** can be asked for by command whether or not scoring is
  on; the note offers it only when it is.
- **No figures** also for a recording with nobody invited, no call heard and no
  other voice.
- **Pitch** is kept, and its range is a measure, but its row is marked as not
  offered, so nothing lists it (interface, commands or the assistant's tools)
  until it has been checked against real calls.
- **The usual level** is over the newest ten other meetings on the microphone,
  three at least.
- **Past meetings** are looked at each time a vault is opened, not once: those
  whose figures are current are not opened again. They have no parts, so each is
  given one from its recording.
- **What else changed** also names room or call.
- **Karma**: a measured tracker earns nothing by default, with a target or
  without. Points can be given to one that a goal has a target on.
- **Workouts** keep their comparison by the day in experiments. By the event, a
  median of each one's minutes would say nothing of doing them more often, and
  ten in ten days is more than most people do.
- **An amount** (minutes speaking) adds up every meeting, whichever way each
  was timed. Only medians are held to one way.
- **A rating is fixed** once its score has been seen.
- **Loudness** has no targets, and the interface follows it on one microphone.
  A tracker made another way, without one, is still never summed across two:
  its day's number is that of the microphone with the most meetings, and a
  meeting on an unknown microphone is a dot and in no median.
- **A catalogue row says more** than planned: whether the number is observed,
  what an event is called, which conditions tell events apart, the condition it
  is held within, and whether it is offered. No rule tests for an app by name.
- **Quarters and years** can be asked for as well as days, weeks and months.
- **Export** carries observations as a table of values (see
  `docs/design.md`).


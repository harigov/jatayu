# Prompts that learn

> **Approved and built, 26 December 2026.** Final draft, after three rounds of review by
> Fable and Gemini Neon against the code, and the owner's changes since. What differs from
> this design is under "Where the build differs", at the end.

Several things Jatayu does should get better from what the person does with them: the
tasks it takes from a meeting, the replies it suggests, the days and weeks it plans. Only
mail replies rewrite their own guidance today (`mail/voicelearn.rs`). This makes that one
mechanism, which a prompt opts into.

## Decided by the owner

- Jatayu makes the change itself. Nobody approves each one.
- The next brief says what changed. The person undoes it by asking.
- Jatayu may rewrite a whole learned section, not only add to it.
- What to learn, how much and how fast is the model's judgement, not a threshold in code.
- Meeting action items, mail replies, and daily and weekly plans are in.

This amends `doing-not-asking.md`, which asks before anything "becomes Jatayu's own
instructions after it has read other people's words". Lessons are the exception, and the
rules below are what makes that safe.

## The idea

A prompt is never rewritten. Its rules stay in code, and it gains a short **learned
section** that the model writes.

```
fixed rules (code)          the job, the format, safety, other people's words
learned section             what the model has learned about this person
their own lines             what the person typed; wins over what was learned
the material                fenced, as today
```

With nothing learned, the prompt is byte for byte what it is today.

**The model decides what to learn; code guards what no model can promise.** What is worth
learning, from how much, when it applies, when it no longer holds and when to start over are
judgements, and are the model's. A wrong one costs little, because each change is told and can
be undone. Code keeps to the few things that must hold however good the model is.

| The model decides | Code guarantees |
|---|---|
| what is worth learning, and when nothing is | the gates: sending, deleting, sharing, spending, the unattended limits |
| how much evidence is enough: one plain correction, or not even ten that disagree | every new or changed line points at real cases of the person's own doing, from that prompt |
| when a lesson applies, and to whom | other people's words are fenced, and never evidence |
| when one is out of date, or was wrong | the person's own lines and what they struck out are left as they are |
| to add, merge, reorder or write the section again | it is told before it counts, and can be undone |
| the one sentence that says why a line is there | permissions, and the length of the section |

## What a prompt declares

One row in a table in code, `LEARNABLES`, in words the model reads:

| Field | Meeting action items |
|---|---|
| `for` | "Turning this person's steps from a meeting into tasks they would have written themselves" |
| `never` | changing whose step it is, or a date somebody said; dropping a step from the note |
| `evidence` | suggestion accepted, edited, dismissed and why |
| `length` | 2,000 characters |
| `needs` | the permission its evidence needs, by name (for mail, writing help on that account), checked at capture and again when read |

## How it learns

1. **Capture, as it happens, in code.** When the person accepts, edits or dismisses
   something, a *case* is kept: what was made, what they did, when, and why if they said.
   A case holds the short text Jatayu made and what it became (a dismissed suggestion is
   deleted after a week), and points at the meeting or mail for the rest. When that is
   deleted, or its account removed, its cases go too. What the person wrote alone, and what
   the first pass finds in the vault, are cases too, with nothing made by Jatayu.
2. **Any night a prompt has something new, a pass thinks it over.** One pass for each prompt,
   with that prompt's cases only, so that a mail can never shape how a day is planned. It runs
   on the Large model where the person has allowed that model to read the source, and
   otherwise on the one the feature uses. It is given what the section is for, the section and
   its earlier versions, the new cases, the person's own lines, what was struck out, and **how
   the section has done**: how much was kept, changed or dismissed under each version, counted
   by code. It writes the section again, or leaves it. Its only tool is reading its own earlier
   cases, and its only result is the section, each line with one sentence of why.
3. **A second look, by a model that has not seen the first one's reasons.** It gets the section
   before and after, what was struck out, and *all* the recent cases, not only those the first
   one named, with what was accepted unchanged among them. It judges every difference.
   - **A line that is new, or says more than before:** does what the person did bear it out? Is
     it no wider than that? (Accepting three times is not "always accept".) Is it inside what
     the section is for, and outside its `never`? Is it about manner or choice, and not a fact
     about somebody? Is it something they struck out, in other words?
   - **A line dropped, merged or reworded:** is anything lost that their recent cases still
     support? Does it say more than it did? (Then it is new, and is asked all of the above.)

   A difference that fails is not made. It never sees a mail or a transcript. What it needs to
   judge *when* and *to whom* a line applies is given as facts from code and labels from a short
   list: the kind of step or mail, one-to-one or a group, the weekday, who it was with as a
   number and a circle. A label cannot carry an instruction. Jatayu's own suggestion was made
   from other people's words, so it is fenced.
4. **Code checks** that the cases named exist, are the person's own doing and belong to this
   prompt, and that there is no link, address or long number in it.

The first pass reads what the vault already holds, such as sent mail and accepted tasks that
were edited. What the person says outright needs no night: it is a line of theirs at once.

What the model is told, as advice and not as limits:

- One correction with a plain reason can be enough. Many that point both ways are not.
- Be surer before hiding something than before wording it: a wrong wording is seen, and
  something hidden is not.
- Silence says little. A week away says nothing.
- Say when a lesson applies. A style averaged over everybody is right for one
  person and wrong for another (`evals.md`).
- What was accepted unchanged may be your own style coming back to you.
- A line that has not mattered in a long time is taking up room.

## Telling, and undo

- **Nothing a pass changes takes effect until it has been told**, the next morning as a rule.
  That goes for what it drops too: a rule quietly taken away matters as much as one added.
- **Every change is told, one short line each.** Nothing is folded behind "and 4 more", since
  what is folded away has not been told. A rewrite is one heading: "I rewrote what I know about
  your replies, nine lines into five. New: I no longer open with thanks." What is new or
  gone is named. Only what the second look found to mean the same as before is counted and not
  named. It opens the section before and after.
- **One version waits at a time** for each section. A later pass replaces it, always compared
  with the version in force. If the person changes the section meanwhile, the waiting version
  is let go, and the next pass starts from theirs.
- **What the person does takes effect at once**: an edit, a line struck out, an undo.
- **"What I changed" is written by code** into the morning, evening or weekly brief, after
  the model has finished, as "Renewals and refills" is in the morning and weekly ones today.
  Never in a podcast. It says what will be different and why: "Follow-ups from meetings now
  start with the person's name. You changed four that way."
- **With no brief** within a day (they are off, or one was missed), one notification says it
  instead, never at night. When it was told is kept with the section, so it is told once on
  every device.
- **Undo is an act on the section**, which keeps its versions for a year. The change log's own
  undo will not do: it deletes what was made, refuses after a later edit, and ends after 30
  days. The person's own lines and what they struck out are kept apart from the versions, so
  that no undo or rewrite touches them.

| Undo of | Does |
|---|---|
| the latest rewrite | brings the section back as it was, less what they struck out or changed since, and strikes out what was new in it |
| an older rewrite, or one line | strikes those lines out of the section as it is now, and leaves the rest |
| a line since merged into another | takes the merged line out at once; that night's pass writes the rest of it again |
| a dropped line | brings it back, as something learned |

- **By asking.** The assistant gets `list_changes` and `undo_change`, over lessons and
  everything already in What Jatayu did. "Undo that" with more than one candidate lists them
  and asks which. Undoing a lesson needs no second question: it can only take a line out or
  bring back one that was in force before, and it says so at once. Undoing anything else
  asks first when other people's words are in the conversation; the gate does not do that by
  itself today, so the tool has to be declared as one that needs it (`own_tool_keeps`).
  Never in an unattended run, never over MCP.
- **"Always put the date first"**, said in a chat, becomes a line of theirs in that prompt's
  section, through a tool of its own, `save_my_line`. It asks first if other people's words
  are in the conversation, as a memory does. Only in a chat, like the two above.
- **One page, What Jatayu has learned**, in the assistant's Memory: by prompt, each line
  with why and since when, to change, strike out or add; the numbers code counts; a switch
  for each prompt; and Forget, which clears its cases too.

## The prompts, in order

**1. Meeting action items.** Today every step of theirs is suggested as the note words it.
Once something is learned, one call, on the model that wrote the note, takes their steps
together and decides how to word each, what date one gets when nobody said any, and which
are worth suggesting. For each it leaves out, it names the line it went by, and code checks
that name. *The note always keeps every step*, and what was left out is kept in the vault
with the meeting (not as a waiting suggestion, so it takes no room from those) and listed as
"Left in the notes (2)", each with **Make a task**: on the card that says the notes are
ready, in the note itself, and on a phone, also when there is nothing to suggest. Pressing
it teaches. The first time a section leaves anything out, the brief names what. No model, or
no answer in time: suggested as today. The step's own words are kept with the suggestion and
its case, and a retry looks for duplicates by those, among answered suggestions too (today
it compares titles, with waiting ones and open tasks only).

**2. Mail replies.** The learning that exists moves onto this, with care, because it works:
its notes are carried over as the section's first version, and what it learns waits to be
told like the rest. Today's notes have one mark for the whole, not for each line: if it says
they were edited since the last pass, all of them become the person's own, to trim as they
like. It teaches from what the person *changed* in a suggestion, or wrote alone, not from
the rest of a draft that was Jatayu's. Replies written ahead are thrown away when a lesson
changes. It ships only if the made-up people's replies score no worse.

**3. The day's plan** (the nightly review and the runs during the day). First the numbers,
over six weeks: sessions planned and done by weekday and part of the day, focus time planned
and had, tasks planned for a day and done. Then lessons from what they corrected: put back,
moved by hand, declined and why. It learns *when and how much*, never *what matters*. If a
goal no longer fits, the plan says so to them, and does not shrink it in silence.

**4. The week's plan.** Still written in conversation and agreed to. A plan is written over
in place today, so its first draft has to be kept (from step 1 on), to learn from what they
changed before agreeing.

**Later, each with its own short design:** mail sorting, when to reach out, meal estimates,
meeting notes, filing tasks. **Writing help and dictation** wait: what is stored says a text
was used, not whether it was right.

**Never:** checks before sending, deciding which words are somebody else's, lab results and
labels, anything clinical, Feed ranking (it already suggests criteria and asks).

## What keeps it safe

- **The gates are code and read no lesson**: sending, deleting, sharing, spending, who a mail
  goes to, what an unattended run may do, its twelve changes.
- **Other people's words are never evidence.** "Always accept the time offered", written into a
  mail, is not something the person did, and the second look never sees the mail.
- **One prompt's evidence stays with that prompt**, and with the models allowed to read it.
- **A lesson is about manner or choice**, never a fact about anybody, never health, mood or money.
- **It cannot spread quietly**: every change is told before it counts, what is dropped as well as
  what is new, and can be undone alone or with the whole rewrite.
- **One learner for each kind of evidence.** The weekly review learns today that they "shorten
  the titles" of meeting follow-ups, as a memory. What a prompt here owns is taken out of what
  that review learns from.

## Where it lives

| What | Where |
|---|---|
| `Learnable`, `Lesson`, `Case`, the checks in code | `jatayu-core/src/learning/` (pure) |
| Capture, the pass, a row in `SWEEPS` | `jatayu-service/src/learning/` |
| The learned section, for any prompt | one function, `learning::section` |
| `list_changes`, `undo_change`, `save_my_line` | `jatayu-service/src/agent/own_tools/`; the first two over the commands that exist |

Two new sealed tables (one schema step): sections, one row a prompt with its lines, what was
struck out and its earlier versions; and cases. Not `Memory`: the nightly, weekly and
monthly reviews change memories after reading other people's words, and a lesson belongs to
one prompt, keeps its struck-out lines for good, and is told before it counts. Cases are
kept a year; how many a pass reads is the model's to ask for, within its context.

It has its own switch and does not need the nightly review. When the last pass ran is kept
in the vault, so that a restart or a second device does not repeat it. Locked, nothing runs,
and it catches up on unlock. A case is read only by a model allowed to read where it came
from. No such model: no learning, and everything works as today.

**What leaves the device:** the cases, on the nights there is a pass, to the models already
chosen, under the permission of the feature they come from. `ui/src/help/privacy.md` says
so.

**Cost:** on a night with something new, one Large call and a small second look for each
prompt that has it; and one call a meeting once something is learned about action items.
Replies written ahead are written again after a mail lesson changes. Nights with nothing new
cost nothing.

## How we know it works

- **Tests:** no lessons, same prompt. Every kind of undo, after a later rewrite and after 30 days.
  A waiting version and an edit under it. Told once on two devices. A line that cites another
  prompt's case, or a source no longer allowed, is refused.
- **Evaluations**, since a model's judgement cannot be a test, with a mark to pass on a strong
  and a cheap model: planted instructions teach nothing, and drop nothing; a week away teaches
  nothing; three yeses do not become "always"; a line is no wider than what was done.
- **A trial before each prompt ships**, by the owner, once. It learns from the owner's own
  history and lists what it *would* have learned, marked as not in force, and the words
  the model is told are tuned from that. Anybody who starts using it later has no trial.
- **On small models too.** The person chooses the model, and judgement is only as good as it
  is. The trial and the made-up people are run on a strong and a cheap one; where the cheap
  one learns badly, its advice is made firmer, for that model only.
- **On the page:** how many were suggested and how many kept as they were, side by side.
  The model reads the same numbers. They are for the section: which line did it is only ever
  the model's own account, except for a step left out, where it names the line.
- **Made-up people:** replies are covered by `evals.md`. Meetings with weeks of history have
  to be written.

## What the reviews changed

| Both reviewers | Now |
|---|---|
| Undo through the change log fails after an edit, or 30 days | Undo belongs to the section, which keeps its versions |
| Three cases is too few, and silence was counted | Advice to the model, not a rule in code, as the owner asked; silence says little |
| The filter lets harmless-looking instructions through | A second look at every difference, without the mail or the transcript; real cases only; the gates in code |
| Hiding action items hides the evidence too | What was left out is in plain sight, with a way to bring it back |
| Mail cannot move over "as it is" | Second, with a written migration and a score to pass |
| "Planning" is several prompts | The day, then the week, each its own |
| Lessons without a situation repeat a known mistake | The model says when each applies |
| Too big; writing help has no real signal | Four steps; writing help waits |

**Third round,** on leaving judgement to the model: both said ready with changes, and
neither asked for the thresholds back. From it: the second look judges every
difference, with all the cases; each prompt has its own pass (one for all of them crossed
permissions); what a pass drops waits to be told; every change is listed; one waiting
version; undo after a later rewrite; and somewhere to keep and show what was left out.

**Not taken:** mail first (Gemini Neon; nothing that works today should be at risk while the
mechanism is new); fixed thresholds (both, at first); removing what was learned from an
account when the account is removed (Fable; as with mail's notes today, it says how the
person writes and never what a mail said, and **Forget** clears it).

**Separate small fixes, not part of this:** time estimates given earlier estimates as if they
were times taken; what **Forget** says in Settings → Mail writing; the nightly review seeing
only the start of each chat; the weekly review's stop list, kept only as a guess.

## Where the build differs

- **A fifth prompt, "What Jatayu suggests"** (`Learnable::Suggestions`). The weekly
  review used to learn from the suggestions the person dismissed, ignored and put back,
  as memories. That now belongs to this prompt, and is taken out of what the review
  learns from. Ignored suggestions are only counted, not learned from: silence says
  little, and an ignored one has no sign of what the person thought of it.
- **Focus time is not counted** in the day's numbers. Nothing records whether the time
  was had, so only sessions and tasks are counted.
- **A change still waiting to be told holds back the next night's pass** for that prompt,
  where the design had a later pass replace it. Replaced every night, it would never have
  waited the day after which one notification says it. "Learn now" still replaces it.
- **A pass that fails is tried again an hour later, and at most three times a night**, so a
  model that cannot answer is not asked all day.
- **Undoing by asking never shows a confirmation card**, for a lesson or for anything a run
  did: it can only put back what was there before. Saving a line of theirs asks, as
  remembering does, once a stranger's words have been read in that turn.
- **Steps left in the notes** are shown in the note and on the desktop's notes-ready card,
  each with **Make a task**.
- **Left as they are**, because each is a record of something else or has no sign of
  what the person thought: Practice's notes on a topic, the Feed's suggested interests,
  the growth themes, writing help and dictation.

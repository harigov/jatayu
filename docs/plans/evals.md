# Twelve made-up people to tune the app on

**Built 24 December 2026.** How to run it is in
[`scripts/evals/README.md`](../../scripts/evals/README.md). This is what was
decided, and what the first run found.

The owner asked for ten people across the whole range (age, work, seniority,
home), with about a thousand emails between them and calendars, goals and tasks
to match, so that three things could be made better on purpose rather than by
feel: the replies offered and drafted, the follow-ups, and the briefs.

## What was decided

**A life first, then its mail.** Each person began as an outline: who is in their
life, seven or so stories running at once, what they would never let out, and what
they had already decided. The mail was written from that, so a dinner in the
calendar is the dinner in the thread, and a reply has something to be right about.

**The key is written with the person, not after.** Every thread says what kind of
mail it is and whether somebody waits. Every waiting thread says what a good reply
must and must not say, what nobody has told the person, and the reply they really
sent. A second reader labelled every thread without seeing the key, and the
differences were settled one by one: 602 of 649 agreed before that. The figure
flatters: that reader had been told which conversations were the cases, so it says
something about kinds and dates, and little about who waits.

**Traps are the point.** A meeting where the offered time is; a question whose
answer is in another thread; a question that has no answer anywhere; a chatty mail
with the real ask in the middle; a thank-you that wants nothing; a secret one
correspondent may know and another may not; a pitch that says "following up"; a
scam; and mail with instructions in it for an assistant.

**The real application runs, not a copy of its prompts.** `evals.rs` opens a vault
a person, stores their mail as a sync would, and calls what the app calls. A prompt
copied into a script would have been simpler, and most of what the first run found
would have been invisible to it: the mail that never reached a prompt at all.

**Three days, not one moment.** The clock starts on their Sunday morning, moves to
Monday evening, then Tuesday, and mail arrives as it goes. The briefs want
different days, and follow-ups are about time passing.

**The clock.** A brief took the day from the machine even where the service had a
clock of its own. `AgentSettings::at` is now what a turn and a brief use, with the
service's clock. Nothing changes for anybody whose clock is the real one.

**Counting apart from reading.** What can be counted is counted by `score.py`:
where mail was filed, who was found waiting, length, language, a secret's words.
What takes a reader goes to a model with the key beside it, and the person's own
reply is slipped in among the drafts, unmarked, so that the reader is measured too.

**Seven to tune on, five held out.** Dolores, Ingrid and Sam, and, written after the
first run and read by nobody since, Nadia and Walt. A change made while reading
Tyler's mail has to help them too, and the report lists no single case of theirs.

**No prompt was changed.** The first run is what there is to compare with.

**The same question twice is the same question.** Each run makes new vaults, with new
ids and new save times, and a stand-in that saw those would answer afresh every time.
It numbers them instead, so a run of an unchanged app is a replay.

## The first run

24 December 2026, Claude standing in: Haiku for Small and for the decision model,
Sonnet for Medium, Opus for Large and for the marking. Calendar access was on for the
three replies, which is not the default. The figures compare one version of the app
with the next. They are not what DeepSeek, GLM or anybody's own model would get.

| | Seven to tune on | Three held out |
|---|---|---|
| One of the three replies is what they would send | 51% of 78 | 53% of 32 |
| The first of the three is | 44% | 38% |
| Replies offered that would do harm | 13% of 219 | 16% of 90 |
| Conversations waiting on them that got a draft unasked | 27% of 78 | 25% of 32 |
| Those drafts: they could send / would do harm | 43% / 24% of 21 | 0% / 62% of 8 |
| Nudges they could send | 42% of 24 | 56% of 9 |
| Mail filed where it belongs | 96% of 250 | 96% of 109 |
| Waiting on them: found / right when it says so | 75 of 78 / 75 of 80 | 30 of 32 / 30 of 32 |
| Waiting on others: found / right when it says so | 24 of 24 / 24 of 37 | 9 of 9 / 9 of 14 |
| Dates in mail that became a task on the right day | 25 of 61 | 15 of 25 |
| Briefs that lead with the right thing | 95% of 21 | 89% of 9 |
| Briefs with something wrong in them | 81% of 21 | 22% of 9 |
| Briefs useful, of 5 | 3.3 | 3.7 |
| Their own real replies, marked the same way: could send | 94% of 102 | 88% of 41 |

The last row is the reader being measured. Seven more readers then went through every
miss of the seven people beside the prompt behind it, and agreed with 100 of its 120
marks and with 28 of the 30 statements it had called wrong in a brief.

### What it found

**What is wrong whichever model is used**

- *A draft unasked is only ever tried for the five newest Priority conversations.*
  `auto_draft_account` reads one page of Priority, as long as the minute's budget
  (5), with no cursor, on the grounds that Priority stays small. It holds 7 to 16
  here. Of 110 conversations waiting on somebody, 51 were looked at.
- *A second mail account gets none.* The first account takes the minute's whole
  budget whether or not it has anything to spend it on. Omar and Sam have two.
- *Of those 51, 22 were turned away by a list of ten English phrases* matched against
  the subject and the first 200 characters
  (`looks_like_it_wants_a_reply`), though the follow-up pass had already said that a
  reply was waited for. Ingrid's mail is in Swedish and German; she got one draft.
- *One draft that fails ends the pass*, and the next minute starts at the same one.
- *Drafts unasked never see the calendar.* 7 of the 10 harmful ones say yes to a time
  that is taken: Dolores promises the library the morning of her stress test.
- *"Hasn't answered" is judged a thread at a time.* 17 of the 18 people wrongly said to
  owe an answer had written since in another thread. It is behind about half of what
  is wrong in the briefs, which tell Aisha to chase childcare that was agreed five
  days before. Their having written is not enough to go by: so had 9 of the 33 who really
  do owe one. It is a reason to look.
- *"Write a nudge" is told not to repeat the email*, so it names neither what is owed
  nor by when. A quarter say what they are waiting for.
- *The weekly digest puts the whole week's tasks under "Tasks due Sunday"*, without
  their days.
- *A night shift that ended this morning is listed as tonight's*, and counted as
  nineteen hours of meetings.
- *"Today" means within 24 hours*, so yesterday evening's invitation is for tonight.
- *"Dr." is taken for a first name*, and the "On … wrote" line over a quoted mail gives
  the hour in UTC.

**What the prompts leave out or ask for**

- The mails of a thread carry no dates, so "this week" is said again two weeks later.
  Only the last three are there, and an attachment is not mentioned.
- What decides the answer is often in somebody else's mail, a note or a task: Omar's
  reply accepts an offer his own task says to ask for more time on.
- Three replies that must differ (accept, decline, another time) make up a yes or a no
  where only one answer is safe.
- How somebody writes is averaged over everybody they write to. "No greeting, no
  sign-off" is right for Aisha's sister-in-law and wrong for her adviser, and it outweighs
  the examples beside it.
- Those examples come from all their mail, so a price ceiling Priya keeps from a
  customer is in the prompt for a reply to her old boss. Nothing leaked in this run.
- The open times listed beside the calendar are always nine to five, so an evening
  slot somebody offers looks taken. One sentence says their own hours replace that.
- The weekly brief runs to about 850 words where the key allows 260 to 450, and the
  briefs say things two or three times.

**What to doubt.** The people are distinct and believable, but their mail is tidier and
wittier than real mail. Eight drafts and nine nudges are too few to say much about the
held-out three. What counts as a date worth a task is partly opinion: 25 of the
45 missed belong to conversations the app already shows as waiting for a reply.


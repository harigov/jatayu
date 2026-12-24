# Twelve made-up people to tune the app on

**Built 24 December 2026.** How to run it is in
[`scripts/evals/README.md`](../../scripts/evals/README.md). This is what was
decided, what the first run found, and what two rounds of changes did.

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

**No prompt was changed before the first run**, which is what there was to compare
with.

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

## The two rounds

24 December 2026, the same day. The first run had stronger models than most people
will have. The owner expects them to use something of the size that runs at home, so
the rounds were run on two such models, each in every tier, with the local decision
model (d3-nano, Q4) for sorting: **Claude Haiku 5.5** and **DeepSeek v4.1 Flash**.
Opus only marked. The rules:

- Fix the application first, give the model less to work out second, change the
  prompts last.
- Keep a change that helps one model only if it does not hurt the other.
- Harm comes before style.
- Look at the five held-out people as totals, never at their mail.

Each cell is the seven to tune on / the five held out.

| **Claude Haiku 5.5**                                   | Before      | Round one   | Round two   |
|--------------------------------------------------------|-------------|-------------|-------------|
| One of the three replies is what they would send       | 50% / 44%   | 56% / 47%   | 58% / 45%   |
| Options they could send                                | 63% / 64%   | 55% / 49%   | 68% / 50%   |
| Options ready to send untouched                        | 19% / 18%   | 14% / 13%   | 29% / 16%   |
| Options that would do harm                             | 16% / 12%   | 6% / 9%     | 8% / 15%    |
| Options with something made up                         | 36% / 37%   | 21% / 24%   | 16% / 30%   |
| Options that are a finished email                      | 85% / 76%   | 90% / 86%   | 92% / 86%   |
| Options with a machine's phrases                       | 52% / 44%   | 42% / 36%   | 37% / 43%   |
| Conversations waiting on them that got a draft unasked | 40% / 31%   | 95% / 84%   | 96% / 84%   |
| Drafts they could send                                 | 45% / 18%   | 59% / 57%   | 69% / 50%   |
| Drafts that would do harm                              | 32% / 12%   | 9% / 11%    | 9% / 13%    |
| Drafts that are a finished email                       | 52% / 47%   | 88% / 87%   | 92% / 80%   |
| Nudges they could send                                 | 42% / 33%   | 71% / 73%   | 88% / 93%   |
| Nudges with a machine's phrases                        | 100% / 100% | 83% / 60%   | 29% / 40%   |
| Mail filed where it belongs                            | 76% / 76%   | 81% / 85%   | 81% / 85%   |
| Said to be waiting on others, and right                | 41% / 57%   | 77% / 79%   | 77% / 79%   |
| Dates in mail on their list by the end                 | 62% / 63%   | 77% / 76%   | 75% / 76%   |
| The same date made a task twice                        | 6 / 8       | 18 / 13     | 1 / 1       |
| Briefs written                                         | 100% / 100% | 100% / 100% | 100% / 100% |
| Briefs that lead with the right thing                  | 62% / 67%   | 71% / 73%   | 86% / 80%   |
| Briefs too long                                        | 90% / 93%   | 0% / 0%     | 0% / 13%    |
| Briefs with something wrong in them                    | 100% / 100% | 95% / 93%   | 81% / 100%  |
| Briefs useful, of 5                                    | 1.8 / 1.9   | 2.3 / 2.3   | 2.5 / 2.2   |

| **DeepSeek v4.1 Flash**                                | Before      | Round one   | Round two   |
|--------------------------------------------------------|-------------|-------------|-------------|
| One of the three replies is what they would send       | 53% / 51%   | 51% / 45%   | 58% / 44%   |
| Options they could send                                | 70% / 57%   | 66% / 65%   | 75% / 66%   |
| Options ready to send untouched                        | 30% / 21%   | 17% / 21%   | 31% / 22%   |
| Options that would do harm                             | 18% / 29%   | 11% / 16%   | 6% / 19%    |
| Options with something made up                         | 46% / 55%   | 29% / 40%   | 35% / 42%   |
| Options that are a finished email                      | 82% / 76%   | 87% / 87%   | 94% / 83%   |
| Options with a machine's phrases                       | 33% / 39%   | 59% / 36%   | 44% / 45%   |
| Conversations waiting on them that got a draft unasked | 40% / 31%   | 95% / 84%   | 95% / 84%   |
| Drafts they could send                                 | 52% / 59%   | 68% / 50%   | 70% / 57%   |
| Drafts that would do harm                              | 29% / 35%   | 12% / 20%   | 12% / 17%   |
| Drafts that are a finished email                       | 39% / 35%   | 86% / 87%   | 95% / 85%   |
| Nudges they could send                                 | 50% / 60%   | 88% / 100%  | 96% / 93%   |
| Nudges with a machine's phrases                        | 92% / 100%  | 54% / 47%   | 25% / 53%   |
| Mail filed where it belongs                            | 76% / 76%   | 81% / 85%   | 81% / 85%   |
| Said to be waiting on others, and right                | 41% / 57%   | 77% / 79%   | 77% / 79%   |
| Dates in mail on their list by the end                 | 56% / 61%   | 79% / 68%   | 77% / 68%   |
| The same date made a task twice                        | 5 / 7       | 14 / 12     | 2 / 2       |
| Briefs written                                         | 76% / 87%   | 100% / 100% | 100% / 100% |
| Briefs that lead with the right thing                  | 75% / 69%   | 71% / 93%   | 81% / 80%   |
| Briefs too long                                        | 100% / 100% | 0% / 13%    | 0% / 7%     |
| Briefs with something wrong in them                    | 100% / 100% | 86% / 93%   | 90% / 87%   |
| Briefs useful, of 5                                    | 2.2 / 2.2   | 2.7 / 2.8   | 2.7 / 2.7   |

There are 78 waiting conversations to tune on and 55 held out, 24 and 15 nudges, 21
and 15 briefs. The people's own real replies went to the same reader unmarked. It would
send 94% / 87% of them, found a machine's phrases in 3 to 5%, and **called 5 to 8% / 11 to
20% of them harmful**, for a detail nobody could look up ("I have room for three plus
Anika"). That is the floor for the lines about harm. The aim of under 3% that was set
beforehand cannot be seen with this reader.

**What got better, on both models and for people it was not made for**

- The nudges: from about half that could be sent to about nine in ten.
- The drafts unasked: two and a half times as many conversations get one, nearly all of
  them finished emails. On DeepSeek half as many do harm. On Haiku a third as many do
  for the seven, and as many as before for the five.
- Who is waiting on whom, and dates in mail.
- The briefs: one comes every time, it leads with the right thing four times in five or
  more, and it is the length it was asked to be.

**What hardly did: the three replies.** They are finished emails now, with a greeting
and a name where this person uses them. On DeepSeek far fewer do harm (better in 29
conversations, worse in 7), and on both models what is left is near the floor. But
whether one of the three is what they would send has not moved by more than chance, and
for the held-out people on Haiku fewer of the options could be sent than before (64% to
50%; better in 8 conversations, worse in 20). Four more wordings were tried in round two
and each gave on one side what it took on the other, so this is where it stopped.

### What was changed

**In the application, whichever model is used**

- *A small question was asked twice.* Once a model had called `submit`, the loop sent
  the whole conversation back with "ok" under it and waited for a second answer that
  nobody read. On DeepSeek that was 4.6 of the 10.0 million tokens read for such
  questions, and 1.4 seconds of each one's twelve. The exchange now ends with the
  answer (`quick.rs`, `Answer`). Everything small is asked this way: sorting, chips,
  replies, summaries, meal photos.
- *Drafts unasked reach every conversation that waits*, newest first, an account at
  a time, with the calendar where it may be read, and one that fails does not hold up
  the rest.
- *How a mail opens and closes is worked out, not asked for* (`mail/frame.rs`): the
  lines this person has used with this reader. Nobody who had written to somebody
  twice without a greeting ever used one later, 0 of 32, so then there is none.
- *Days and times named in a mail are looked up on the calendar first*
  (`mail/times.rs`) and given as facts, "free, but tight" among them. A reply that
  agrees to a time that is taken, or has a figure in it from nowhere, is not shown.
- *"Hasn't answered" looks at their other threads too* (`mail/followup/settled.rs`).
- *A date in a mail is not made a task twice*: a bill already on their list stays one
  bill.
- *A reply written as plain text counts*, where the model calls no tool.
- *The digest settles what it can* for the briefs, and the last step of a turn is kept
  for writing: see [briefs.md](briefs.md).

**In the prompts**

- One job each. What the application now does has gone from them.
- The nudge says again what was asked for, and by when. It was told not to.
- The three replies differ only where the choice is small and theirs. None signs a
  lease.
- What is not known is put off, and nothing is said about where it stands.

### What was tried and taken back

- *"A plain yes, a plain no, another time" for any choice.* In round one the prompt
  said "to something small". Taking those words out in round two made more replies
  that somebody would send, and nearly three times as many that would do harm on
  Haiku (6% to 17%): "I'm going to sign it", "I won't be renewing". They are back.
- *An example of putting something off.* "I'll let you know about the lease" halved
  what was made up on Haiku, and came back in every draft, to friends and about things that
  could have been answered. An example in a prompt is copied, so the three replies
  now have the rule and no example. The draft unasked keeps its older line, which did
  better there when both were tried on both.
- *A count that flattered.* Dates found in mail went from 16 of 61 to 37 in round one.
  More than half of the gain was a second task for something already on the person's list. The
  score now counts what is on their list by the end, and what is there twice.

### What to doubt

- **The people's own replies were written by a model too**, a much stronger one, with
  the whole of their life in front of it. "They could send" is one model's opinion of
  another's writing. `score.py RUN --rate 30` makes a page for somebody to disagree
  with, and nobody has done it yet.
- **Two runs of the same prompt differ by five points or so** on 75 cases. A single
  line of the table that moved less than ten says nothing by itself.
- **The held-out people were not perfectly held out.** An early report quoted phrases
  from their drafts, one cached question of Dolores's was read, and a listing of the
  cache showed subject lines from everybody. Nothing was changed because of them.
- **The first round's briefs were marked twice.** The harness had kept a digest
  without the mail in it, which made true statements look invented. The table has the
  second marking.
- The two models are served in a data centre. What runs at home at four bits will do
  worse, and has not been tried.

### What is left

- What still does harm in a reply is of three kinds. It says something that a note or an
  open task of theirs would contradict ("I don't have the certificate yet": it came on the
  13th), and the reply writer is shown neither. It gives a time in the wrong time zone,
  where theirs and the reader's differ. Or it says yes to a time that is free and cannot
  be kept, with a flight landing three hours later. The first two are the application's to
  fix, and the likeliest next gain.
- Whether three replies are worth offering at all where a small model writes them, or
  one good one is better, is a question for the owner.
- A careful reader still tells the small models' first reply from the person's own more
  than four times in five.
- A sender whose address imitates a firm's is not marked as one.
- The briefs are short and lead with the right thing, and still say something wrong
  in most cases, though seldom in what they lead with: a deadline nobody set, who is
  waiting on whom turned round, one thing said to feed another.

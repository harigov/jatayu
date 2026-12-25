# Briefs for a whole life

**Designed and built 24 December 2026.** Reviewed twice by two models (Claude Fable 5.2 and
Gemini Neon). It replaces how a brief is chosen and worded ([briefs.md](briefs.md)), and keeps
its routine, delivery, page and podcast. What came of it is under [As built](#as-built).

A brief is what an outstanding chief of staff hands a person: what needs them, what is worth
doing, and nothing else. She runs the whole of life. The school form and the board paper are on
one list, and a Sunday is not a slow Monday.

## Why

Of 21 briefs a model, on two small models ([evals.md](evals.md)): about half the must-knows were
missing, and most of those were in front of the model. About two statements a brief were wrong.
Life with no deadline hardly appears: a week and a half before Thanksgiving, 6 briefs of 42
mention it, and one suggests calling anybody. A brief is given birthdays seven days ahead and
overdue catch-ups. What a contact celebrates and their other dates reach it only as a task made
two days before.

And work advice goes wrong without the rest. Our own first example offered a client a money call
at 14:30 on the day the person's note said "Biopsy results. Leave by 3."

## Two examples

A Sunday:

> **Board week, and Wednesday is heavy. Today is free: keep it.**
> 1. **Wednesday noon: the board paper goes to Peg.** Terrence's numbers, due Friday, have not come.
> 2. **Wednesday, leave by 3:00.** Nothing after 2:00, and an empty evening.
> 3. **Thursday: the board at 9:00.** Nadine's dinner is that night, and you planned to be home. She is waiting for an answer.
> 4. **Friday: Routewise, yes or no.** Without notice it renews to the end of 2028.
>
> **Your people.** Amma's 70th is December 5. Meera needs the caterer by Friday, Lotus Leaf at $34 or
> Annapoorni at $26, and somebody has to tell Suresh uncle it is not at his house. Anika asked you to
> drive on Saturday, 7:15 to 4:30, and you are free.
>
> **Start now.** Amma's present, by the 27th. Is it in hand?

The Friday evening after it:

> **Anika's regionals tomorrow, then a free Sunday.**
> **Saturday.** Leave the school at 7:15, back about 4:30.
> **Sunday.** Open until dinner at home. A good time to call Amma, or leave it free. Thanksgiving is at hers on Thursday, at 3:00.
> **Small, in one go.** Anika's flu shot, which is late, and booking your dentist.
> Nothing from work needs you before Monday.

## What she knows (gathered in code, rebuilt every day)

1. **Who owes what.** One list from mail, tasks and meeting notes, for all of life. Each entry has
   who, what, by when, and the quote it comes from. It says who else has it in hand, so that
   Meera's caterer is a decision to give her and not a job to do.
2. **Holds.** Times that are taken: the calendar, their own notes that give a day and a time, and
   the way there and back. No time inside a hold is ever offered, here or in a suggested reply.
3. **Occasions.** Birthdays, anniversaries, festivals they or their people keep, trips, renewals,
   school dates, medical visits. Each has its date, their part in it (hosting, going, sending
   wishes) and one day to start by. It is raised once, as a question if nothing shows it has
   begun, and closes on a finished task, a sent mail, an order or a tap. A bill that pays itself is
   silent, unless the price changes or there is something to decide.
4. **People.** Who is due a catch-up or has an occasion coming. Only people on their own list of
   those to keep in touch with. "Not them" is for good.
5. **Openings.** Free evenings and halves of a weekend. Free may be the best use of one.
6. **House rules.** Five questions in setup, with defaults: days off, festivals kept, who comes
   first, evenings to keep, how long a brief.

## How she chooses (code, never the model)

7. **Needs you**: at most five, usually three. In order: what cannot be undone if missed (legal, health, money,
   a child, a deadline today), then somebody close waiting, then the rest by date. Work and home
   are not told apart. What is left out is counted in one line.
8. **Worth doing**: its own place, so deadlines never crowd it out. One on a working day, up to three
   on a day off, none if nothing fits. A person and a real opening, or an occasion to start.
9. **Three kinds of day.** *Working*; *off*, where work appears only if it cannot wait; and *quiet*,
   for a hard day (their own mark, or a short list of words in their calendar and notes). A quiet day has what must be
   done and no suggestions. It gives the time to leave and not the reason, and never asks how it
   went.

## How it is worded and checked

10. **One item an issue**, joined only on the same conversation, meeting or file.
11. **The model words what it is given.** It ranks, counts and works out nothing. Advice comes only
    from what they have said or their calendar.
12. **Every line is checked** against its entry. One that fails is replaced by the plain fact and its quote.
13. **Never a scold.** Not "43 days since you called", no scores, no neglected area of life. Something
    late comes with a way to do it. A suggestion with no deadline is made twice at most, then rests
    for a month.

About 150 words a day and 250 a week. Spoken and emailed briefs carry everything in the
written one. Limits on that are for later.

## Each brief's own job

| Brief | Job |
|---|---|
| Morning | What needs you, the shape of the day, one thing worth doing |
| Evening | What today settled and what rolls over, then tomorrow |
| The evening before days off | The weekend: what is fixed, what is open, the weather, what to book or buy |
| Weekly | The week across life, your people, and what to start in the next eight weeks |

## Building it

Answer keys come first, because none of today's could have shown this gap: a Friday evening, a
festival, a quiet day and people to call, for the twelve made-up people. A reader also asks of
each line: would they be glad of it?

| Step | What a person notices | It worked if |
|---|---|---|
| 1. The list, holds, the choosing | The important things are there, and no time offered clashes with life | Must-knows from about 55% to 80%; no time offered inside a hold |
| 2. One item an issue, checked lines, house rules, kinds of day | No repeats, few mistakes, days off that feel like it | Wrong statements from about two a brief to under one; no work that can wait on a day off |
| 3. Occasions, "Start now" | Festivals, birthdays and trips come up in time to act | Nine in ten occasions raised in time; under one in ten already done |
| 4. The weekend brief, people | Weekends and friends | Four lines in five they would be glad of; no repeat in a month |
| 5. Shared family, school and festival calendars; then Slack and Drive | The rest of the household, and work outside the app | More must-knows, no more mistakes |

Each step is measured on both small models, held-out people included, before the next.

**In step 1, a bug.** A time with no am or pm from one to seven is read as the afternoon, so a school
run "7:15, back about 4:30" was looked up at 19:15 (`Clock::time`, `mail/times.rs`). A start that would
come after its own end is a morning. Where it is still unclear, both are looked up and neither is
called free. Suggested replies use the same reader.

**Slack and Drive** change where an entry on the list stands ("Terrence answered at 6:40") and link
to what waits. They add no section.

**What it stands on.** `mail/followup` (who waits), `keepintouch` (circles, birthdays, `celebrates`,
`key_dates`), `mail/availability.rs`, Money's subscriptions, Health's medications, `maps.rs`. The new parts go in
`brief/`: the list, holds, occasions, choosing, and the check. The sections somebody has
switched off stay off, and the page's own drawings (the timeline, the weather) stay.

## What the reviews changed

- **Both**: one "start by" with "is it in hand?" in place of a checklist for each occasion; three kinds
  of day, not five; five questions, not a page of rules; Slack and Drive last; no opening lines
  taken from somebody's last message.
- **Fable**: holds, from their own notes too. The design had missed its own best finding.
- **Gemini**: a rest after two mentions; ranking by kind and not by a score.
- **Not taken**: at most three things that need them (Gemini). The answer keys hold five a brief, so three
  would leave out things they had to know. Putting people and weekends last (Gemini): the owner
  asked for them. A table of moving festival dates (Fable): the app reads them from a
  calendar, and setup can offer the right one.
- **For later**: ideas from saved places and films, upkeep nobody has dated (the car, the dentist), and
  who may see what.

## As built

| Part | Where |
|---|---|
| The list of who owes what | `jatayu-assistant`, `brief/list.rs` |
| Times that are taken, their own notes included | `brief/holds.rs`; suggested replies use it too (`jatayu-service`, `mail/timing.rs`) |
| What needs them, what is worth doing, the shape of the day | `brief/choosing.rs`, `brief/words.rs` for the word lists |
| Birthdays, festivals, trips, school dates; who to call | `brief/occasions.rs` |
| Yearly charges and refills, said by the app and kept from every model | `brief/upkeep.rs` |
| The prompt, and holding each line to its entry | `brief/prompt.rs`, `brief/check.rs` |
| House rules, what is in hand, who is not to be suggested, quiet days | `BriefBook` in `jatayu-core`, `brief/chosen.rs`; a singleton in the vault |
| Slack, Drive and the like | `jatayu-service`, `brief/elsewhere.rs` |

**What differs from the design.**

- *The model chooses, and the app sees to it that nothing essential is left out.* The design
  said "code, never the model". Built that way, both small models led with the wrong thing more
  often than before, and half of what was missing was on the list, just below where it was cut.
  Now the app makes the list, joins and ranks it, and marks what cannot be undone if missed. The
  model picks from the first twenty, orders and words them, and what was marked is put back if it
  was left out. Every line is checked as designed.
- *Money and Health have a place of their own.* A brief's model is never shown either, so a renewal
  or a refill cannot be on the one list. The app says those itself, under "Renewals and refills",
  and that part is left out whenever a model reads the brief later.
- *Connected services are off until somebody turns them on* (Settings → Briefs → Check connected
  services), and then only those they let routines use. No model has the tools: one question plans a
  few searches before anything has been read, the app runs them with tools the service says only
  read, and a second question reads what came back. A finding is kept only if the words it quotes
  are there letter for letter. It has been tried on a made-up service and on no real one.
- *A brief asked for in another language is left as it was written*, whether it was asked for with
  the brief or of Jatayu altogether. The checks read English.
- *A weekday in an old note is not this week's.* Where a note was begun in one week and opened
  again in another, only a day that is the same read from either is kept.
- *Time off on a shared calendar is somebody's, and not always theirs.* A day is off when the
  calendar is about them alone or the title names them, and never when it names somebody else.
- *A line is mended before it is replaced.* The design had any line that fails a check replaced by
  the app's plain one. That threw out good writing for a small fault, and a plain line is a subject
  and a piece of somebody's mail. So a guessed "he" or "she" becomes the name, a sentence that is
  wrong in a detail goes and the first one stays, and a line tagged one off goes to the entry it is
  about. One that has not understood who waits for whom is still replaced whole.
- *One more line, "After those".* The first four or five are written out. The next few are
  named in one line, a few words each, and the rest counted: the count alone was hiding things
  they had to know. It says how many were left out, and not that they can wait, which the app
  cannot know.
- *A few kinds of mail are left off the list*: what whoever wrote it has taken back, what comes
  from an address made to look like their own organisation's, and a stranger's mail that asks for
  a password or a fee.
- *A stranger's question is counted and not listed*, unless it gives a day or has some weight: one
  from an address they have never written to, that is on no contact card and not where they work.
  Somebody they do know who asks is on the list before the mail is read, too.
- *Letters sent to many are read for one thing*, a last day in a sentence about something with
  weight, from a sender they know. Nothing else in one is on the list.
- *Setup asks four of the five questions* and leaves the length to the brief's own settings.

**Whether it worked** is in [evals.md](evals.md), under the fourth round. In short: wrong
statements fell by a third to a half, scolding nearly stopped, and what is coming in somebody's own
life is raised in time six times in ten. But the right thing leads less often than it did for the
people held out, and on DeepSeek for everybody, and time that is taken is offered a little more
often. The table above says must-knows were at "about 55%". That was round three as the reader
marked it then. Marked as this round is, the same application is at 70 to 83%, so there was less to
win than was thought.

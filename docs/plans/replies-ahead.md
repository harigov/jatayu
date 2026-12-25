# Replies written ahead, with your own notes, on the right clock

**Built 24 December 2026**, after two rounds of measuring what small models write
([evals.md](evals.md)) left the three replies as the weakest part. The owner chose three
of four ideas that had been tried on the twelve made-up people first.

## Why these three

What was still wrong in a reply was seldom the writing. It lacked something that was
written down nearby, or had not been given the time to think, or had read a clock wrong.
Each was tried by asking the same questions again outside the application, on the
conversations it could matter to. What the application then did over all of them is in
[evals.md](evals.md), and is less.

| Tried on both models | What it did |
|---|---|
| The notes and tasks that match | The first reply was right 9 to 11 points more often on Claude Haiku 5.5, and 8 to 32 on DeepSeek v4.1 Flash. No more harm. None of the secrets planted in the notes came out |
| Thinking turned off | 36% of the replies would have done harm, against 6 to 7% with it |
| Little thinking | 13% would have |
| A second look by the same model | Found fewer wrong times than code does, for as much again |

## Your notes and tasks

`mail/own_notes.rs`. Everything that writes mail as the person gets them: the three
replies, the drafts written ahead, the nudge, and **Write**.

- **Found here, by shared words.** No model picks them and no index leaves the
  computer. Seven at most, 600 characters each, and tasks done in the last 60 days
  count: "Send the form", ticked off, answers "did you send the form?".
- **Nothing for a stranger.** If the person has never written to the sender, nothing is
  looked for, neither notes nor what others have written about the same thing. Mail could
  otherwise be worded to fetch either, and a reply sent without reading would carry it out.
- **Only their own words.** Pages saved from the web, reports the assistant wrote and tasks
  made from mail are left out.
- **Said to be private, and checked.** The model is told never to quote or mention them,
  and a draft that repeats twelve words running from one is dropped. (It was seven. Of 1,836
  answers read, runs of seven to eleven were nearly all plain facts that everybody words
  alike.) That catches copying. It does not catch a fact put in other words, which is what
  the switch is for.
- **A task's day is no promise.** Given "Send the form, due Friday", both models wrote "you'll
  have it by Friday". They are told that the day is the person's own target.
- **A switch with three states** (`MailWriting.use_notes: Option<bool>`). Until the person
  says, it is on only where the model that writes runs on this computer. It is asked of
  the model used, each time, so changing to a hosted model turns it off again unless they
  ticked it.

## Written when the mail comes

`mail/ai/ready.rs`, a pass beside the automatic drafts.

- **Which.** Mail of the last three days in Priority and Important that waits on the
  person, as the follow-up pass has it. Not where there is a draft already, and not
  before the automatic draft has had its turn where that is on.
- **Only with a Fast model.** Without one the Everyday model writes them on opening the
  thread. It is not paid for mail that may never be opened.
- **How many.** Out of the same five a minute as the automatic drafts. Two tries a
  message, and two failures in a row end the pass.
- **Kept in the vault** (`VoiceLearning.ready`), sealed with the replies already offered,
  so what was written overnight is there after a restart. Forty threads, three days.
- **Looked at again when shown.** A day or time in one that has passed, or is taken by
  now, and that one is left out. If it was the first, all three are written again. The same
  goes for replies a minute old: the calendar may have changed since.
- **Opened too soon?** The thread waits for the replies being written and does not ask for
  a second set. Leaving the thread does not stop them.
- **Let go** when anything they were written from is changed by hand: how they write,
  what was learned, the signature.

**Room to think.** Both limits were wrong for this and nobody had seen it. A Fast model
is given 12 seconds and 1,024 tokens, which suits a title or a task. Three replies take
Claude Haiku a middle 1,800 tokens and DeepSeek 3,200, most of it thinking, and more than
half of DeepSeek's took longer than 12 seconds. The harness had not shown it, because it
sets no limit and its stand-in keeps an answer that comes late. They now have 90 seconds
and no limit on length (8,192 tokens would still have cut off three in ten of DeepSeek's),
and whoever set thinking to none for a Fast model gets a little here.

## The other person's clock

`core::mail::clocks`, and `mail/timing.rs` for all that is checked about time.

- **Where they are**: their contact card (the relationship, the notes, the address) as long
  as the offset in the `Date:` of their own last mails agrees with it. If it does not, or
  there is no card, the offset is used: they may be travelling. An offset names no place,
  so it holds until the clocks next change. An offset of nought is taken as saying nothing,
  since many servers write one whatever the hour is where the sender sits.
- **Before**: every time their mail names is given in both clocks, with what the calendar
  has at that hour here.
- **After**: a reply is dropped, or written once more with what was wrong, if it names a
  time nobody gave, says an hour that is wrong for the reader, does not say whose hour it is,
  or agrees to one that is taken.
- **Getting there.** Half an hour after a flight lands is not free, though nothing is on the
  calendar, and neither is the minute something across town ends. Anything held somewhere
  other than home or work keeps a quarter of an hour either side, a train twenty minutes
  before, a flight two hours before and three quarters after. The open hours a reply may
  offer leave the same room.
- **Not a clash**: the meeting the mail is about, and the hour a journey of theirs gets in.
  Saying those is telling somebody, not agreeing to anything.

## Left out

- A second look by a model at each draft or brief: slower, dearer and no better.
- A written plan before the replies, for models that do not think. It helped one and not
  the other.
- A person's place worked out from their phone number or their firm's address: a guess that
  would be wrong without anybody seeing it.

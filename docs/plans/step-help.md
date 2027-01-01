# Help on every step, and presses that arrive

Status: built, 1 January 2027.

Sessions were being used on an iPhone paired with a computer that holds the vault. Four
things were wrong, and three of them were one thing.

## What was wrong

An iPhone puts an app to sleep with its connection open. By the time it wakes, the computer
or a router between them has dropped the connection, and nothing says so: the first request
after waking failed in under a millisecond with "error sending request for url (…)", or hung
until its two minutes were up, while a new connection worked at once. Reproduced here with
the same HTTP client. So:

- **Done on the lock screen** was queued and never sent. The press woke the app for an
  instant, the request went out on the dead connection, and the app slept again.
- **Finish** failed with a sentence about a URL.
- **Find a video** failed with the same sentence. YouTube itself had been fine.

The fourth was a wish: a description or a video on every step, without asking for each.

## The connection

`crates/jatayu-server/src/client/line.rs`. The client is replaced by a new one when nothing
has been heard for 45 seconds by the wall clock, when the app comes to the front, when a
request breaks, and when a request has waited four seconds, the old connection doesn't answer
"who are you?" and a new one does. The question is asked of both, not put on a timer, because
a slow network and a busy computer must not be taken for a dead connection.

A request is then sent once more if that is safe. Every command carries an id, and the
computer does one with an id to its end even when the connection it came on has gone, and
answers the repeat from that (`jatayu_service::idempotency`). Before, it stopped half way,
so an event could be at Google and not here, and sent again there would be two. A read's
answer is kept for a repeat only if it took two seconds: it may have been a model's, which is
paid for. The computer says it does this in its greeting (`Hello::finishes`); to an older one
only a session's presses are sent twice. Never sent twice: guesses at a password, a turn of
the assistant, chunks of an upload, and a list of reads that do more than read (`ONCE`, with
a test that asks about any new one by its verb).

No pings on the connection. They were tried, and freed only the second request; and on a slow
uplink they would cut a long request that was getting through.

The sentences say what happened and what to do. The address goes to the log.

## Done, and Finish

See "On the lock screen" in [design.md](../design.md) and "A session on the lock screen" in
[mobile.md](../mobile.md). Two choices worth knowing:

- The button's own work doesn't wait for the sending: on an iPhone the buttons do nothing
  until it returns.
- Finish with a word on how it went waits **in memory**, on its screen. Words are never
  written outside the vault, so the screen says to keep the app open. A lock in between keeps
  it, in memory still, for the same vault.

## Help on a step

`crates/jatayu-service/src/how_to/ahead.rs`.

- **When**: a session is started or changed for today, by somebody or by the assistant, or a
  saved one has been left alone for twenty seconds, since it is saved as it is typed.
- **What**: an exercise the library knows has its cues already and gets a video. Every other
  step is put to the Fast model, all in one question: up to four short lines on how it is
  done, and the words a video would be looked for by. Either can be nothing, and that is kept
  too, so "Drink a glass of water" is asked about once.
- **What YouTube is told**: the library's name for the exercise, or the model's words. Never
  the step's own. The model is told to give none for anything personal, and words with an
  address or a long number in them are thrown away whatever it says. The web search is not
  fallen back on, as it is on a press: nobody is waiting, and it may cost money.
- **How much**: twelve videos a start, a second apart. Either one refusing leaves both alone
  for fifteen minutes. What YouTube had nothing for is asked again after thirty days.
- **Where it is kept**: `StepHelp` in the video book, beside which video shows what. Losing it
  loses nothing.
- **Off**: Settings → AI features → Sessions. The buttons go on working.

## Left out

- The Apple Watch: an app of our own there is the only way to join a session from it.
- No way to edit a description. A step's own "how" says it in the person's words.
- Not tried on a real iPhone yet, nor with a real model on somebody's own steps.

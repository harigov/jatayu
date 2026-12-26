# Doing it, then saying so

December 2026. Changes `proactive-assistant.md`, `goals-and-plans.md` and the
"keep" question of `agent/gate.rs`.

Asked to plan a day, Jatayu asked "should I create this?", and put up cards headed
"Keep this?" over a wall of field names. Moving something it had scheduled itself
took another question. The person's words: just schedule it, then tell me when it
is and let me say if I want it changed.

## The rule

**A person's own time is Jatayu's to arrange.** It makes and moves tasks'
dates and reminders, time blocks, and events with nobody else in them, without
asking, in a chat and on its own. Then it says what it did and when, once.

It still asks before anything that:

- tells somebody else: an event with guests, a mail;
- deletes, where the person's settings say to ask;
- becomes Jatayu's own instructions after it has read other people's words: a
  memory, a skill, a routine, a task given to Jatayu to do;
- changes what they decided: a goal's strategy, a pinned or time-sensitive item.

**The exception is how Jatayu works.** A change to a prompt that learns from what
the person does (see [learned-prompts.md](learned-prompts.md)) is not left to
Jatayu's own time. The model writes the change, but it is told to the person before
it takes effect, in the next brief, and it can be undone. A lesson is a change to
what Jatayu does, and the person should hear of it first, however small it is.

## What changed

- **A reminder is not a question.** Reading the calendar counts as reading other
  people's words (an invitation is written by whoever sent it), so every task with
  a reminder made after looking at the day asked first. A reminder on a person's own
  task only shows them that task's title at a time, so it no longer asks. A task
  given to Jatayu still does: its words are what Jatayu will act on.
- **Moving Jatayu's own task** to another time does not ask. Changing what it says
  still does.
- **Moving an event with guests** when the person has just asked for that event to
  be moved does not ask again, even after the calendar was read, when their
  message says to move it and could mean no other. `agent/moving.rs` reads that
  from the message, without a model. It has to be a request to move something
  from its first word on, with no "if", "but" or "not" in it; and what comes
  between "move" and the time it goes to has to be this event's title and people,
  all of it, and no other event's coming up. "Move my dentist appointment to
  January 5" does not let the January planning move, nor does "move my gym
  session to after lunch with Sam" move the lunch. Anything less plain
  ("something came up, can you move lunch?") is asked about: one tap.
  Only a move: an invitation, new words or a cancellation ask.
- **On its own** (the nightly review, a look during the day), it can now create and
  move events with nobody else in them, not only time blocks, within the same
  twelve changes a run. Each is in **What Jatayu did** with **Undo**. An event is
  on its account's server, where anybody may change it, so the change keeps the
  event as it was and as it was left (`EventChange`): Undo looks at the server's
  copy, refuses when it has been changed since, and otherwise deletes what was
  made or puts back what was there. It says what it cannot take back: a series
  that was moved, or an event that had guests.
- **Nudge moves sessions too.** Nudge used to suggest a move of a session it had
  written itself. Now both Nudge and Push move it. Push also chases.
- **It tells them.** When a run changed their schedule, one notification says so:
  the change itself when there is one, a count with a list when there are more
  (`jatayu-service/src/told.rs`, the `schedule` source). A tap opens it. What was
  done at night is said in the morning. The run is told not to send a message of its own saying the same.
- **In a chat** it acts, then says what and when, and that they can ask for a
  change. No "Shall I...?" first.

## Cards that can be read

`agent/plain.rs` writes what a call would save as a person would: the thing's
name first, then when it is (`Due: Fri 26 Dec`), then the rest, one fact to a
line, lists as lists. Ids and empty fields are left out; every word that would be
saved is still there, since the card is what the person agrees to. On a phone the
notification has the first lines and **More** has the rest.

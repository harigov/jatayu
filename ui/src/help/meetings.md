---
title: Meetings
about: Notes written from your calls, and a brief before you go in.
group: What Jatayu does for you
settings: meetings
order: 5
related: calendar, notes, privacy, ai-models
words: meeting notes, transcribe, transcription, record a call, otter, granola, fireflies, zoom, google meet, teams, minutes, note taker
---

Jatayu can record a call, write it up as a note with action items, and tell you beforehand who’s coming and what to raise. Recording needs the desktop app on a computer, and nothing is recorded until you turn meeting notes on. A phone that keeps its own vault has only the brief, template, speaking score and voices in [Settings → Meetings](settings:meetings), and you record your voice on a computer.

## Turning on meeting notes

1. In [Settings → Models](settings:models), choose a speech model under **Speech**. On your computer, audio never leaves it. With a provider, audio is sent there.
2. In [Settings → Meetings](settings:meetings), turn on **Take meeting notes**.

On a Mac, hearing the other side of a call needs macOS 14.6 or later. Before that, only your microphone is recorded. On Linux, the other side of a call is only heard with PipeWire running.

## Recording a meeting

About a minute before a calendar event with other people invited, Jatayu offers to take notes. Press **Start recording** in the mini window, or **Take notes** in Jatayu. When the event has a call link, a second button joins the call too. All-day events and time marked free don’t count. On a Linux computer or a Mac, Jatayu also asks when another app starts using the microphone. On Windows it can’t tell yet, so it goes by your calendar. On Windows and a Mac the notification has no buttons: click it, then answer in Jatayu, in the mini window or from the tray or menu bar. You can also:

- choose **Take notes** on the event in [Calendar](help:calendar);
- choose **Record a call** in the menu of the [Notes](help:notes) list, for a call that isn’t on your calendar.

**When calls start** in [Settings → Meetings](settings:meetings) changes this. **Off** never offers. **Ask** is the default. **Always** records every meeting with others on the calendars you choose, without asking, so tell the people in them. A locked computer never starts by itself. When another computer could record, one left untouched for 5 minutes, and not on the call, doesn’t either: it asks instead.

**Not now** skips one offer. In Jatayu, **Never for this meeting** stops offers for the whole series. With **Ask**, you can also turn on **Start recording automatically after you join**, which starts after 15 seconds unless you cancel.

## While it records

One computer records each meeting, and says it is recording only once it has started. Audio that couldn’t be sent to the computer with your vault is sent in the background, so keep Jatayu open until it says it arrived.

A timer in the app bar shows it’s recording, with **Stop** and **Discard**. Discard deletes the audio and writes no note. Your microphone is one track and the computer’s sound another, so wear headphones. If Jatayu says it can’t hear the call, check your sound output.

When the meeting is over and the call goes quiet, recording stops by itself. You can turn that off in Settings. Once the note is written, the audio is deleted. The transcript stays with the note.

Once Jatayu has learned what you don’t keep, some next steps aren’t suggested as tasks. The note keeps every one, and lists these under **Left in the notes**, each with why and a **Make a task** button.

## Names and templates

A voice Jatayu can’t place appears as “Unknown 1”. Choose **Who is this?** to name it, and rewrite the summary if you like. **Match voices to names** in [Settings → Meetings](settings:meetings) recognizes people next time. It is off by default, and voiceprints stay in your vault.

Deleting a voice there also removes it from past meetings, and **Delete all voices** removes every one. Switching matching off asks whether to do that too. The names you gave stay, and backups made before still hold the voices.

The **Template** setting decides the note’s headings and what goes under each. **Words to spell right** in [Settings → Models](settings:models) helps with names and product words.

## Briefs before meetings

With **Prepare a brief before each meeting with other people** on, you get the agenda, who’s coming and what you meant to raise, shown on the event in [Calendar](help:calendar). When Jatayu offers to take notes, the brief comes with the offer. You can also press **Prepare brief** on an event. It draws on your mail and notes.

With **Look up organizations on the web** on as well, Jatayu searches for an organization you have nothing on, and sends only its name. It does this only while web search is on for Jatayu, in [Settings → Web search](settings:web).

## How you spoke

Your note can show your pace, pauses, loudness and share of the talking, for you only. It needs at least 150 words and a minute of your voice. **Leave this meeting out** removes it from charts and experiments.

A **Speaking score** is off until you turn on **Score how well you put things** in Settings. It rates clarity, concision, structure and word choice, and sends some of your words, with what led to them, to the model you choose. To chart the scores, run **Check on past meetings** against your own ratings, then turn on **Use the scores in charts**.

## What Jatayu does here

It offers to record, writes the note and suggests tasks, and prepares briefs. It never records unless you agree, start it yourself or have chosen **Always** or automatic recording. The transcript, and what goes into a brief, go to your AI provider; see [What leaves your computer](help:privacy).

## Questions

**Can my phone or a browser record a meeting?**
No. Record in Jatayu on a computer.

**Why wasn’t I offered notes?**
Check that **Take meeting notes** is on, **When calls start** isn’t **Off**, somebody else is invited, and you haven’t chosen **Never for this meeting**.

**Do the other people know?**
Jatayu doesn’t tell them. Say so, and follow the law where you and they are.

**Can I get the audio back?**
No. It is deleted once the note is written. Nor can Jatayu write a note from an audio file you already have.

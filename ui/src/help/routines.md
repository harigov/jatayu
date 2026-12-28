---
title: Routines and background work
about: Things Jatayu does on a schedule, or goes away to work on while you do other things.
group: What Jatayu does for you
settings: routines
order: 3
related: assistant, briefs, connections, notifications
words: automation, automations, cron, schedule, scheduled, recurring, agent, research, watch, monitor, jobs, tasks running
---

A routine is something Jatayu does for you on a schedule, described in your own words. “Every Friday at five, look over my week and write me a note.” Background work is a single longer job you ask for, such as research.

Both need [Assistant](help:assistant) turned on and an [AI provider](help:ai-models).

## Making a routine

1. Open [Settings → Routines](settings:routines), or **Routines** in the Assistant app.
2. Choose **New routine**. Before you have any, you can also pick one under **Start from one**.
3. Give it a **Name** and say **What it should do**.
4. Set the **Time** and **Days**. No day chosen means every day.
5. Choose **Save**.

You can also ask in a chat: “Make a routine that lists what is due every Monday.”

The same page lists your briefs and, if it is on, the nightly review.

## When it’s done

Every run is saved under **Background work** in Activity. Under **When it’s done** you can also have it:

- send a notification with the routine’s name only, with **Your phone**
- email the result from your mail account to itself, with **Email it to me**

With **Your phone** on, you can also choose **Call me with it** and **Ask me when it needs me**. **Your phone** appears once a phone or browser gets notifications.

## Running and checking one

Each routine has **Run now** and **History**. A run shows **Running**, **Done**, **Failed** or **Skipped**, and **See steps** opens everything it did. To pause a routine, choose **Edit** and turn off **On**. Your words are kept.

## With nobody watching

A routine runs while you are away, so it is careful:

- It doesn’t send mail without your yes. It can leave a draft for you.
- While **Ask before deleting anything** is on, it doesn’t delete without your yes.
- After reading something somebody else wrote, it moves, snoozes or files mail only if its instructions ask for that. What it did is listed at the end of its result.
- Turn on **Let routines ask me later** in [Settings → Assistant](settings:assistant) to have deletes and sends wait as suggestions.
- It can use a [connection](help:connections) only if you allow that connection for routines.

With **Ask me when it needs me**, it asks on your phone first. With no answer in 30 minutes, the delete or send waits.

## Background work

Ask in a chat, and Jatayu works on it while you do other things:

- **Research** a question. The answer is written into a note.
- A longer piece of work, such as planning a trip.
- A **watch**: “Tell me when this page changes.” It looks at a page every 15 minutes, and at a connected service every five. It stops after eight hours unless you say otherwise, and a week is the longest.

Research needs web access. Follow progress under **Background work** in Activity, where you can choose **Cancel**, **Stop watching** or **Open note**. You can keep chatting meanwhile. Background work doesn’t send mail or delete anything without your yes.

## When runs happen

Jatayu has to be running and your vault unlocked. On a computer, turn on **Show Jatayu in the tray** (the menu bar on a Mac) in [Settings → General](settings:general), so closing the window doesn’t quit. **Start Jatayu when you sign in**, there too, starts it after a restart. A phone that keeps its own vault runs routines only when the system lets it.

A run that is late by more than its allowance, 60 minutes unless you change **Run late by up to**, is **Skipped** with the reason. Runs happen one at a time.

## Questions

**Why didn’t my routine run?**
Look at its **History** or **Background work** in Activity. Usually the computer was asleep or closed past the time allowed.

**What does a routine cost?**
Each run is billed by your AI provider like a chat. A routine that runs often, or takes many steps, costs more. **Most steps per run** limits it.

**Can I delete the nightly review?**
No. Turn it off with **Let Jatayu review your day** in [Settings → Assistant](settings:assistant).

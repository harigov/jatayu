---
title: Calendar
about: Your events, and time set aside for work.
group: Apps
app: calendar
order: 3
related: tasks, meetings, connections, notifications
words: google calendar, iphone calendar, android calendar, phone calendar, outlook, icloud, fastmail, ical, ics, caldav, schedule, appointments, meetings, time blocking, timer, time tracking, invite
---

Calendar shows your events from other calendars beside the time you set aside yourself, with the tasks due each day. You can plan when to do something and see where the time went.

## Adding a calendar

Press **+** (**Add a calendar**) beside **Calendars** in the sidebar.

**The calendars on your phone (read-only)**

Do this in the Jatayu app on the iPhone or Android phone. Setup offers it, and so do **Add a calendar**, under **This iPhone** or **This phone**, and [Settings → Accounts](settings:accounts), under **On this phone**. Allow it when the phone asks, then check the calendars you want. Jatayu shows their events but can’t change them. The phone sends what changed while you use the app. An iPhone, or an Android phone that keeps its own vault, also does at times in the background. If you said no before, allow it in the phone’s settings for Jatayu.

**Google, by its private address (read-only)**

1. In Google Calendar’s settings, choose your calendar under **Settings for my calendars**.
2. Under **Integrate calendar**, copy the **Secret address in iCal format**.
3. In Jatayu, pick **Google Calendar**, paste it into **Calendar link** and press **Subscribe**. If you see tabs, this is under **From a link** (**Link** on a phone).

Jatayu shows the events but can’t change them or answer invitations. It fetches the address hourly. Anyone with the address can read the calendar, so keep it to yourself.

**Google, by signing in (you can make changes)**

Add your Gmail address in [Settings → Accounts](settings:accounts). If Jatayu asks for an app password, choose **Sign in with Google instead**. It takes about ten minutes, because you first create your own client ID with Google, following the steps shown. Publish that app as **In production**, or Google signs you out every seven days.

If the address is already there with an app password, remove the account and add it again. Removing it deletes the copy of its mail in your vault and changes nothing at Google.

**iCloud and Fastmail**

Add the account in [Settings → Accounts](settings:accounts) with an app password and leave **Calendar** on. Its calendars appear by themselves, and you can change events in them.

**Any other calendar**

Pick **Outlook**, **Apple Calendar** or **Another calendar** and paste its .ics address. These are read-only. **Import an .ics file** copies a file in once. An Outlook account you sign in to can be changed.

## Making and moving events

- Drag on an empty part of the day to make one. Drag it to move it, or its bottom edge to make it longer. On a phone, press and hold first: an empty hour, the event, or its bottom edge.
- A repeating event asks whether you mean only this one or more of the series.
- **Guests** can only be added on a calendar from an account. Saving sends the invitations.
- A YouTube link in the description plays under it.
- Only the organizer can change an event. Answer an invitation in [Mail](help:mail).

**D**, **W** and **M** switch between day, week and month. The arrow keys move earlier or later, and **T** returns to today. On a phone, swipe left or right to move between days, weeks and months, and pinch to make the hours taller or shorter. The week is a list there.

## Where new events go

At first, new events go to the **Jatayu** calendar. Those are time blocks kept in your vault and never sent to Google, Apple or Outlook. To use another calendar, choose it under **New events go to**.

## Setting time aside for tasks

**To schedule**, in the side panel, lists open tasks with no time booked. **Ctrl+Shift+B** (**⌘⇧B** on a Mac) shows or hides the panel. Drag a task onto the calendar, or click it to take the next free time. The block is as long as the task’s estimate, or an hour without one. On a phone, tap **To schedule**, then a task.

## Tracking what you’re doing

At the top of the side panel (on a phone, under **To schedule**), start tracking the event or block under way, or type what you’re doing. This runs a clock until you press **Stop**, and then puts the time on the calendar. A clock started on your computer shows on your phone too.

**Start** on a block, or on an event named exactly like something saved, opens a [session](help:sessions).

## Keeping calendars current

Account calendars refresh every five minutes and subscribed addresses hourly. Calendars from a phone change when the Jatayu app on it next runs. A phone that keeps its own vault refreshes the others when Jatayu runs, so they can be hours behind. To fetch now, choose **Refresh now** in a calendar’s menu. A failed refresh keeps the events you had.

The same menu hides a calendar, sets its **Color** or **Area**, or unsubscribes. Unsubscribing removes its events from Jatayu and leaves the original alone.

## Reminders and deleting

Jatayu reminds you 10 minutes before a timed event, or at the event’s own alerts. Change this under **Calendar** in [Settings → Notifications](settings:notices). To stop event reminders, choose **Never** and turn off **Use each event’s own alerts**.

A deleted event or block usually waits in [Recently deleted](settings:trash). Events with guests and whole repeating series on an account calendar do not, so they can’t be brought back.

## What Jatayu does here

Ask it to find a free time, add or move an event, or set time aside. It does it, then says when it is, so you can ask for another time. It asks before a change that tells guests, unless you just asked to move that event by name. It can prepare a brief before a meeting and offer to take notes: see [Meetings](help:meetings).

## Questions

**Why can’t I change an event?**
It came from a subscribed address or from your phone, someone else organized it, or the account needs signing in again. The event says which.

**I signed in to Gmail. Where is my calendar?**
An app password covers mail only. Add the calendar by its private address, or sign in with Google as described above.

**What does the Jatayu calendar send out?**
Nothing to other calendar services. [Privacy](help:privacy) lists everything that leaves your computer.

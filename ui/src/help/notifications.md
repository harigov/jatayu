---
title: Notifications
about: What reaches you, where it reaches you, and when it stays quiet.
group: What Jatayu does for you
settings: notices
order: 7
related: assistant, mail, devices, routines
words: alerts, reminders, do not disturb, focus, quiet hours, mute, push, badge, away, out of office, call me, email me
---

Jatayu tells you about reminders, events, mail and anything waiting on your answer. You choose what may interrupt you and where. Everything is set in [Settings → Notifications](settings:notices), in four tabs: **Reminders**, **Sources**, **Quiet times** and **Devices**.

## Reminders and events

Under **Reminders**, choose where your task reminders go: **This computer**, **Your phone** or **Both**. **Your phone** includes any browser with notifications on. A phone that keeps its own vault has no such choice. **Calendar events** sets how long before an event you’re told, and **Use each event’s own alerts** keeps the ones set in your calendar.

**Time-sensitive tasks** are reminded a week, three days and one day before, that morning, two hours before, then daily until done.

## Tapping a notification

A tap opens what the notification is about. A question opens ready to answer, something said in a chat opens that chat at its newest message, and a reminder, mail or event opens the task, message or event itself. Anything else opens in [Activity](settings:activity) with its words. When a tap needs explaining, Jatayu says why it opened, with **Show in Activity**. If what it was about has gone, Jatayu says so. In Activity, **Open** beside a notification takes you to the same place.

On Linux and Windows, clicking a notification opens its subject while Jatayu is running. On a Mac it brings Jatayu forward. On a phone or in a browser, a mail notification opens the message, where you can archive, mark read and reply. The notification itself has no buttons for mail; on a computer, the mini window shows new mail with **Archive**, **Mark read** and a box to reply in.

## When a notification says little

| It reads                                                                         | What it means                                                                             |
| -------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| “New message.”, “Reminder.”, “Needs your answer.” or “Open Jatayu to read this.” | The words are private and this phone keeps them off the screen, or there were none to add |
| “Something new in Jatayu.”                                                       | The phone is set to hide the words                                                        |
| “Open Jatayu to see what this is.”                                               | It couldn’t be opened. On an iPhone, unlock it once after a restart                       |
| “You have a new notification.”                                                   | The iPhone didn’t run Jatayu’s part, or the app is out of date. Update it                 |

To find out what one was, tap it, or open [Activity](settings:activity) and choose **Notifications**. See [Activity](help:activity#if-you-tapped-a-notification-and-dont-know-what-it-was).

## Choosing what notifies you

Under **Sources**, open a kind of thing to set **How much it matters** and where it reaches you. **Mute** stops new notifications from that source.

| How much           | What it means                                                              |
| ------------------ | -------------------------------------------------------------------------- |
| **Low**            | Never interrupts. Saved for your brief or your return                      |
| **Normal**         | Ordinary news. Can wait while you’re away or busy                          |
| **High**           | A question, a decision or something stuck                                  |
| **Must reach you** | Keeps trying until you answer or see it: computer, then phone, then a call |

A call needs the phone app and **Let Jatayu call me** turned on in [Settings → Assistant](settings:assistant).

For new mail, choose per account in [Settings → Accounts](settings:accounts) under **Notify me about**. It starts at **Important mail**.

## Getting notifications on your phone

1. [Connect your phone](help:devices#connecting-a-phone).
2. On the phone, open [Settings → Notifications](settings:notices), then **Devices**.
3. Turn on **Notifications on this phone**. In a browser, press **Turn on notifications for this device**.
4. Press **Send a test**.

On an iPhone or iPad using the web app, add it to the Home Screen first. **What notifications show** can hide the text of private ones: mail, health, money and accounts.

If your vault is on a computer, it has to be running and unlocked to send anything new. In the phone app, **Reminders and events even when your computer is off** (**Reminders while Jatayu is closed** on a phone with its own vault) lets the phone keep the next three days of tasks, deadlines, events and medication doses.

With your vault on a server and no computer open, turn on notifications on a phone or browser, or nothing can reach you.

Times in reminders, notifications and briefs follow **Clock in notifications**, 12-hour or 24-hour, under [Settings → General](settings:general).

## Quiet hours

Turn on **Quiet at night** under **Quiet times** and set **From** and **To**. Jatayu then won’t call, and speaks aloud only for what must reach you. Notifications still reach your phone. Jatayu never calls at night. With quiet hours off, night means 10 PM to 7 AM.

Jatayu sees Do Not Disturb on GNOME, KDE and Windows. It can’t see a Mac’s Focus, so its mini window can still appear; turn that off under **Devices**.

**Interruptions an hour**, on the same tab, starts at 8. Over the limit, less urgent ones wait and arrive together. It counts only what Jatayu sends on its own. 0 means no limit.

## Being away

Turn on **I’m away** under **Quiet times**, with **Back at** if you know. Things that need you go to your phone or an open voice chat, and the rest waits.

## Keep me posted

Say “keep me posted by voice until I’m back”, or add one under **Sources** with what it’s about, where to reach you and for how long. Press **End** to stop it early. A request you made isn’t held back by the hourly limit.

## When your phone can’t be reached

Choose an account under **Email me from** and Jatayu emails the notification from that account to its own address. Nothing is emailed until you choose one.

## Icon badge

**Icon badge**, under **Devices**, adds up the tasks, unread mail and waiting results you choose into one number on Jatayu’s icon. An Android phone counts notifications itself, so there is nothing to choose there.

## What Jatayu does here

It picks where to reach you by where you are: aloud if you’re talking to it, on your computer if you’re there, otherwise your phone. It doesn’t tell you about your own actions anywhere else. See what it sent and where under **Notifications** in [Activity](settings:activity).

## Questions

**Why didn’t a notification arrive?**
Check **Notifications** in Activity first, then whether the source is muted, **I’m away** is on, or you were over the hourly limit. See [troubleshooting](help:troubleshooting).

**Can somebody else read them on the way to my phone?**
Notifications through Jatayu’s relay are encrypted so only your phone can read them. If you use your own Apple push key, Apple can read their text.

**Do briefs still arrive if Jatayu is locked?**
Yes, if only the window is locked, by itself or with **Ctrl+L**. After **Lock** in the app bar, or once **Forget the key after** has passed, briefs, mail and routines wait until you unlock the vault.

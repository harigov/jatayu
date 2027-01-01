---
title: Screen time
about: Where your time on screens goes, with limits when you want them.
group: Apps
app: screentime
settings: screentime
order: 14
related: goals, devices, privacy, connections
words: digital wellbeing, app usage, time tracking, focus, block websites, blocker, rescuetime, app limits, focus mode, distraction
---

Screen time shows which apps and websites had your attention, on which computer or phone, and for how long. It blocks nothing unless you set a limit. If it isn’t in the app bar, turn it on in [Settings → General](settings:general).

## What counts

An app counts while its window is in front, you have used the keyboard or mouse in the last few minutes, and the screen isn’t locked. A website counts while it’s the tab you’re viewing. Background windows and tabs don’t count. Video playing in the front tab does.

## Setting up your computer

A computer records only once you say so. Choose **Screen time** among your apps in setup, or press **Record this computer’s screen time** on the Screen time page or in [Settings → Screen time](settings:screentime). Jatayu keeps the apps you use, their window titles and for how long, in your vault. Each computer is turned on by itself, and one that was already recording carries on.

A Mac hides window titles until you allow Screen Recording; Jatayu takes no pictures for this. Quit and reopen Jatayu afterwards. On some Linux desktops only some apps are seen, and the setting says so.

Nothing is recorded while Screen time is switched off in [Settings → General](settings:general).

On GNOME, choose **Install the GNOME extension**, then log out and back in. If it says it’s turned off, press **Turn it on**.

## Counting websites

Websites need the browser extension. Without it, the time shows as the browser.

1. Open [Settings → Connections](settings:connections), go to **Browser** and pick yours.
2. Press **Get the extension**, then follow the steps shown to add it. For Firefox, download it from the releases page. Firefox removes the add-on when it quits, and Safari allows it only until Safari quits.
3. Press **Connect a browser** and paste the code into the extension’s options.

## Counting your phone

In the Jatayu phone app, open [Settings → Screen time](settings:screentime) and turn on **Record this phone’s app usage**. Android asks for **Usage access**, and the phone appears as its own device. An iPhone can’t be counted yet: Apple has to allow it first. Websites you open on a phone count as the browser, and website limits don’t apply there.

## Reading the pages

- **Summary** shows a day, week or month, by category, app, site and device.
- **Timeline** shows one day, hour by hour, on each device.
- **Apps & sites** lists everything seen in the last 30 days. Rename a row, give it a category, or **Ignore** it to leave it out of totals. **Delete history…** deletes its time on every device, forever.
- **Categories** sets the names, colors and order of the charts.

A day, week or month is compared with the one before only after it has ended, so today shows no comparison. On a phone, swipe **Summary** or **Timeline** left or right to move through time, and put a finger on a chart to read it.

## Setting limits

Open [Settings → Screen time](settings:screentime), then **Limits** and **Add a limit**. Choose websites, apps, days and hours, and one kind:

| Kind          | What happens                                         |
| ------------- | ---------------------------------------------------- |
| Minutes a day | Closes for the rest of the day once the time is used |
| Sessions      | Stays closed until you start a timed session         |
| Block         | Closed whenever the limit applies                    |

Who holds you to it depends on where you are:

- **Websites:** the browser extension, counted per browser.
- **Android apps:** **Focus guard**, which needs the permissions it lists. If you installed Jatayu from a file on Android 15 or later, first open the phone’s Settings → Apps → Jatayu → ⋮ → **Allow restricted settings**.
- **iPhone apps:** not yet, for the same reason.
- **Apps on a computer:** not blocked.

## Deleting and keeping less

Under **History** in [Settings → Screen time](settings:screentime), **Delete screen time** removes the last hour, today or everything, on every device, forever.

You can also turn off **Keep window titles**, or keep titles for a shorter time. Times stay, so reports and goals keep their history.

## What Jatayu does here

When you ask, Jatayu can read totals by app, site and category, but not window titles, and it can’t change anything. What it reads goes to your AI provider. A [goal](help:goals) can be measured by screen time, such as under an hour of social media a day.

## Questions

**Does it take screenshots or log what I type?**
No. It keeps the app, the website, the window title and the times.

**Why are websites missing?**
No browser extension is connected. Check the list of browsers in [Settings → Screen time](settings:screentime).

**Why is nothing counted on GNOME?**
The extension isn’t installed or is turned off, or you haven’t logged out since installing it.

**Why didn’t a limit block an app on my computer?**
Limits cover websites and phone apps only.

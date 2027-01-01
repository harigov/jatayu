---
title: Feed
about: The sites, newsletters and podcasts you follow, in one reading list.
group: Apps
app: feed
settings: feed
order: 10
related: mail, library, briefs, files
words: rss, atom, reader, news, podcasts, subscribe, hacker news, substack, youtube, opml, read later, pocket, player, transcript, episodes
---

The Feed gathers what you follow into one list, so you don’t have to visit each site. Stories are kept with your vault for reading offline, and it checks for new ones while your vault is open. A phone that keeps its own vault checks only when Jatayu runs.

## Following something

Press **+** (**Follow something**), then pick a way:

- **Address**: paste a site or feed address. Blogs, news sites, Substack and YouTube channels work.
- **Hacker News**: the front page, Show HN, Ask HN or everything above a number of points.
- **Mail**: newsletters you already receive.
- **OPML**: bring your list from another reader, or **Export OPML** (**Share OPML** on a phone) to take it out.

To find something new, use **Browse podcasts and feeds**.

A newsletter isn’t copied. Reading it here marks it read in Mail too.

## Reading

Lists can show **Unread**, **In progress**, **All** or **Saved**. Open a story to read it, then use:

- **Save** to keep it past its clean-up date.
- **Fetch the full article** when a site sends only a preview.
- **Listen** to have it read aloud.
- **Summarize**, which needs an AI provider.
- **Add to Library** or **Keep in Practice**.

**Reading settings** changes the font, size and page color on this device.

## Podcasts and the player

An episode is downloaded before it plays, into your Files folder under Feed. By default Jatayu downloads the newest episode of each show and moves it to Recently deleted a week after you finish it. Change this in [Settings → Feed](settings:feed), or for one show: right-click it, or press and hold it, and choose **Source settings…**.

On a connected phone or computer, episodes play from the computer with your vault, so it has to be on. On a phone that keeps its own vault, new episodes wait while you’re on mobile data, unless you turn on **Download new episodes over mobile data** in [Settings → Feed](settings:feed). One you play downloads; if Jatayu closes first, it downloads when you play it again. Adding to Up Next by itself waits the same way.

The player keeps going while you move between apps. It has speed and a sleep timer, and **Ask about this** pauses so you can ask Jatayu about what you’re hearing, by voice or by typing. Jatayu finds **Topics** you can jump between from an episode’s chapters or, with a Fast model, its transcript.

By default an episode is transcribed the first time you play it. The transcript comes from the publisher when there is one. Otherwise your speech model makes it, and with a provider for speech the episode’s audio is sent there. Change this under **Transcribe episodes** in [Settings → Feed](settings:feed).

**Up Next** is your play queue for episodes, articles and files. Drag to reorder it, on a phone by the handle. Swipe one left there to remove it. While your phone is asleep, it goes from episode to episode and stops at an article. In the phone apps, a reading has no lock screen or headset buttons, and the sleep timer may not stop it while the screen is locked. Episodes do both. On some iPhones, audio Jatayu made can’t be resumed from earbuds after a pause.

## Recommended

**Recommended** ranks recent unread stories. Describe what you want more or less of under **What I want more or less of** in [Settings → Feed](settings:feed), on the **Recommended** tab. Ranking by your topics needs a model; without one, newer stories and shows you finish come first.

## Stopping and cleaning up

Right-click a source, or press and hold it, for its menu. **Unsubscribe…** asks a newsletter’s sender to remove you; messages you have stay in Mail. **Unfollow…** removes a source and its stories from the Feed, saved ones included. Downloaded episodes stay in your files.

A read story is removed after 30 days and an unread one after 90. Saved stories stay. When you follow something you get what its feed lists, however old; after that, an item already dated further back than unread stories are kept is left out. Newsletter messages stay in Mail unless you turn on moving them to Trash in that source’s settings.

## What Jatayu does here

- Ask it what’s new, to follow a site or to add something to Up Next.
- It can summarize every new story, or turn each into audio, if you turn that on for a source.
- **Keep these out of the inbox**, off by default, archives a newsletter’s new issues in Mail.

A [routine](help:routines) can send you a summary, for example every weekday morning.

## Questions

**Why is there a red dot on a source?**
The last refresh failed. Point at it to see why. You’re notified only if a source that used to work has been failing for a day, or when you press Refresh. A source that fails for 30 days pauses itself.

**What if a feed moves?**
Jatayu tries to find the new address on the site and switches to it. If it can’t, paste the site’s address to follow it again.

**Why did a story disappear?**
It passed its clean-up age. Save the ones you want to keep.

**Where is my daily podcast set up?**
In [Settings → Briefs](settings:briefs).

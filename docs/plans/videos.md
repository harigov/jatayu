# Videos

Built in December 2026. The owner asked for a video for each app and for the
things that cross them, good enough that somebody who has watched them uses
Jatayu like a person who has had it for a year, and for them to be on the
website, in the app's help and in setup.

## Which there are

Eighteen, about two minutes each, in the order of `launch/video/lessons/order.json`:

- **Start here**: Your first day, Get around fast
- **Apps**: Mail, Plan your work (areas, goals, projects, tasks and the calendar
  together), Goals that move, Notes and Library, Files, Feed, Health, Screen time
- **What Jatayu does for you**: Working with Jatayu, Briefs, Meeting notes,
  Voice, Writing help, Your phone's keyboard, In your browser, Routines

Money and Practice have none yet.

## What was decided

1. **They teach; the launch film sells.** Each starts from something a person
   struggles with, shows the quickest way through it and its key, shows the part
   most people never find, and says what Jatayu does alone and what it asks
   first. It ends with three things to do today.
2. **The real app, one person's week.** Every screen is the interface itself on
   demo data, and all of them show the same invented person
   (`launch/video/capture/sam/README.md`). Nothing in the product changes for a
   video. A claim that is not true of the code is not made.
3. **The app's own look.** Paper, the default theme, close enough to read on a
   small player. The launch film stays in Dusk.
4. **Streamed, not shipped.** Together they are bigger than the app. They are on
   the website, whose files come from the `learn-videos` release at deploy time,
   as the film's do from `launch-film`. A phone and a browser window get them
   the same way.
5. **Nothing is asked for until Play is pressed.** So the card in help has no
   still of the video: it is drawn from the app's symbol and color. The row in
   `privacy.md` says what a press sends.
6. **One site.** `media-src` in both window policies names `https://getjatayu.app`
   and nothing else, and `media_may_only_come_from_here_and_the_website` holds
   them to it. If the site moves, both change with `SITE` in `videos.ts`: a
   redirect to another address is refused.
7. **Setup offers one, on its last screen.** Before that a person is in the
   middle of something. It never plays by itself.
8. **Jatayu can offer one too**: `search_help` answers with the videos of each
   page it found.

## How the player behaves

- Press a card and it opens over the page and plays. Space plays and pauses, the
  arrow keys go five seconds back or on, Esc closes it, and closing gives the
  keyboard back to the card.
- Opened during a conversation or dictation, it waits for its Play button: the
  open microphone would hear it. While it plays, nothing that was put down for a
  conversation is picked up over it.
- It stops for a voice conversation and for dictation, as the audio player does,
  and under a phone's app lock. It closes when the vault locks.
- When it can't play it says so, with **Try again** and **Watch on our
  website**. The Learn page does the same, and tells that apart from a video
  that isn't there yet.
- Turned on its side, a phone gives the whole screen to the picture.

## Where things are

| | |
|---|---|
| Making one | `launch/video/lessons/README.md` |
| The list the app has | `ui/src/lib/help/videos.json`, written by `node scripts/lessons.mjs data` |
| The card, the player | `ui/src/components/help/VideoCard.svelte`, `VideoPlayer.svelte` |
| The Learn page | `site/learn/`, written by `site/_build/learn.mjs` |
| What the deploy fetches | `site/_build/fetch.sh`, run by `.github/workflows/pages.yml` |

## When the app changes

A video that shows a screen that has moved is worse than none. When a change
renames a button, moves a screen or alters a key that a video uses, film that
beat again (`--only=`), or record its line again, and put the new file on the
release. `lessons/<id>.mjs` says which words and screens each uses, so a search
for a button's name finds the ones it is in.

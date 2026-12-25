# The lessons

Short videos, about two minutes each, that teach one app or one skill to somebody who already has Jatayu. Everything in them is the real interface, driven in a browser on demo data, with Jatayu's voice over it. They are on the website's Learn page, at the top of the matching Help page in the app, and one of them is offered at the end of setup.

`order.json` says which there are and in what order. A lesson is one file, `lessons/<id>.mjs`: what is said, and what happens on screen while it is said.

## Making one

From `launch/video/`, with Node 24 and Google Chrome:

```sh
# once: a frozen copy of the app to film (see "The app that is filmed")
node capture/lesson.mjs mail             # film it: public/lessons/mail/
node scripts/lessons.mjs script mail     # count and check the words
node scripts/lessons.mjs compile mail    # put the pictures on the words; says what is late
node scripts/lessons.mjs sheet mail      # contact sheets of finished frames: out/lessons/mail-N.jpg
python3 scripts/lesson-audio.py mail     # the voice (ElevenLabs; run `script` first)
node scripts/lessons.mjs render mail     # out/lessons/mail.mp4
python3 scripts/lesson-watch.py mail     # the finished film with its captions, a frame every 2 s: out/lessons/watch/
node scripts/lessons.mjs encode mail     # out/web/learn/: mp4, webm, captions
node scripts/lessons.mjs data            # index.json, which the website and the app's help are made from
```

A beat whose words have not been recorded yet, or have changed since, is timed by a close guess and is silent, so a lesson can be finished before its voice is paid for. `--only=beat,beat` on the filming command photographs those beats and only plays the others through.

`render` leaves `out/lessons/mail.made.json` beside the film: its length, captions, chapters and words. `encode` and `data` go by that, never by a script that has changed since, and refuse a film with a silent beat. `data` also writes nothing while a lesson in `order.json` has no film, because a list with a hole in it would take a video off the website and out of the app; `--partial` leaves it out on purpose.

Before a film goes out, somebody who had no part in it watches it: every sheet from `lesson-watch.py`, then the words against the code. They find what the maker cannot: a step that needs a setting nobody mentioned, a key that does nothing on this page, a claim that is only true with something unsaid. After a correction the film is watched again, because corrections break things too.

`sheet --at=12.5,30` makes full-size stills of those seconds and takes the other sheets away, so run a plain `sheet` last. Sheets do not choose their frames for `t.words` lines: look at those moments with `--at`.

## What a lesson file holds

```js
export default {
  id: 'mail',                      // the file's name
  title: 'Mail',                   // on the title card, 1 to 3 words
  promise: 'Answer who’s waiting. Clear the rest.',   // under it, up to 8 words
  about: 'Find the mail that needs you, reply in seconds, …',  // one sentence, for the website
  app: 'mail',                     // whose colour it is: --app-<app> in ui/src/styles/theme.css
  symbol: 'mail',                  // the icon: a name in ui/src/lib/symbols.ts
  help: ['mail'],                  // help pages (ui/src/help/) it belongs on, the main one first
  read: { '/': 'slash' },          // optional: how a word is read where that is not how it is written
  open: { section: 'mail' },       // how the app is opened: openWorld() in capture/world.mjs
  stage: async (t) => {},          // optional: get things ready, nothing filmed
  beats: [ { id, chapter, say, film, pause, recap } ],
}
```

A **beat** is one or two spoken sentences and what is seen meanwhile. `quotes: 'sam'` on one gives the whole sentences between “ and ” to Sam’s voice: somebody talking to Jatayu. `chapter` starts a new part: 2 to 5 words over the window, and a line in the video's list of chapters. The last beat has `recap` in place of `film`: three things to try today, each `{ text, on }`.

`film(t)` drives the page. `t.page` is Playwright's. What each method does is written over it in `capture/lesson.mjs`; the ones used most:

| | |
|---|---|
| `t.look(target, { on, pad, max })` | move the camera to something; `null` is the whole window |
| `t.click(target, { on, settle, then })` | glide the pointer there and press |
| `t.point(target, { on })` | glide there and stay (a tooltip shows) |
| `t.press('e', { label: 'Archive', on })` | press a key and show its cap on screen; `keys: ['Ctrl', 'K']` for a chord |
| `t.type('words', { target, on, cps })` | type, letter by letter |
| `t.reveal(target, { on })` | scroll until it is in sight |
| `t.mark(target, { on, for })` | a gold ring round it |
| `t.drag(from, to, { on })` | drag |
| `t.change(fn, { on })` | change state from code, then show it |
| `t.stream(text, put, { on })` | words arriving |
| `t.expectTurn()` then send, then `t.turn([...])` | play an answer of the assistant's, with steps and approval cards |
| `t.later(seconds)` | let the clock move, so an Undo or a toast runs out |
| `t.use(name, opts)` | go to another surface: a phone, a desktop, a browser |
| `t.words('…', { on })` | a line under the window, for what no screen can show |

**`on` puts a thing on the narration.** It is a word of the beat's `say` (`'Priority'`), its second time (`'send#2'`), its end (`'snooze>'`, or `'send>#2'`), seconds from the beat's start, or `'end'`. Letter case and punctuation do not matter. Without `on`, a thing follows the one before. A ring ends with its beat. A click needs about 0.7 s after whatever came before it, and `compile` says when something lands late: move its word, or drop a step.

A target is a Playwright locator, a selector, a rect in CSS pixels, or a list of those.

`t.words` and the cap of a key are drawn in the same place, at the foot of the picture: one has to be gone before the other comes.

`read` changes what the voice says and never the caption. It is looked up without the punctuation at a word's end, so a word that is only punctuation, like the `?` key, or one word read two ways (“read” as “red”) needs an invisible joiner (U+2060) after it, in `say` and in `read`. `render` takes the joiner out of the captions.

Now and then a machine that is busy photographs the page a second time where nothing changed, and what follows without an `on` comes about 0.4 s later than in the last take. Put `on` on anything that has to land on a word.

## Staging

`openWorld` opens the app in the Paper theme at 1280×800, on Monday 7 December 2026 at 08:20 in Lisbon, with chance seeded. The demo data comes from the app's own mock backend (`ui/src/lib/mock/`), and:

- names of real companies are swapped for invented ones as the page loads (`NAMES`);
- everything in it is Sam's: their mail, plans, notes, files and health, in `capture/sam/`, whose README says what is true of them;
- no app shows a badge (`open.badge: true` brings them back), and Practice is off so the app bar fits (`open.appsOff` names others);
- `open.rewrites` swaps more text in the mock's files, `open.append` adds code to the end of one (the module's own variables are in reach), and `open.answers` answers a command yourself. The code in `answers` and `append` runs in the page, so it can use nothing from the lesson's file.

For Jatayu over other apps, `capture/desk.mjs` is a desktop with plain windows and Jatayu's real cards and writing help. For a phone, `t.use('phone', { kind: 'phone', section: 'mail', mobile: true })`; a finger is drawn there in place of the arrow (on another kind of surface, with `touch: true`). The phone's own keyboard is the real one on a headless Android phone: `capture/keyboard.mjs`.

Product code is never changed for a video. If the app cannot do something, the lesson does not say it does.

## What is said

These teach: somebody who has watched should be able to do the thing without looking it up, including the parts most people never find. So each has a problem a person has, the quickest way to deal with it, the key that does it, and what Jatayu will and will not do on its own.

- 230 to 300 words, 90 to 128 seconds. One idea a sentence. Short, common words, said the way a friend who knows the app would say them.
- `docs/plans/words.md` holds: American spelling, sentence case, one name for each thing exactly as the app has it, no “simply”, “just”, “easily”, “please”, “successfully”, no exclamation marks, no em dashes, curly quotes. Contractions, always.
- Say Jatayu in the third person. Say “you”. Sam is only ever seen, never spoken about; Sam is they.
- Name the button or the key as it is on screen, at the moment it is on screen. Never read out a menu.
- Every claim is true of the code today. If something needs a setting, a model, a permission or an account, say so in half a sentence or on the picture (`t.words('Settings → Models → Speech', …)`), or leave it out. This is what viewers stop at most.
- Say what leaves the computer, or what Jatayu will not do without asking, once, where a person would wonder.
- Start with the reason, not with “In this video” or “Welcome”. The first beat is heard over the title card for two seconds, before the window is up. End with the recap, whose three lines are things to do today.
- No two beats in a row begin the same way. No jokes that need a wink, no slogans.

## What is seen

- Nothing on screen contradicts the voice: counts, names and times agree from beat to beat.
- The window is small on a web page, so the camera is close whenever something is read or pressed (`look` at the part in use, `max` 1.5 to 2), and wide only to show where a thing is. It moves for a reason, two or three times a beat at most.
- One thing happens at a time. The thing being talked about is in the picture, still, and not under the pointer, a ring or a key cap.
- No real company, product or person. No text that is filler. No error, spinner or empty state, unless it is the point.
- Read the finished frames with `sheet`, all of them, at full size where text matters.

## The app that is filmed

Filming a copy of the app that nobody is editing keeps a take from changing under itself. `JL_URL` says where it is (default `http://127.0.0.1:5461`). To make one: `git archive HEAD ui | tar -x -C <somewhere>`, link `node_modules`, and run `vite` there with watching and hot reload off.

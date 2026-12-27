# Capture contract

Everything on screen in the film is a real screen of the app, captured from
the UI's mock backend, staged at capture time. Read `../../storyboard.md` (the
script, v4) and `../../../docs/plans/words.md` for what things are called. The
code-check reports in `~/.cache/jatayu-launch/check/` are from Dec 5: still
useful for how a thing is staged (`capture.md`: URL switches, stores, chat-turn
injection, voice bar, panel rewrite, clock), wrong wherever they name a file,
a selector or Matrix.

## Rules
- **Never edit product code** (`ui/`, `crates/`). Stage everything from your
  capture script: the app's own stores via `window.__jl.mod(path)` (exact-URL
  import), mock commands, `page.route` module rewrites for the panel's fixed
  samples, injected CSS for cosmetic-only things (hide the demo hint).
- Dev server: `http://127.0.0.1:5461` (vite, mock backend), a frozen copy of
  the interface. It is shared; do not stop or restart it. By yourself later,
  serve one from `ui/` with
  `PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH CHOKIDAR_USEPOLLING=1 npx vite --port 5461 --strictPort`
  and wait for "ready".
- The mock's modules are in `/src/lib/mock/` (`mock-mail.ts`, `mock-files.ts`,
  `mock.ts`...). A `context.route` rewrite that matches the old path never runs
  and says nothing: assert that each one was applied.
- Node: `PATH=$HOME/.nvm/versions/node/v24.13.0/bin:$PATH node capture/scenes/<you>.mjs`
  from `launch/video/`. Use `capture/lib.mjs` (open, unlock, installHelpers,
  shot, sequence, rects, settle, done). Don't open windows on the real display.
- Theme **dusk**, viewport 1440x900 at DPR 2 (2880x1800 images) unless a shot
  needs otherwise. One browser context per film day (`open({ day })`): the
  mock seeds from page-load time.
- Shots of another size say so in their sidecar: Sunday's calendar is 2048x1152
  at 1.875x and its brief 1600x900 at 2.4x (both 3840x2160); Friday's rail is
  1440x900 at 3.5x (5040x3150), because the film goes in until that panel fills
  the frame; the phone is 390x844 at 3x; the iPad 1194x834. Pass `imgW`/`imgH`
  from the sidecar to `AppWindow`.
- `monday-phone` and `keyboard-marta` read their frames from `src/timeline.ts`
  and are in time with the words: if a voice line is recorded again or its cue
  moves, shoot them again. What is typed and answered in a capture is
  `ON_SCREEN` in `src/captions.ts`: change one and that scene is shot again too.
- Persona: Sam Weatherby (they/them), Lisbon. Assistant is always "Jatayu"
  (never "Alma"). Ana is **Ana Ferreira** <ana@ferreira.example.com>. No real
  third-party brands legible on screen (The Economist, GitHub, Amazon, MIT
  Technology Review, TLDR, Netflix, Spotify, Blue Bottle...): restage or
  rename to fictional ones, or frame them out. Every address
  and site on screen, a person's too, is on a name nobody can register:
  `something.example.com` or `something.example` (Sam is
  <sam@studio.weatherby.example.com>, Seneca's letter is at
  `openletters.example`). Never a made-up name on a real ending. No street, no
  telephone number and no shop that could be a real one, either: a place is
  "Tinta Press" or "The new studio" and no more, and `rollcall-stage.mjs` stops
  if a mail it opens has a street in it.
- The week is one week. Its events are `WEEK_EVENTS` in
  `scenes/opening-data.mjs`, which the Sunday brief and the roll call's calendar
  both draw from: Monday 11:00 Cover review (Marta Quintela, Tinta Press),
  Wednesday 14:00 Print proofs, Thursday 11:00 Studio plans (Ana) and 15:00 the
  picture-book pitch. A new event goes there, or Sunday's "Four meetings this
  week" stops being true. Wednesday 17:30 is kept for Vera only once Sam has
  said so on Sunday, so never in the roll call; and Friday has no time set
  aside in any calendar, because Friday's brief finds the day free until dinner.
- A mark whose selector matches nothing waits for the page's whole timeout, two
  minutes: leave out the rect of a thing that is not there yet.
- Look at every image you produce (Read the PNG/JPG) and fix what looks
  broken, empty, cluttered, cut off, mid-animation, or unconvincing. Quality
  bar: an Apple keynote. Clean, uncluttered, purposeful.
- No tool card whose label is wrong ("Whatted was said"); real tool names only.
- Elapsed-time readouts freeze under the pinned clock: set startedAt/endedAt
  on injected turns.

## Outputs
- Stills: `public/shots/<scene>/<name>.png` + `<name>.json` (rects in image px).
- Actions: `public/shots/<scene>/<name>/0000.jpg...` + `index.json` (frames,
  fps 30, cursor track, rects). Capture only what the film needs (an action is
  1-3 s: 30-90 frames). Cursor: headless has none; return `{cursor:{x,y,down}}`
  from each step (CSS px) so the film draws one.
- Rects to record (`marks`): whatever the film should zoom into or point at
  (the brief card, the chat rail, the composer, the reply, a button to click).
- Your script(s): `capture/scenes/<group>.mjs`, re-runnable end to end.
- A manifest: `public/shots/<group>.manifest.json`, an array of
  `{ scene, name, kind: 'still'|'sequence', frames?, shows, beat, rects: [names], notes }`
  with one entry per asset -- the film's scene builders work from this alone.

## What the interface puts on top (Dec 24)
- Home asks once to **Save a recovery code**. Sam has one: turn it off in your
  staging (`onboarding.tookUp('recovery')` from
  `/src/lib/onboarding/onboarding.svelte.ts`, or have the mock's status say
  `recoverySet: true`), never by hiding it with CSS.
- **Needs you** on Home, the Assistant's count and the suggestions in Notes,
  Calendar and Tasks come from the demo's own proposals: empty them unless the
  shot is about them.
- The round Jatayu button at the foot of a page is the real way to the rail.
  Leave it, except in a crop where it lands on what the shot is about.
- The brief opens inside its card on Home (`overview.openBrief()`); there is no
  Brief page any more. The voice bar is `.voice[aria-label="Talking to Jatayu"]`,
  the message box says "Ask or tell Jatayu anything...". Prefer roles and
  classes to a placeholder's words.
- The Esc key on the voice bar's white **End** button is drawn pale on pale in
  Dusk. `opening-stage.mjs` gives its letters the button's own ink
  for the film; take that out once `VoiceBar.svelte` does it.
- To stop an animation on an exact frame, set it:
  `document.getAnimations().forEach((a) => { a.pause(); a.currentTime = i * 1000 / 30 })`.

## Groups and scenes
| group (script) | shots (folders) | film scenes | what |
|---|---|---|---|
| opening | `open`, `sunday` | open, sunday | the morning brief; the weekly brief, "Keep Wednesday evening for Vera" → the block lands |
| rollcall | `roll-mail`, `roll-calendar`, `roll-life` | roll, turn (its one window is `roll-mail/rail`) | three beats on the computer; the calendar is the week after the film's |
| monday-phone | `monday-phone` | monday | the player, voice mode, the talking point; the journal entry |
| browser-pool | `browser` | browser | the extension's side panel beside a made-up page (`browser-pool-page.mjs`) |
| tablet-book | `tablet` | tablet | the reader and Jatayu's panel at an iPad's size |
| health-workout | `health` | health | the last set on the phone; the body on the computer, before and after |
| keyboard-marta | `keyboard` | keyboard | the real Android keyboard, on the emulated phone of `phone-rig/` |
| thursday | `thu-card`, `thu-notes` | thursday | before and after the meeting |
| friday | `friday` | friday | the rail request, the routine, the three proposals |
| friday-phone | `friday-phone` | friday, home | the call's chat in the phone app, the approval card, Send |
| home-screens | `home` | home | the same chat on a laptop, an iPad and in a browser; **Lock**; the lock screens. After `friday-phone` |

`rollcall-stage.mjs` exports `TRANSFORMS` and `rollcall-art.mjs` exports
`sketches`, which other groups use to clear real names out of the mock and to
draw Sam's files: keep both. `friday-words.mjs` holds what is said and written
on Friday, for the desktop and the phone alike.

Images are framed by rects: read them from the sidecars. Where a scene has
numbers typed into it, they are of the screens before Dec 24 and have to be
measured again.

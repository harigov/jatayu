# Film design guide (for scene builders)

The film should feel like an Apple product film: calm, confident, unhurried.
Nothing is cluttered, and every second shows something real.

## Frame and ground
- 1920x1080, 30 fps (`theme.ts`). The 9:16 social cut is 1080x1920; read
  `useLayout()` (`lib/layout.tsx`) and lay out for `tall` too.
- Ground: `<Backdrop>` (midnight + a slow drifting gold glow). Never flat black,
  never busy.
- The app lives in `<AppWindow>`: a captured still or frame sequence with a
  continuous camera (`cam` keyframes in *image px*: `{at, rect, pad}` frames a
  rect, `{at, cx, cy, zoom}` explicit, `{at, full:true}`) and an optional
  pointer (`cursor` keyframes in image px; `click: true` plays the press + ring).
  Captures are 2880x1800 (1440x900 CSS at 2x). Zoom stays crisp up to ~1.8;
  never above 2.4.
- Where a camera comes to rest, no line of text is cut by the window's edge:
  rest it between the app's own columns, or narrow the window to the column it is
  about. Moving
  through a word is fine.
- Default window: 1560x975 centred. When a caption shares the frame, scale the
  window down (0.82-0.9) and give the caption the top band (y 70-200) or the
  left third. In tall layout, use the window as a cropped viewport (e.g.
  1000x1240) framing the relevant rect, captions above/below.

## Motion
The review of v3 was that everything moved slightly too fast, which made it
odd. So, in v4 (the numbers are in `pace.ts`, and a scene uses those):
- One thing moves at a time. While the camera moves, nothing types, lands or is
  pressed; when it has stopped, at least half a second (`PACE.rest`) goes by
  before the next thing happens.
- No camera move is under 1.3 s (`PACE.move`), and one that changes what the
  shot is about takes 1.8 s (`PACE.bigMove`). Fewer moves, longer: at most two
  in ten seconds. Zoom gently: a push of 1.0 to 1.6 is plenty.
- Things arrive over about a second (`PACE.arrive`), from no further than 30 px
  away. No pops, no overshoot.
- What is captured plays at the speed it really had (`rate` 1 or less, never
  more). Typing is 12 characters a second (`PACE.cps`).
- A finished state (an answer, a card, a sent message) is held for at least
  1.6 s (`PACE.hold`) once it is complete, and long enough to be read twice.
- Easing: `glide` for camera, `rise` for things arriving, `fall` for leaving
  (`lib/ease.ts`). No linear moves, except a drift too slow to notice.
- A held shot may drift: zoom +1-2% over all of it. Nothing more.
- Between scenes: the old one goes, there is only the ground for a moment, and
  the new one comes (`lib/through.tsx`, 24 frames), so that no two captions lie
  over each other. What has to be seen is in place from frame 24 to 24 before the
  end. The one plain crossfade is Friday into home, where the same phone stays.
- Cuts inside a scene: a crossfade of 16-24 frames. No wipes, spins or flashes.
- One capture never replaces another in a single frame: 10-16 frames of
  crossfade, the new over the old, or a slide of about 20 when a chat moves up.
- A caption is held still for about a third of a second a word once it is whole,
  and nothing else that has to be read moves meanwhile.
- Only show the pointer for real human actions (a click, a drag, typing), and
  give it a second to get there.

## Type
- `<Caption>` (words rise and un-blur, then drift up and fade); `<Eyebrow>`
  for the gold day labels (SUNDAY...). One idea per caption, ≤ 8 words,
  sentence case, one gold accent word at most.
- Variants: `hero` (104), `title` (76), `line` (58), `sub` (40), `eyebrow`.
- The four screens (phone, browser, iPad, keyboard) use `<SayDay>`, so that they
  are seen as a set.
- Captions and VO never compete: a caption sits before or after a spoken line,
  or is the line's 2-3 key words, never a long text while someone talks.

- The 9:16 cut's subtitles sit low, over the picture. Where what is spoken of is
  down there, the cue has `over: true` (`timeline.ts`) and its subtitle goes to
  the top.

## Sound
- VO clips from `public/audio/vo/*.wav` (manifest `public/audio/manifest.json`)
  at the cue frames the timeline gives you; phone-band versions on the call.
- SFX sit under everything (volume 0.35-0.8): `ui_click` on pointer clicks,
  `key_typing` while typing, `card_pop` when a card lands, `whoosh_soft` on
  big moves, `phone_ring` on the call, `sent_swoosh`, `lock_click`.
- Music is one track under the film (added at the top level, ducked under VO).

## Truth
- Every screen is the real app (captured). Motion graphics may frame, zoom,
  point and caption -- never invent app UI. On a phone, Jatayu is its own phone
  app and always a capture: `AppScreen` in `components/Phone.tsx`. The one drawn
  screen is the phone's own
  incoming call (`IncomingCall`), which no app draws: in no maker's likeness,
  saying only what the phone is told, "Jatayu is calling".
- Captions come from `captions.ts` and VO from the storyboard (`../../storyboard.md`).
- "Phone app coming soon" or "iPad app coming soon" (`<Soon>` in
  `components/Devices.tsx`) stands by a phone or a tablet as long as it is there.
- `node scripts/scene.mjs <scene> [social] sheet|video` shows one scene before
  the others have their screens (the whole film bundles only when all do, and not
  while one is being shot). `all` in place of a scene is the finished cut.

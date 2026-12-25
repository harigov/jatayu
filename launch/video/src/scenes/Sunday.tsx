import React from 'react'
import { AbsoluteFill, Audio, Easing, interpolate, Sequence, staticFile, useCurrentFrame } from 'remotion'
import { Backdrop } from '../components/Backdrop'
import { Eyebrow } from '../components/Caption'
import type { CamKey, Rect } from '../lib/camera'
import { clamp, fall, rise } from '../lib/ease'
import { useLayout } from '../lib/layout'
import { FPS } from '../theme'
import type { SceneSpec } from '../timeline'
import weekly from '../../public/audio/vo/j02_weekly.json'
import keepfree from '../../public/audio/vo/s01_keepfree.json'
import brief from '../../public/shots/sunday/brief.json'
import briefTall from '../../public/shots/sunday/brief-tall.json'
import calBefore from '../../public/shots/sunday/keep-free-before.json'
import voiceSeq from '../../public/shots/sunday/keep-free-voice/index.json'
import type { SceneProps } from './registry'
import { Bloom, Frame, Halo, Shot, Spotlight, toViewport, viewWithArcs, type Arc, type Hole } from './Sunday-parts'

// Sunday -- the weekly brief, then "Keep Wednesday evening for Vera."
//
// Home, with the brief opened in its card, is read along with Jatayu's voice:
// the camera lands on each item a beat before it is said and holds while it is
// spoken, and a feathered spotlight lifts the very line on screen:
//   "Four meetings this week -- Thursday's the big one"  the headline;
//   "with Ana at eleven"  the Thursday line ("Studio plans with Ana at 11"),
//       under it, and met again on the way down;
//   "Wednesday evening is free: a good time for bike practice with Vera"  the
//       bold Vera sentence, with "Vera rides without stabilisers" (Goals this
//       week) lifted on "Vera";
//   "And your car insurance is due on Thursday"  the insurance line.
// After the last word a slow dissolve to the calendar week, wide, with the
// rail in voice mode. While Sam speaks the camera settles on a frame holding
// Wednesday's empty evening, the "Bike practice with Vera" task in To
// schedule and the rail's top, with those three lit; Sam's turn and the
// create_time_block card arrive, the block lands on Wednesday (pop + gold ring)
// as the task leaves the list, and the camera goes to the block and holds.
//
// Everything is derived from spec.vo, spec.marks and spec.duration, the clips'
// word timings and the captures' sidecars, so a re-paced timeline or a fresh
// capture moves the scene with it.

type Words = { words: { word: string; start: number; end: number }[] }
const norm = (s: string) => s.toLowerCase().replace(/[^\w'-]/g, '')
/** Frame offset (from the clip start) of the nth occurrence of a word. */
function wordAt(w: Words, word: string, nth = 0, edge: 'start' | 'end' = 'start') {
  let n = 0
  for (const x of w.words) if (norm(x.word) === norm(word) && n++ === nth) return Math.round(x[edge] * FPS)
  throw new Error(`no word ${word}`)
}
const cueAt = (spec: SceneSpec, id: string, fallback: number) => spec.vo.find((c) => c.id === id)?.at ?? fallback

const linear = (t: number) => t
const grow = (r: Rect, px: number, py = px): Rect => ({ x: r.x - px, y: r.y - py, w: r.w + 2 * px, h: r.h + 2 * py })
/** Ping-pong over lo..hi so that frame `end` shows `hi`. */
const pingPong = (f: number, end: number, lo: number, hi: number) => {
  const n = hi - lo
  const k = (((end - f) % (2 * n)) + 2 * n) % (2 * n)
  return hi - (k <= n ? k : 2 * n - k)
}

// ---------------------------------------------------------------- captures
const BRIEF = 'shots/sunday/brief.png' // 3840x2160, the window as it is
const BRIEF_TALL = 'shots/sunday/brief-tall.png' // same render, whole page
const BW = briefTall.width
const BH = brief.height
const BTH = briefTall.height
const VOICE = 'shots/sunday/keep-free-voice' // 3840x2160 (2048x1152 at 1.875x), a frame for every film frame
const CW = voiceSeq.width
const CH = voiceSeq.height
// What happens in it, by captured frame, as the capture says.
const CAP = {
  quiet: voiceSeq.film.hearing - 1,
  speak: [voiceSeq.film.hearing, voiceSeq.film.understanding - 1],
  work: voiceSeq.film.understanding,
  turn: voiceSeq.film.heard,
  block: voiceSeq.film.block,
  last: voiceSeq.frames - 1,
}

// The lines the voice reads (image px, brief-tall): the sidecar has the box of
// each one's own words.
const B = briefTall.rects
const R = {
  headline: grow(B.headline, 18, 6),
  thuLine: grow(B.thursday, 16, 4),
  veraLine: grow(B.veraLine, 16, 4),
  goalVera: grow(B.goalVera, 16, 4),
  insurance: grow(B.insurance, 16, 4),
}
/** The middle of the column the brief is set in. */
const COL = B.vera.x + B.vera.w / 2
/**
 * A camera on that column with the frame's top edge at `top`, `left` of its
 * middle (all in the window's own px). The edges are set by hand between two
 * lines of the page, so no line is cut in half where the camera holds.
 */
const onColumn = (zoom: number, top: number, left = 0) => ({
  cx: COL - left * brief.dpr,
  cy: top * brief.dpr + BH / zoom / 2,
  zoom,
})

// The calendar with the rail open. The block fills Wednesday 17:30-19:00
// exactly, so its rect is also the empty evening's. The task's row in To
// schedule is gone by the sequence's last frame, where its rects are measured:
// keep-free-before, the same window before the first, has it.
const V = voiceSeq.rects
const BLOCK: Rect = V.block
const ROW: Rect = calBefore.rects.toSchedule
const RAIL: Rect = V.rail

export const Sunday: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const { tall, W: FW, H: FH } = useLayout()
  const D = spec.duration

  // ------------------------------------------------------------ timing
  // Camera moves are glides of at least MOVE frames (1.2 s) that arrive a
  // little before the words they show, then drift while those are said.
  const MOVE = 36
  const j02 = cueAt(spec, 'j02_weekly', 20)
  const s01 = cueAt(spec, 's01_keepfree', D - 160)
  const land = spec.marks?.blockLands ?? s01 + 78
  const w = (word: string, nth = 0, edge: 'start' | 'end' = 'start') => j02 + wordAt(weekly, word, nth, edge)
  const T = {
    four: w('Four'),
    thu: w("Thursday's"),
    one: w('one', 0, 'end'),
    with: w('with'),
    wed: w('Wednesday'),
    vera: w('Vera'),
    veraEnd: w('Vera', 0, 'end'),
    and: w('And'),
    end: w('Thursday', 0, 'end'),
  }
  const sam = (word: string, edge: 'start' | 'end' = 'start') => s01 + wordAt(keepfree, word, 0, edge)
  const S = { keep: sam('Keep'), wed: sam('Wednesday'), vera: sam('Vera'), end: sam('Vera', 'end') }

  // After "...due on Thursday." a slow dissolve (XF frames) to the calendar,
  // wide, settled a breath before Sam's first word.
  const XF = 26
  const cut = Math.min(T.end - 6, S.keep - XF - 10)
  // Sam's turn shows as their last word ends; "Working it out" just before.
  const turn = Math.min(S.end + 1, land - 16)
  const tWork = turn - 4

  // ------------------------------------------------------------ window
  const ww = tall ? FW - 80 : 1560
  const wh = Math.round((ww * 9) / 16)
  const wx = (FW - ww) / 2
  const wy = tall ? Math.round(FH * 0.3) : 136
  // a breath of scale on the whole window across the scene
  const breathe = interpolate(f, [0, D], [0.992, 1.008], clamp)

  // ------------------------------------------------------------ brief camera (brief-tall image px)
  // 1. the window whole -> the headline with the week's lines under it, for
  //    "Four meetings this week -- Thursday's the big one"
  const aHead = 44
  // 2. after "the big one," an arc down the week in lines, with the Thursday
  //    line in frame all the way for "with Ana at eleven", settled on the Vera
  //    sentence (the Goals line in view) before "Wednesday evening is free..."
  const down: Arc = { from: Math.max(aHead + 30, T.one - 8), to: 0, dip: 0.12 }
  down.to = Math.max(down.from + MOVE + 10, Math.min(T.wed - 12, down.from + 60))
  // 3. a gentle push onto the insurance line, there just before "And your car
  //    insurance is due on Thursday", held through the dissolve
  const aIns = Math.max(down.to + 40 + MOVE, T.and - 2)
  const briefKeys: CamKey[] = [
    { at: 0, cx: BW / 2, cy: BH / 2, zoom: 1.0 },
    // from under the row of buttons to Friday's line
    { at: aHead, ...onColumn(1.76, 223, 10) },
    { at: down.from, ...onColumn(1.81, 226, 10), ease: linear },
    // from Wednesday's line to the goals
    { at: down.to, ...onColumn(1.94, 614) },
    { at: aIns - MOVE - 2, ...onColumn(2.0, 614), ease: linear },
    // from Thursday's
    { at: aIns, ...onColumn(2.11, 650, 8) },
    { at: cut + XF, ...onColumn(2.17, 650, 10), ease: linear },
  ]
  const briefArcs: Arc[] = [down]
  const vBrief = viewWithArcs(f, briefKeys, briefArcs, BW, BH, ww, wh)
  const vBriefTall = viewWithArcs(f, briefKeys, briefArcs, BW, BTH, ww, wh)
  // brief.png (the window at its own height) hands over to the tall render once
  // the push has left the sidebar and the corner button behind
  const hand = Math.round(aHead * 0.55)
  const tallIn = interpolate(f, [hand, hand + 8], [0, 1], clamp)
  const xT = interpolate(f, [cut, cut + XF], [0, 1], { ...clamp, easing: Easing.inOut(Easing.quad) })

  // read-along spotlight on the brief: [rect, in, out]
  const lit: Array<[Rect, number, number]> = [
    [R.headline, T.four - 2, down.from + 8],
    [R.thuLine, T.with - 4, T.wed - 4],
    [R.veraLine, T.wed - 4, T.and - 6],
    [R.goalVera, T.vera - 4, T.and - 6],
    [R.insurance, T.and - 4, D],
  ]
  const holes: Hole[] = lit.map(([r, a, b]) => {
    const o = Math.min(
      interpolate(f, [a, a + 12], [0, 1], { ...clamp, easing: rise }),
      interpolate(f, [b, b + 14], [1, 0], { ...clamp, easing: fall }),
    )
    return { ...toViewport(r, vBriefTall), a: o }
  })
  const dim = 0.36 * interpolate(f, [T.four - 2, T.four + 14], [0, 1], { ...clamp, easing: rise })

  // ------------------------------------------------------------ calendar
  // The capture runs in the scene's own time, eaglet and all: Listening from the
  // cut to Sam's first word, the dot swelling while they speak, "Working it
  // out", the turn, the create_time_block step, the block (the task leaves To
  // schedule in the same frame), "Speaking", the reply. Each stretch is laid to
  // the words it belongs to, so at these cues every frame is shown once; it ends
  // when the camera has left the rail, and the calendar is still from there.
  const capIndex = (fr: number) => {
    if (fr < S.keep) return pingPong(fr, S.keep - 1, 0, CAP.quiet)
    if (fr < tWork) return pingPong(fr, tWork - 1, CAP.speak[0], CAP.speak[1])
    if (fr < turn) return CAP.work + (fr - tWork)
    if (fr < land) return Math.floor(interpolate(fr, [turn, land], [CAP.turn, CAP.block], clamp) + 1e-6)
    return Math.min(CAP.last, CAP.block + (fr - land))
  }
  const cap = capIndex(f)

  // wide first (the whole week, To schedule and the rail), then while Sam
  // speaks a push to the frame that holds all three things in play (the rail's
  // top, the task in To schedule, Wednesday's evening), there a beat before
  // the turn appears; it holds still as the block lands, then glides into the
  // block and holds there (>= 1.5 s), pushing in a little, to the end
  const aPlay = turn - 6
  const toBlock = { from: land - 2, to: land - 2 + MOVE + 2 }
  // (the frame is held by the rail's top right corner, just inside its border,
  // and the push while it holds keeps it there; at this zoom its left edge
  // falls between two of the page's buttons)
  const play = (zoom: number) => ({ cx: RAIL.x + RAIL.w - 6 - CW / zoom / 2, cy: RAIL.y + 6 + CH / zoom / 2, zoom })
  // The block, held by the frame's top left corner: the hours' numbers just in
  // at the left, and the top just over the morning's first meetings, at 11.
  const HOUR = BLOCK.h / 1.5
  const near = (zoom: number) => ({ cx: V.grid.x + 38 + CW / zoom / 2, cy: BLOCK.y - (17.5 - 10.87) * HOUR + CH / zoom / 2, zoom })
  const calKeys: CamKey[] = [
    { at: cut, cx: CW / 2, cy: CH / 2, zoom: 1.0 },
    // (whole until the push: the sidebar's names run to within a few px of the
    // window's edge, so any zoom here cuts them; `breathe` keeps it alive)
    { at: aPlay - MOVE - 6, cx: CW / 2, cy: CH / 2, zoom: 1.0, ease: linear },
    { at: aPlay, ...play(1.245) },
    { at: toBlock.from, ...play(1.255), ease: linear },
    { at: toBlock.to, ...near(1.97) },
    { at: D, ...near(2.1), ease: linear },
  ]
  const vCal = viewWithArcs(f, calKeys, [], CW, CH, ww, wh)
  const bloomT = interpolate(f, [land, land + 36], [0, 1], clamp)

  // markers: Wednesday's empty evening as Sam names it (the block lands in
  // it and the bloom takes over), the task's row on "Vera" (gone by the frame in
  // which the row has left the list, so it is never round an empty one)
  const halo = (a: number, b: number, out = 12) =>
    Math.min(
      interpolate(f, [a, a + 12], [0, 1], { ...clamp, easing: rise }),
      interpolate(f, [b, b + out], [1, 0], { ...clamp, easing: fall }),
    )
  const haloWed = halo(S.wed - 2, land - 2, 8)
  const haloRow = halo(S.vera - 4, land - 7, 7)

  const showCal = f >= cut
  const showBrief = f < cut + XF

  return (
    <Backdrop>
      <AbsoluteFill>
        <Eyebrow text="Sunday" at={4} style={{ position: 'absolute', left: wx, top: tall ? wy - 80 : 72 }} />
        <Frame w={ww} h={wh} style={{ left: wx, top: wy, transform: `scale(${breathe})` }}>
          {showCal && (
            <>
              <div style={{ position: 'absolute', inset: 0, filter: xT < 1 ? `blur(${(1 - xT) * 6}px)` : undefined }}>
                <Shot src={`${VOICE}/${String(cap).padStart(4, '0')}.jpg`} view={vCal} />
              </div>
              <Halo r={toViewport(grow(BLOCK, 4), vCal)} o={haloWed} />
              <Halo r={toViewport(grow(ROW, 4), vCal)} o={haloRow} />
              <Bloom r={toViewport(BLOCK, vCal)} t={bloomT} />
            </>
          )}
          {showBrief && (
            <div style={{ position: 'absolute', inset: 0, opacity: 1 - xT, filter: xT > 0 ? `blur(${xT * 10}px)` : undefined }}>
              {tallIn < 1 && <Shot src={BRIEF} view={vBrief} />}
              <Shot src={BRIEF_TALL} view={vBriefTall} opacity={tallIn} />
              <Spotlight id="sun-spot" w={ww} h={wh} holes={holes} dim={dim} />
            </div>
          )}
        </Frame>
      </AbsoluteFill>

      {/* sound: a soft move into the calendar, a tap as the turn lands, the block's pop */}
      <Sequence from={cut - 2} durationInFrames={30} layout="none" name="sfx:whoosh">
        <Audio src={staticFile('audio/sfx/whoosh_soft.wav')} volume={0.22} />
      </Sequence>
      <Sequence from={turn} durationInFrames={10} layout="none" name="sfx:tap">
        <Audio src={staticFile('audio/sfx/ui_tap.wav')} volume={0.22} />
      </Sequence>
      <Sequence from={land} durationInFrames={10} layout="none" name="sfx:card_pop">
        <Audio src={staticFile('audio/sfx/card_pop.wav')} volume={0.5} />
      </Sequence>
    </Backdrop>
  )
}

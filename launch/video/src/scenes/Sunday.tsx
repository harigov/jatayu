import React from 'react'
import { AbsoluteFill, Audio, Easing, Img, interpolate, Sequence, staticFile, useCurrentFrame } from 'remotion'
import { Backdrop } from '../components/Backdrop'
import { Eyebrow } from '../components/Caption'
import type { CamKey, Rect } from '../lib/camera'
import { clamp, fall, rise } from '../lib/ease'
import { PACE } from '../pace'
import { FPS } from '../theme'
import type { SceneSpec } from '../timeline'
import weekly from '../../public/audio/vo/j02_weekly.json'
import keepfree from '../../public/audio/vo/s01_keepfree.json'
import brief from '../../public/shots/sunday/brief.json'
import voiceSeq from '../../public/shots/sunday/keep-free-voice/index.json'
import type { SceneProps } from './registry'
import { Bloom, Frame, Pinned, Shot, Spotlight, toViewport, viewAt, type Hole } from './Sunday-parts'

// Sunday -- the weekly brief, then "Keep Wednesday evening for Vera."
//
// Home, with the brief opened in its card, is seen whole; the camera goes in
// once to the column that holds everything Jatayu says, and rests there while
// a soft light goes from the Thursday line to the Vera sentence with the voice.
// A dissolve to the week, whole, with the rail listening. While Sam speaks the camera goes in to Wednesday, and has stopped by the time the bike
// practice lands on the evening; it is held to the end.

type Words = { words: { word: string; start: number; end: number }[] }
const norm = (s: string) => s.toLowerCase().replace(/[^\w'-]/g, '')
/** Frame offset (from the clip start) of a word's start or end. */
function wordAt(w: Words, word: string, edge: 'start' | 'end' = 'start') {
  const found = w.words.find((x) => norm(x.word) === norm(word))
  if (!found) throw new Error(`no word ${word}`)
  return Math.round(found[edge] * FPS)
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
const BRIEF = 'shots/sunday/brief.png'
const VOICE = 'shots/sunday/keep-free-voice' // a frame for every film frame
// What happens in it, by captured frame, as the capture says.
const CAP = {
  quiet: voiceSeq.film.hearing - 1,
  speak: [voiceSeq.film.hearing, voiceSeq.film.understanding - 1],
  work: voiceSeq.film.understanding,
  turn: voiceSeq.film.heard,
  block: voiceSeq.film.block,
  last: voiceSeq.frames - 1,
}

// The window in the film, and both captures' size (16:9, 3840x2160).
const WW = 1560
const WH = Math.round((WW * 9) / 16)
const WX = (1920 - WW) / 2
const WY = 136
const IW = brief.width
const IH = brief.height

const B = brief.rects
const LINES = {
  thursday: grow(B.thursday, 22, 6),
  vera: grow(B.veraLine, 18, 6),
}
/** The brief's column, from just over the greeting to just over "Day by day". */
const column = (zoom: number) => ({ cx: B.kicker.x + B.kicker.w / 2, cy: 604 + (WH / WW) * (IW / zoom) * 0.5, zoom })

// Wednesday evening: from the hours at the left edge of the grid, the block in
// the frame's lower part with the week's meetings above it, and the days over
// them.
const BLOCK: Rect = voiceSeq.rects.block
const NEAR = 1.92
/** What Sam says, as the panel at the side writes it down: out of the near picture, so it is brought in. */
const SAID: Rect = voiceSeq.rects.ask
const DAYS: Rect = { x: voiceSeq.rects.grid.x, y: voiceSeq.rects.grid.y, w: voiceSeq.rects.grid.w, h: 122 }
const near = (zoom: number) => ({ cx: voiceSeq.rects.grid.x + IW / NEAR / 2, cy: BLOCK.y + BLOCK.h + 44 - IH / NEAR / 2, zoom })

/** Sam's words in their own bubble, level with the evening they ask for. */
const Said: React.FC<{ at: number }> = ({ at }) => {
  const f = useCurrentFrame()
  if (f < at) return null
  const a = interpolate(f, [at, at + 22], [0, 1], { ...clamp, easing: rise })
  const k = 500 / SAID.w
  return (
    <div
      style={{
        position: 'absolute',
        right: 40,
        bottom: 78,
        width: 500,
        height: SAID.h * k,
        borderRadius: 23,
        overflow: 'hidden',
        opacity: a,
        transform: `translateY(${(1 - a) * 18}px)`,
        boxShadow: '0 24px 60px rgba(0,0,0,0.5), 0 0 0 1px rgba(255,255,255,0.14)',
      }}
    >
      <Img
        src={staticFile(`${VOICE}/${String(CAP.last).padStart(4, '0')}.jpg`)}
        style={{ position: 'absolute', left: -SAID.x * k, top: -SAID.y * k, width: IW * k, height: IH * k }}
      />
    </div>
  )
}

export const Sunday: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const D = spec.duration
  const j02 = cueAt(spec, 'j02_weekly', 24)
  const s01 = cueAt(spec, 's01_keepfree', 312)
  const land = spec.marks?.blockLands ?? s01 + 74
  const w = (word: string, edge: 'start' | 'end' = 'start') => j02 + wordAt(weekly, word, edge)
  const sam = (word: string, edge: 'start' | 'end' = 'start') => s01 + wordAt(keepfree, word, edge)

  // ------------------------------------------------------------ timing
  // the one move on the brief, then the light
  const inFrom = 28
  const inTo = inFrom + PACE.bigMove
  const thu = w("Thursday's")
  const wed = w('Wednesday')
  // a breath after "...with Vera", the week
  const cut = w('Vera', 'end') + 6
  const XF = 22
  // what Sam says is there to read while they say it
  const saidAt = s01 + 16
  // the camera goes in while Sam speaks, and has rested before the block lands
  const goFrom = s01 + 4
  const goTo = goFrom + PACE.bigMove
  const keep = sam('Keep')
  const turn = Math.min(sam('Vera', 'end') + 1, land - 16)
  const tWork = turn - 4

  // ------------------------------------------------------------ cameras
  const briefKeys: CamKey[] = [
    { at: inFrom, cx: IW / 2, cy: IH / 2, zoom: 1 },
    { at: inTo, ...column(1.67) },
    { at: cut + XF, ...column(1.68), ease: linear },
  ]
  const calKeys: CamKey[] = [
    { at: goFrom, cx: IW / 2, cy: IH / 2, zoom: 1 },
    { at: goTo, ...near(NEAR) },
    { at: D, ...near(NEAR * 1.015), ease: linear },
  ]
  const vBrief = viewAt(f, briefKeys, IW, IH, WW, WH)
  const vCal = viewAt(f, calKeys, IW, IH, WW, WH)

  // the light on the line being said: [rect, in, out]
  const fade = 16
  const lights: Array<[Rect, number, number]> = [
    [LINES.thursday, thu - 4, wed - 6],
    [LINES.vera, wed - 6, D],
  ]
  const holes: Hole[] = lights.map(([r, a, b]) => ({
    ...toViewport(r, vBrief),
    a: Math.min(
      interpolate(f, [a, a + fade], [0, 1], { ...clamp, easing: rise }),
      interpolate(f, [b, b + fade], [1, 0], { ...clamp, easing: fall }),
    ),
  }))
  const dim = 0.34 * interpolate(f, [thu - 4, thu - 4 + fade], [0, 1], { ...clamp, easing: rise })

  // ------------------------------------------------------------ calendar
  // The capture runs in the scene's own time: listening until Sam's first word,
  // the dot swelling while they speak, "Working it out", the turn, the tool,
  // the block, the reply.
  const capIndex = (fr: number) => {
    if (fr < keep) return pingPong(fr, keep - 1, 0, CAP.quiet)
    if (fr < tWork) return pingPong(fr, tWork - 1, CAP.speak[0], CAP.speak[1])
    if (fr < turn) return CAP.work + (fr - tWork)
    if (fr < land) return Math.floor(interpolate(fr, [turn, land], [CAP.turn, CAP.block], clamp) + 1e-6)
    return Math.min(CAP.last, CAP.block + (fr - land))
  }

  // the brief is gone before the week comes: their words never lie over each other
  const gone = interpolate(f, [cut, cut + 9], [1, 0], { ...clamp, easing: Easing.inOut(Easing.quad) })
  const come = interpolate(f, [cut + 8, cut + XF], [0, 1], { ...clamp, easing: Easing.inOut(Easing.quad) })

  return (
    <Backdrop>
      <AbsoluteFill>
        <Eyebrow text="Sunday" at={4} style={{ position: 'absolute', left: WX, top: 72 }} />
        <Frame w={WW} h={WH} style={{ left: WX, top: WY }}>
          {f >= cut + 8 && (
            <div style={{ position: 'absolute', inset: 0, opacity: come }}>
              <Shot src={`${VOICE}/${String(capIndex(f)).padStart(4, '0')}.jpg`} view={vCal} />
              <Pinned src={`${VOICE}/${String(capIndex(f)).padStart(4, '0')}.jpg`} row={DAYS} view={vCal} />
              <Bloom r={toViewport(BLOCK, vCal)} t={interpolate(f, [land, land + PACE.hold], [0, 1], clamp)} />
              <Said at={saidAt} />
            </div>
          )}
          {f < cut + 9 && (
            <div style={{ position: 'absolute', inset: 0, opacity: gone }}>
              <Shot src={BRIEF} view={vBrief} />
              <Spotlight id="sun-spot" w={WW} h={WH} holes={holes} dim={dim} />
            </div>
          )}
        </Frame>
      </AbsoluteFill>

      {/* sound: a soft move into the week, a tap as the turn lands, the block's pop */}
      <Sequence from={cut} durationInFrames={30} layout="none" name="sfx:whoosh">
        <Audio src={staticFile('audio/sfx/whoosh_soft.wav')} volume={0.28} />
      </Sequence>
      <Sequence from={turn} durationInFrames={10} layout="none" name="sfx:tap">
        <Audio src={staticFile('audio/sfx/ui_tap.wav')} volume={0.34} />
      </Sequence>
      <Sequence from={land} durationInFrames={10} layout="none" name="sfx:card_pop">
        <Audio src={staticFile('audio/sfx/card_pop.wav')} volume={0.59} />
      </Sequence>
    </Backdrop>
  )
}

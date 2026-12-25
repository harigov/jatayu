import React, { useMemo } from 'react'
import { AbsoluteFill, useCurrentFrame } from 'remotion'
import j03 from '../../public/audio/vo/j03_seneca.json'
import p01 from '../../public/audio/vo/p01_podcast.json'
import j04 from '../../public/audio/vo/j04_added.json'
import s03 from '../../public/audio/vo/s03_bringup.json'
import journal from '../../public/shots/monday/journal-flash.json'
import playing from '../../public/shots/monday/podcast-playing/index.json'
import turnOne from '../../public/shots/monday/turn-1/index.json'
import turnTwo from '../../public/shots/monday/turn-2/index.json'
import listening from '../../public/shots/monday/voice-listening.json'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { Eyebrow } from '../components/Caption'
import { Cursor, cursorAt, type CursorKey } from '../components/Cursor'
import { mapPoint, type Cam } from '../lib/camera'
import { envelope, fall, glide, lerp, prog, rise } from '../lib/ease'
import { useLayout } from '../lib/layout'
import type { SceneSpec } from '../timeline'
import {
  boxAt,
  camPath,
  frameOf,
  Glow,
  join,
  pl,
  rectToScreen,
  retimed,
  Sfx,
  still,
  Underline,
  wordAt,
  wordsSaid,
  type Box,
  type BoxKey,
  type CK,
  type Frame,
  type Layer,
  type Word,
} from './Monday-kit'
import type { SceneProps } from './registry'

// MONDAY -- a podcast conversation, by voice.
//
// Straight onto the app: Feed, the Lantern episode playing with the player
// panel open, held wide so it reads as a podcast inside Jatayu while Clara
// talks; then in to the episode and the player. Sam clicks the panel's "Ask
// about this" (voice.askAboutPlaying: pauses the episode, the rail opens in
// the panel's place); Listening while Sam asks; the turn lands and the reply
// streams word for word beside the paused episode; the journal entry it found
// rises out of the "Searched" card; then (film only) the second exchange and
// the "Added talking point" card. The episode stays in frame throughout.
//
// Tall cut: the wide app splits into a stack -- the episode on top, the
// player (then the rail) below -- so both are always on screen and legible.
// The rail's card is a strip while it listens, and opens into the conversation.

const IMG = { imgW: playing.width, imgH: playing.height }
const JIMG = { imgW: journal.width, imgH: journal.height }
const SHOT = 'shots/monday'
// Where things are, in image px, from the captures' own sidecars.
const mid = (r: { x: number; y: number; w: number; h: number }) => ({ x: r.x + r.w / 2, y: r.y + r.h / 2 })
const R = {
  panel: playing.rects.panel,
  ask: mid(playing.rects.askButton),
  rail: listening.rects.rail,
  voiceBar: listening.rects.voiceBar,
  toolCard: turnOne.rects.toolCard,
  talkingPoint: turnTwo.rects.talkingPointCard,
  // "Seneca on time" in the journal capture
  wSeneca: journal.rects.titleSeneca,
  wTime: journal.rects.titleTime,
  entry: journal.rects.entryText,
}
const TITLE_BASE = R.wSeneca.y + R.wSeneca.h * 0.88
// Opening the rail narrows the episode page: its header moves by this much
// between podcast-playing and the rail captures.
const REFLOW = listening.rects.episodeArt.x - playing.rects.episodeArt.x

/** The frame of turn-1 in which Sam's question lands in the thread. */
const QUESTION_AT = 3

// Film windows: one under the day label for the wide opening (the whole app);
// then a larger one so the rail reads beside the episode.
const W0: Box = { x: 192, y: 150, w: 1536, h: 900 }
const WB: Box = { x: 90, y: 30, w: 1740, h: 1020 }
// Tall: the wide app, then the stack (episode on top, player/rail below).
// The episode card starts as the wide window's top strip (the same pixels),
// so the split is seamless; the rail's card is shorter while it only listens.
const TA: Box = { x: 40, y: 330, w: 1000, h: 586 }
const TA_TOP: Box = { ...TA, h: 260 }
const TE: Box = { x: 40, y: 190, w: 1000, h: 380 }
const TM: Box = { x: 40, y: 594, w: 1000, h: 900 }
const TM_LISTEN: Box = { ...TM, h: 440 }

const FPS = 30
const endOf = (words: Word[], at: number) => at + Math.ceil(words[words.length - 1].end * FPS)

// Paced for reading (Dec 5 reviews: "moves too fast", "unclear what's
// happening"). Everything is derived from the cues and marks: the voice lines
// play at their own speed, the rail follows them word for word, the captured
// sequences are in the film's own time (15 a second, played at 1x), every
// camera move takes at least 0.6 s with `glide`, the wide view is established
// before any push, and each reply is held, finished, before anything moves on.
function plan(spec: SceneSpec, tall: boolean) {
  const cue = (id: string) => spec.vo.find((c) => c.id === id)
  const m = spec.marks ?? {}
  const D = spec.duration
  const P01 = cue('p01_podcast')!
  const S2 = cue('s02_stoics')!.at
  const J3 = cue('j03_seneca')!.at
  const S3 = cue('s03_bringup')?.at
  const J4 = cue('j04_added')?.at
  const fi = m.journalFlashIn
  const fo = m.journalFlashOut

  // Clara is cut off mid-sentence: that cut is Sam's click on "Ask about
  // this" (it pauses the episode), so the click lands on it, never after.
  const cut = P01.at + (P01.trim ?? Math.round(p01.words[p01.words.length - 1].end * FPS))
  const click = Math.min(cut - 2, (m.voiceStart ?? cut) - 2)
  const vs = click + 1
  // The button goes down a little before that: its ring is over, and the pointer
  // gone, by the frame that shows the rail, where the headlines button would
  // otherwise be under them.
  const press = vs - (tall ? 9 : 10)

  // wide on the app while Clara starts, then in to the episode and player
  const wide1 = P01.at + (tall ? 26 : 56)
  const curIn = click - (tall ? 34 : 44)
  const curAt = press - (tall ? 5 : 6)
  const in1 = Math.min(wide1 + (tall ? 48 : 84), curIn - (tall ? 0 : 30))

  // turn 1: the bar works it out as Sam finishes, and the reply follows the
  // voice word for word: the capture is in the film's own time already, a
  // frame for every second film frame, from its line less `film.lead`
  const t0 = J3 - turnOne.film.lead
  const j3End = endOf(j03.words, J3)
  const hear1 = S2 - 3

  // camera beats: out as the rail opens (the episode pauses beside it), a
  // slow push while Sam asks, in to the conversation as the turn lands
  const rev0 = click + 6
  const rev1 = click + (tall ? 48 : 56)
  const up1 = J3 + (tall ? 8 : 12)
  const up0 = Math.max(rev1 + 30, up1 - (tall ? 40 : 44))

  const turn1 = (f: number) => Math.min(turnOne.frames - 1, Math.floor((f - t0) / 2))
  // the clock runs true up to the click, which stops it
  const podcast = (f: number) => Math.max(0, Math.min(playing.frames - 1, playing.frames - 1 - Math.floor((click - f) / 2)))

  const groups: Layer[][] = [
    // the click swaps the panel for the rail at once, as the app does
    retimed(`${SHOT}/podcast-playing`, podcast, 0, vs),
    still(`${SHOT}/voice-listening.png`, vs, hear1),
    retimed(`${SHOT}/hearing-1`, (f) => (f - hear1) % 33, hear1, t0),
  ]

  if (S3 !== undefined && J4 !== undefined) {
    const u0 = (m.cardAdded ?? J4 + 2) - turnTwo.film.lead
    const turn2 = (f: number) => Math.min(turnTwo.frames - 1, Math.floor((f - u0) / 2))
    groups.push(
      retimed(`${SHOT}/turn-1`, turn1, t0, j3End + 4),
      still(`${SHOT}/voice-listening-2.png`, j3End + 4, S3),
      retimed(`${SHOT}/hearing-2`, (f) => (f - S3) % 33, S3, u0),
      retimed(`${SHOT}/turn-2`, turn2, u0, D + 1),
    )
  } else {
    groups.push(retimed(`${SHOT}/turn-1`, turn1, t0, D + 1))
  }
  const layers = join(...groups)

  // The tall cut's episode card: the wide window's top strip until they split,
  // then the same page in the width it has beside the rail, playing until the
  // click and paused from it.
  const split = [wide1 + 14, wide1 + 34] as const
  const strip = retimed(`${SHOT}/podcast-playing`, podcast, 0, split[1] + 1)
  const eLayers = join(still(`${SHOT}/episode-playing.png`, 0, vs), still(`${SHOT}/voice-listening.png`, vs, D + 1))

  // ---- windows (frame px)
  const boxes: BoxKey[] = tall
    ? [
        { at: 0, ...TA },
        { at: wide1, ...TA },
        { at: in1, ...TM },
        { at: rev0, ...TM },
        { at: rev1, ...TM_LISTEN },
        { at: up0, ...TM_LISTEN },
        { at: up1, ...TM },
      ]
    : [
        { at: 0, ...W0 },
        { at: wide1, ...W0 },
        { at: in1, ...WB },
      ]
  const eBoxes: BoxKey[] = [
    { at: 0, ...TA_TOP },
    { at: wide1, ...TA_TOP },
    { at: in1, ...TE },
  ]

  // ---- cameras (image px). Film keys zoom relative to the window's width;
  // tall keys give the pixel scale `s` (the tall windows are 1000 wide).
  const full = { cx: IMG.imgW / 2, cy: IMG.imgH / 2 }
  const right = (zoom: number) => ({ cx: IMG.imgW - IMG.imgW / 2 / zoom, zoom })
  const railX = R.rail.x + R.rail.w / 2
  const cam: CK[] = tall
    ? [
        { at: 0, ...full, s: 1000 / 2880 },
        { at: wide1, ...full, s: 1000 / 2880 },
        // the player panel (nothing of the page beside it): the art, title,
        // clock, Pause, speeds, "Ask about this"
        { at: in1, cx: R.panel.x + R.panel.w / 2, cy: 467, s: 1.262 },
        { at: click - 4, cx: R.panel.x + R.panel.w / 2, cy: 465, s: 1.275 },
        { at: rev0, cx: R.panel.x + R.panel.w / 2, cy: 465, s: 1.275 },
        // the rail in the panel's place, from its top (`bar`, then `talk`,
        // dissolve in over it)
        { at: rev0 + 12, cx: railX, cy: R.rail.y + TM.h / 2 / 1.32, s: 1.32 },
      ]
    : [
        // the whole app: Feed, the episode, the player playing
        { at: 0, ...full, zoom: 1 },
        { at: wide1, ...full, zoom: 1.012 },
        // in to the episode and the player beside it. From here on the right
        // edge of the app stays the right edge of the window (cx = right(zoom))
        // and each zoom is one whose left edge falls in a gap, not on a word:
        // here, one that still holds the whole page when the click narrows it
        { at: in1, ...right(1.495), cy: 635 },
        { at: rev0, ...right(1.506), cy: 637 },
        // out: the rail has opened, the episode paused beside it, Listening at
        // the rail's foot
        { at: rev1, ...right(1.062), cy: 884 },
        // a slow push while Sam asks (the voice bar kept in frame)
        { at: up0, ...right(1.07), cy: 884 },
        // in to the conversation as it lands: the whole episode header (art,
        // title, how far) on the left, the rail from the eaglet down on the right
        { at: up1, ...right(1.473), cy: 663 },
        { at: fi - 4, ...right(1.476), cy: 663 },
        { at: fo + 4, ...right(1.48), cy: 664 },
        { at: D, ...right(1.486), cy: 664 },
      ]

  // tall: two views of the rail that dissolve in, so the card never pans
  // through its empty middle: its foot as the strip closes on it (the context
  // chip, Listening), then its top as the card opens on the turn that has landed
  // (the eaglet, the question, the reply)
  const bar = { from: rev0 + 8, len: 18, s: (f: number) => lerp(1.32, 1.335, prog(f, rev0, up1 - rev0, (t) => t)) }
  const talk = { from: t0 + 2 * QUESTION_AT, len: 16, s: (f: number) => lerp(1.32, 1.34, prog(f, up1, D - up1, (t) => t)) }

  // tall: the episode card (Pause -> Play, art, title, how far along), steady
  // across the click. The strip is the wide layout, so its camera is the same
  // one moved over by the reflow.
  const ePost = { cx: 1510, cy: 306 }
  const top = { cx: IMG.imgW / 2 + REFLOW, cy: TA_TOP.h / 2 / (1000 / 2880) }
  const ecam: CK[] = [
    { at: 0, ...top, s: 1000 / 2880 },
    { at: wide1, ...top, s: 1000 / 2880 },
    { at: in1, ...ePost, s: 0.9 },
    { at: D, ...ePost, s: 0.915 },
  ]

  const cursor: CursorKey[] = [
    { at: curIn, x: R.ask.x - 190, y: R.ask.y + 300 },
    { at: curAt, x: R.ask.x, y: R.ask.y },
    { at: press, x: R.ask.x, y: R.ask.y, click: true },
  ]

  // journal card camera (image px of journal-flash.png; `s` relative to the card)
  const entry = mid(R.entry)
  const jcam: CK[] = tall
    ? [
        { at: fi - 6, cx: entry.x, cy: entry.y + 22, s: 0.745 },
        { at: fo, cx: entry.x, cy: entry.y + 20, s: 0.765 },
      ]
    : [
        { at: fi - 6, cx: entry.x, cy: entry.y, s: 0.93 },
        { at: fo, cx: entry.x, cy: entry.y, s: 0.965 },
      ]

  return {
    D, vs, click, press, curIn, fi, fo, wide1, in1, rev0, rev1, up0, split, layers, strip, eLayers, boxes, eBoxes, cam, railX, bar, talk, ecam, cursor, jcam,
    cardAdded: m.cardAdded,
    // the words "Seneca" and "time" in "...about Seneca and time..."
    sayS: wordAt(j03.words, 12, J3),
    sayT: wordAt(j03.words, 14, J3),
  }
}

/** The window shadow (AppWindow's), at strength k -- the tall episode strip
 * starts as part of the wide window, so its shadow only grows as they split. */
const shadow = (k: number) =>
  `0 50px 120px rgba(0,0,0,${0.55 * k}), 0 18px 40px rgba(0,0,0,${0.35 * k}), 0 0 0 1px rgba(255,255,255,${0.1 * k}), inset 0 1px 0 rgba(255,255,255,${0.1 * k})`

/** Scale (about the box centre) + brightness for the journal flash. */
const flashStyle = (b: Box, flash: number, settle: number): React.CSSProperties => ({
  position: 'absolute',
  left: b.x,
  top: b.y,
  width: b.w,
  height: b.h,
  transform: `scale(${(1 - 0.015 * (1 - settle)) * (1 - 0.03 * flash)})`,
  transformOrigin: '50% 50%',
  filter: flash > 0.001 ? `brightness(${1 - 0.55 * flash})` : undefined,
})

export const Monday: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const { tall } = useLayout()
  const P = useMemo(() => plan(spec, tall), [spec, tall])

  // the main window: the app (film) / the player then the rail (tall)
  const W = boxAt(f, P.boxes)
  const FR: Frame = frameOf(W, IMG)
  const cam = camPath(f, P.cam, FR)
  // tall: the rail's foot, then its top, each dissolving in over the last
  const zoomOf = (s: number) => (s * IMG.imgW) / W.w
  const barS = P.bar.s(f)
  const barCam: Cam = { cx: P.railX, cy: IMG.imgH - W.h / 2 / barS, zoom: zoomOf(barS) }
  const barO = tall ? prog(f, P.bar.from, P.bar.len, glide) : 0
  const talkS = P.talk.s(f)
  const talkCam: Cam = { cx: P.railX, cy: R.rail.y + W.h / 2 / talkS, zoom: zoomOf(talkS) }
  const talkO = tall ? prog(f, P.talk.from, P.talk.len, glide) : 0
  const settle = prog(f, 0, 20, rise)
  const flash = envelope(f, P.fi - 4, P.fo + 2, 18, 18)
  const wsc = (1 - 0.015 * (1 - settle)) * (1 - 0.03 * flash)
  const place = { x: W.x, y: W.y, sc: wsc, ox: W.x + W.w / 2, oy: W.y + W.h / 2 }
  const pxs = (c: Cam, b: Box) => (b.w / IMG.imgW) * c.zoom

  // tall: the episode card above it
  const E = boxAt(f, P.eBoxes)
  const EFR: Frame = frameOf(E, IMG)
  const ecam = camPath(f, P.ecam, EFR)
  const scam = { ...ecam, cx: ecam.cx - REFLOW }
  const joined = prog(f, P.split[0], P.split[1] - P.split[0], glide)

  // cursor (drawn by us so it can fade in and out)
  const cur = cursorAt(f, P.cursor)
  const curO = prog(f, P.curIn, 8, rise) * (1 - prog(f, P.vs - 5, 5, fall))
  const ring = Math.max(0, (f - P.press) / (P.vs - P.press))
  const curP = cur ? mapPoint(cur, cam, IMG.imgW, W.w, W.h) : null

  // journal card
  const J = tall ? { x: 20, y: 530, w: 1040, h: 480 } : { x: 300, y: 225, w: 1320, h: 560 }
  const JFR: Frame = { ...JIMG, vw: J.w, vh: J.h }
  const jc = camPath(f, P.jcam, JFR)
  const tool = rectToScreen(R.toolCard, tall ? talkCam : cam, FR, place)
  // up from the search card on "You wrote...", gone by the flash's end
  // (each way in about two thirds of a second)
  const jin = prog(f, P.fi - 4, 20, rise)
  const jout = prog(f, P.fo - 18, 18, fall)
  const jp = jin * (1 - jout)
  const j0 = { cx: tool.x + tool.w / 2, cy: tool.y + tool.h / 2, sc: tool.w / J.w }
  const jsc = lerp(j0.sc, 1, jp)
  const jtx = lerp(j0.cx - (J.x + J.w / 2), 0, jp)
  const jty = lerp(j0.cy - (J.y + J.h / 2), 0, jp)
  const jo = Math.min(1, jp * 2.2)
  const ul = (x: number, w: number, at: number) => {
    const a = mapPoint({ x, y: TITLE_BASE }, jc, IMG.imgW, J.w, J.h)
    const b = mapPoint({ x: x + w, y: TITLE_BASE }, jc, IMG.imgW, J.w, J.h)
    return <Underline x={a.x} y={a.y} w={b.x - a.x} p={prog(f, at - 2, 9, rise)} thick={tall ? 4 : 5} />
  }

  // the talking point card landing (film)
  const tpO = P.cardAdded !== undefined ? envelope(f, P.cardAdded, P.cardAdded + 60, 5, 24) * 0.85 : 0
  const tpA = mapPoint({ x: R.talkingPoint.x - 14, y: R.talkingPoint.y - 8 }, cam, IMG.imgW, W.w, W.h)
  const tpB = mapPoint({ x: R.talkingPoint.x + R.talkingPoint.w + 14, y: R.talkingPoint.y + R.talkingPoint.h + 8 }, cam, IMG.imgW, W.w, W.h)

  // the voice bar, pointed at as the rail opens on it
  const vbO = envelope(f, P.rev1 - 26, P.up0 - 12, 16, 26) * 0.7
  const vbCam = tall ? barCam : cam
  const vbA = mapPoint({ x: R.voiceBar.x - 14, y: R.voiceBar.y - 5 }, vbCam, IMG.imgW, W.w, W.h)
  const vbB = mapPoint({ x: R.voiceBar.x + R.voiceBar.w + 4, y: R.voiceBar.y + R.voiceBar.h + 5 }, vbCam, IMG.imgW, W.w, W.h)
  const vbGlow = vbO > 0 && <Glow r={{ x: vbA.x, y: vbA.y, w: vbB.x - vbA.x, h: vbB.y - vbA.y }} o={vbO} radius={14 * pxs(vbCam, W)} spread={6} />

  // film: while the conversation is on, the episode beside the rail steps
  // back a touch -- still readable, so it's always clear what's discussed
  const spot = tall ? 0 : prog(f, P.rev1 - 30, 36, glide)
  const railL = mapPoint({ x: R.rail.x - 8, y: 0 }, cam, IMG.imgW, W.w, W.h).x

  return (
    <Backdrop>
      {/* the app (film) / the player, then the rail (tall) */}
      <div style={flashStyle(W, flash, settle)}>
        <AppWindow layers={P.layers} imgH={IMG.imgH} w={W.w} h={W.h} cam={[{ at: 0, ...cam }]}>
          {spot > 0 && railL > 0 && (
            <div
              style={{
                position: 'absolute',
                left: 0,
                top: 0,
                bottom: 0,
                width: railL,
                background: `linear-gradient(90deg, rgba(5,6,26,${0.26 * spot}) 0%, rgba(5,6,26,${0.2 * spot}) 70%, rgba(5,6,26,${0.12 * spot}) 100%)`,
              }}
            />
          )}
          {!tall && vbGlow}
          {tpO > 0 && <Glow r={{ x: tpA.x, y: tpA.y, w: tpB.x - tpA.x, h: tpB.y - tpA.y }} o={tpO} radius={14 * pxs(cam, W)} spread={7} />}
          {curP && cur && curO > 0 && (
            <Cursor x={curP.x} y={curP.y} press={cur.press} ring={ring} opacity={curO} scale={Math.min(1.5, Math.max(1, pxs(cam, W) * 1.6))} />
          )}
        </AppWindow>
        {[
          { o: talkO < 1 ? barO : 0, c: barCam, over: vbGlow },
          { o: talkO, c: talkCam, over: null },
        ].map(
          ({ o, c, over }, i) =>
            o > 0 && (
              <AppWindow
                key={i}
                layers={P.layers}
                imgH={IMG.imgH}
                w={W.w}
                h={W.h}
                cam={[{ at: 0, ...c }]}
                style={{ position: 'absolute', left: 0, top: 0, opacity: o, boxShadow: shadow(0) }}
              >
                {over}
              </AppWindow>
            ),
        )}
      </div>

      {/* tall: the episode, on top (drawn over the main window while they split) */}
      {tall && (
        <div style={flashStyle(E, flash, settle)}>
          {joined < 1 && <AppWindow layers={P.strip} imgH={IMG.imgH} w={E.w} h={E.h} cam={[{ at: 0, ...scam }]} style={{ boxShadow: shadow(prog(f, P.wide1, 16, rise)) }} />}
          {joined > 0 && (
            <AppWindow
              layers={P.eLayers}
              imgH={IMG.imgH}
              w={E.w}
              h={E.h}
              cam={[{ at: 0, ...ecam }]}
              style={{ position: 'absolute', left: 0, top: 0, opacity: joined, boxShadow: shadow(joined < 1 ? 0 : 1) }}
            />
          )}
        </div>
      )}

      {/* the journal entry it found */}
      {jo > 0 && (
        <div
          style={{
            position: 'absolute',
            left: J.x,
            top: J.y,
            width: J.w,
            height: J.h,
            opacity: jo,
            transform: `translate(${jtx}px, ${jty}px) scale(${jsc})`,
            transformOrigin: '50% 50%',
          }}
        >
          <AppWindow layers={[{ source: { still: `${SHOT}/journal-flash.png` } }]} w={J.w} h={J.h} cam={[{ at: 0, ...jc }]} radius={20}>
            {ul(R.wSeneca.x, R.wSeneca.w, P.sayS)}
            {ul(R.wTime.x, R.wTime.w, P.sayT)}
          </AppWindow>
        </div>
      )}

      <AbsoluteFill style={{ pointerEvents: 'none' }}>
        <Eyebrow
          text="Monday"
          at={6}
          until={P.wide1 + (tall ? 8 : 14)}
          style={{ position: 'absolute', left: tall ? 70 : 150, top: tall ? TA.y - 80 : 104 }}
        />
      </AbsoluteFill>

      <Sfx name="whoosh_soft" at={P.wide1} volume={0.12} />
      <Sfx name="ui_tap" at={P.press - 1} volume={0.5} />
      <Sfx name="whoosh_soft" at={P.fi - 6} volume={0.22} />
      {P.cardAdded !== undefined && <Sfx name="card_pop" at={P.cardAdded} volume={0.45} />}
    </Backdrop>
  )
}

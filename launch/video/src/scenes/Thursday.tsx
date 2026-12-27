import React from 'react'
import { AbsoluteFill, staticFile, useCurrentFrame } from 'remotion'
import { Backdrop } from '../components/Backdrop'
import { Caption, Eyebrow } from '../components/Caption'
import { Cursor, cursorAt } from '../components/Cursor'
import type { Seq } from '../components/Frames'
import type { Rect } from '../lib/camera'
import { CAPTIONS } from '../captions'
import { glide, prog, rise } from '../lib/ease'
import { PACE } from '../pace'
import card from '../../public/shots/thu-card/meeting-card.json'
import notes from '../../public/shots/thu-notes/notes-card.json'
import sorted from '../../public/shots/thu-notes/notes-card-sorted.json'
import decide from '../../public/shots/thu-notes/notes-decide/index.json'
import { Folio } from './Thursday-folio'
import { CardLight, CardSwap, PanelCard, Sfx, type CardShot } from './Thursday-parts'
import type { SceneProps } from './registry'

// THURSDAY -- Jatayu is not in the program Sam is working in; it comes to them.
// Sam's screen is a drawing program, chapter four half painted. A minute before
// eleven the meeting card lands in its corner; the camera goes slowly in to it,
// and what Sam asked on Monday to raise is there, with a light on it. Sam
// presses "Start recording" (nothing is recorded unasked), and the card gives
// way to the notes card in the same place: two action items accepted and one
// dismissed, by a real pointer.

const SCREEN = { w: 1440, h: 900 }
// The cards' own place on the screen: its top right corner (CSS px of the screen).
const CORNER = { x: 1424, y: 48 }
// The captures are at 3x.
const K = 1 / 3

// The screen on the film's frame: first whole, then the camera in by the card.
// `box` is the part of the frame the screen shows through; `corner` is where the
// card's top right is; `s` is frame px per screen px.
const WIDE = { box: { x: 248, y: 135, w: 1424, h: 890 }, s: 1424 / SCREEN.w, corner: { x: 248 + CORNER.x * (1424 / SCREEN.w), y: 135 + CORNER.y * (1424 / SCREEN.w) } }
const NEAR = { box: { x: 880, y: 24, w: 960, h: 1032 }, s: 1.995, corner: { x: 1808, y: 42 } }

const DECIDE: Seq = { dir: 'shots/thu-notes/notes-decide', frames: decide.frames, ext: 'png' }
const seqSrcPath = (i: number) => `${DECIDE.dir}/${String(i).padStart(4, '0')}.png`
// The pointer's track: where it starts, presses and rests.
const PRESSES = decide.cursor.filter((c, i) => c.down && !decide.cursor[i - 1]?.down).map((c) => c.i)
const KEYS = [0, 6, ...PRESSES.flatMap((p) => [p - 13, p - 7, p, p + 3]), decide.frames - 1]

// Played at its own speed, but for a few frames where the pointer only rests.
const SKIPS = [31, 59]
const SKIP = 4
const captureAt = (t: number) => SKIPS.reduce((i, s) => (i >= s ? i + SKIP : i), t)
const playedAt = (i: number) => i - SKIPS.filter((s) => i > s).length * SKIP

// Where the card changes: from one captured state to the next, from which
// captured frame, over how many. The frames in between are not shown.
const ANSWERS = [
  { from: 23, to: 28, at: 24, over: 12 },
  { from: 51, to: 56, at: 52, over: 12 },
]
const ALL_SORTED = { from: 79, to: 84, at: 80, over: 16 }
// The card's height before and after it says "All sorted".
const DECIDING_H = notes.rects.card
const SORTED_H = sorted.rects.card

/** A caption of two lines, about as long as each other. */
const BALANCE: React.CSSProperties = { textWrap: 'balance' }

const mix = (a: number, b: number, t: number) => a + (b - a) * t

export const Thursday: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const m = spec.marks ?? {}
  const LAND = m.cardLands
  const SWAP = m.notes
  const LINE2 = m.line2

  // one camera move, after the card has come to rest
  const zoomAt = LAND + 10
  const e = prog(f, zoomAt, PACE.bigMove, glide)
  const s = mix(WIDE.s, NEAR.s, e)
  const box = {
    x: mix(WIDE.box.x, NEAR.box.x, e),
    y: mix(WIDE.box.y, NEAR.box.y, e),
    w: mix(WIDE.box.w, NEAR.box.w, e),
    h: mix(WIDE.box.h, NEAR.box.h, e),
  }
  const tx = mix(WIDE.corner.x, NEAR.corner.x, e) - CORNER.x * s
  const ty = mix(WIDE.corner.y, NEAR.corner.y, e) - CORNER.y * s

  const arrive = prog(f, LAND - 20, 26, rise)
  const PRESS = m.record
  const SWAP_FOR = 24
  const swap = prog(f, SWAP, SWAP_FOR, (x) => x)
  // the light on what Sam asked to raise, once the line about it is read in
  const light = Math.min(prog(f, m.line1 + 36, 16, glide), 1 - prog(f, PRESS - 30, 14, glide))

  const place = (body: { x: number; y: number; w: number }) => ({ x: CORNER.x - (body.x + body.w) * K, y: CORNER.y - body.y * K })
  const shot = (src: string, size: { width: number; height: number }, body: Rect): CardShot => ({ src: staticFile(src), imgW: size.width, imgH: size.height, body, ...place(body) })
  const meeting = shot('shots/thu-card/meeting-card.png', card, card.rects.card)
  const hover = shot('shots/thu-card/meeting-card-hover.png', card, card.rects.card)
  const captured = (i: number, body: Rect): CardShot => shot(seqSrcPath(Math.max(0, Math.min(decide.frames - 1, i))), decide, body)

  // the pointer that presses Start recording
  const b = card.rects.startRecording
  const button = { x: b.x + b.w * 0.86, y: b.y + b.h * 0.62 }
  const recordKeys = [
    { at: PRESS - 30, x: button.x - 190, y: button.y + 230 },
    { at: PRESS - 5, ...button },
    { at: PRESS, ...button, click: true },
    { at: SWAP, ...button },
  ]
  const over = prog(f, PRESS - 9, 6, glide)

  // the notes are answered a moment after the line about them
  const seqAt = LINE2 + 18
  const i = captureAt(f - seqAt)
  const keys = KEYS.map((k) => {
    const p = decide.cursor[k]
    return { at: seqAt + playedAt(k), x: p.x, y: p.y, click: PRESSES.includes(k) }
  })
  const clicks = PRESSES.map((p) => seqAt + playedAt(p))
  const answer = ANSWERS.find((a) => i >= a.at && i < a.at + a.over)
  const sorting = i >= ALL_SORTED.at && i < ALL_SORTED.at + ALL_SORTED.over

  const pointer =
    f < SWAP
      ? { at: cursorAt(f, recordKeys)!, anchor: meeting, opacity: Math.min(prog(f, PRESS - 30, 8), 1 - prog(f, SWAP - 8, 8)) }
      : { at: cursorAt(f, keys)!, anchor: captured(0, DECIDING_H), opacity: Math.min(prog(f, seqAt, 8), 1 - prog(f, clicks[2] + 8, 10)) }

  return (
    <Backdrop>
      {/* Sam's screen */}
      <div
        style={{
          position: 'absolute',
          left: box.x,
          top: box.y,
          width: box.w,
          height: box.h,
          overflow: 'hidden',
          borderRadius: 18,
          boxShadow: '0 50px 110px rgba(0,0,0,0.55), 0 0 0 1px rgba(255,255,255,0.1)',
        }}
      >
        <div style={{ position: 'absolute', left: 0, top: 0, width: SCREEN.w, height: SCREEN.h, transformOrigin: '0 0', transform: `translate(${tx - box.x}px, ${ty - box.y}px) scale(${s})` }}>
          <Folio />
          {f < SWAP ? (
            <>
              <PanelCard card={meeting} k={K} opacity={arrive} dx={(1 - arrive) * 24} />
              <PanelCard card={hover} k={K} opacity={over} bare />
              <CardLight card={meeting} on={card.rects.toRaise} k={K} t={light} />
            </>
          ) : swap < 1 ? (
            <CardSwap from={hover} to={captured(0, DECIDING_H)} t={swap} k={K} sameTitle />
          ) : sorting ? (
            <CardSwap from={captured(ALL_SORTED.from, DECIDING_H)} to={captured(Math.max(i, ALL_SORTED.to), SORTED_H)} t={(i - ALL_SORTED.at) / ALL_SORTED.over} k={K} />
          ) : answer ? (
            <>
              <PanelCard card={captured(answer.from, DECIDING_H)} k={K} />
              <PanelCard card={captured(Math.max(i, answer.to), DECIDING_H)} k={K} opacity={glide((i - answer.at) / answer.over)} bare />
            </>
          ) : (
            // once answered, the card is shorter: its shadow with it
            <PanelCard card={captured(i, i >= ALL_SORTED.at ? SORTED_H : DECIDING_H)} k={K} />
          )}
          {pointer.opacity > 0 && (
            <Cursor x={pointer.anchor.x + pointer.at.x * K} y={pointer.anchor.y + pointer.at.y * K} press={pointer.at.press} ring={pointer.at.ring} scale={1.3 / NEAR.s} opacity={pointer.opacity} />
          )}
        </div>
      </div>

      <AbsoluteFill style={{ pointerEvents: 'none' }}>
        {/* the hour goes by: the notes are there when the meeting is over */}
        <Eyebrow text="Thursday" at={8} then={{ text: ' · 12:00', at: SWAP }} style={{ position: 'absolute', left: 150, top: 68 }} />
        <div style={{ position: 'absolute', left: 150, top: 600 }}>
          <Caption text={CAPTIONS.thursday1} at={m.line1} until={PRESS + 10} align="left" maxWidth={640} style={BALANCE} />
        </div>
        <div style={{ position: 'absolute', left: 150, top: 600 }}>
          <Caption text={CAPTIONS.thursday2} at={LINE2} align="left" maxWidth={640} style={BALANCE} />
        </div>
      </AbsoluteFill>

      <Sfx id="card_pop" at={LAND} volume={0.51} dur={12} />
      <Sfx id="ui_click" at={PRESS - 6.6} volume={0.59} dur={16} />
      {clicks.map((c) => (
        // ui_click.wav carries 0.22 s of silence before the click
        <Sfx key={c} id="ui_click" at={c - 6.6} volume={0.59} dur={16} />
      ))}
    </Backdrop>
  )
}

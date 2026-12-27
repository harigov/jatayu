// Wednesday evening: Marta asks about Friday, and Sam answers from Jatayu's own
// keyboard. Sam presses Ask and says the question, presses Insert, and presses
// Send; nothing here happens by itself. The pictures are the phone's own
// (capture/scenes/keyboard-marta.mjs), 1080x2400; the frame round them has that
// shape, so nothing is cropped or squashed.
import React from 'react'
import { AbsoluteFill, Img, interpolate, staticFile, useCurrentFrame } from 'remotion'
import words from '../../public/audio/vo/s05_friday.json'
import { CAPTIONS } from '../captions'
import { Backdrop } from '../components/Backdrop'
import { SayDay } from '../components/SayDay'
import { clamp, glide, rise } from '../lib/ease'
import { PACE } from '../pace'
import { color, font } from '../theme'
import type { SceneProps } from './registry'
import { Sfx } from './Monday-kit'

/** The captures' size, and where the finger lands on them (from at.json). */
const PX = { w: 1080, h: 2400 }
const ASK = { x: 107, y: 1592 }
const STOP = { x: 1020, y: 1593 }
const INSERT = { x: 950, y: 1456 }
const SEND = { x: 993, y: 1443 }

/**
 * Where the chat moves, in capture rows: under the header's rule, the top of the
 * message field, the top of the answer card and of the keyboard itself. And how
 * far the chat moves for the answer card and for the sent message.
 */
const HEAD = 292
const FIELD = 1366
const CARD = 1291
const KEYS = 1530
/** The keyboard's bar, left of the microphone, and its ground. */
const BAR = { from: KEYS + 4, to: 1655, w: 950, ground: 'rgb(30,31,37)' }
const CARD_DY = 239
const SENT_DY = 123

/**
 * The camera, as frame px per capture px (`r`), where the phone's middle is and
 * where the top of its screen is. Close, the frame's upper edge falls in the gap
 * over the first bubble (capture row 985) in every state of the chat.
 */
const FAR = { r: 0.389, cx: 1330, top: 73 }
const CLOSE = { r: 0.7, cx: 1390, top: -985 * 0.7 }

const cameraAt = (f: number, inAt: number) => {
  const t = interpolate(f, [inAt, inAt + PACE.move], [0, 1], { ...clamp, easing: glide })
  const r = Math.exp(Math.log(FAR.r) + (Math.log(CLOSE.r) - Math.log(FAR.r)) * t)
  // Everything else follows the size, so that the move is one zoom about one point.
  const k = (r - FAR.r) / (CLOSE.r - FAR.r)
  return { r, cx: FAR.cx + (CLOSE.cx - FAR.cx) * k, top: FAR.top + (CLOSE.top - FAR.top) * k }
}

type Cam = ReturnType<typeof cameraAt>

/** PhoneFrame's drawing round a screen of the captures' shape, with the small camera hole of this phone. */
const Phone: React.FC<{ cam: Cam; children: React.ReactNode }> = ({ cam, children }) => {
  const w = PX.w * cam.r
  const h = PX.h * cam.r
  const s = w / 390
  return (
    <div
      style={{
        position: 'absolute',
        left: cam.cx - w / 2 - 12 * s,
        top: cam.top - 12 * s,
        width: w + 24 * s,
        height: h + 24 * s,
        boxSizing: 'border-box',
        padding: 12 * s,
        borderRadius: 58 * s,
        background: 'linear-gradient(160deg, #3a3d4f 0%, #15161d 40%, #0c0d12 100%)',
        boxShadow: `0 ${60 * s}px ${120 * s}px rgba(0,0,0,0.6), 0 0 0 ${1.5 * s}px rgba(255,255,255,0.12), inset 0 0 0 ${2 * s}px rgba(255,255,255,0.06)`,
      }}
    >
      <div style={{ position: 'relative', width: w, height: h, borderRadius: 46 * s, overflow: 'hidden', background: '#000', isolation: 'isolate' }}>
        {children}
        <div style={{ position: 'absolute', left: w / 2 - 7 * s, top: 68 * cam.r - 7 * s, width: 14 * s, height: 14 * s, borderRadius: '50%', background: '#000' }} />
      </div>
    </div>
  )
}

const shot = (name: string) => staticFile(`shots/keyboard/${name}.png`)
const FULL: React.CSSProperties = { position: 'absolute', left: 0, width: '100%', height: '100%' }

/** One picture, seen only between two rows of the screen, and moved down by `dy` rows. */
const Band: React.FC<{ name: string; r: number; from: number; to: number; dy?: number; opacity?: number; width?: number }> = ({ name, r, from, to, dy = 0, opacity = 1, width = PX.w }) => (
  <div style={{ position: 'absolute', left: 0, width: width * r, top: from * r, height: Math.max(0, to - from) * r, overflow: 'hidden', opacity }}>
    <Img src={shot(name)} style={{ ...FULL, top: (dy - from) * r, width: PX.w * r, height: PX.h * r }} />
  </div>
)

/** `card-in` and `card-out`: the answer card and the chat above it move as one. `sent`: the chat makes room. */
type How = 'card-in' | 'card-out' | 'sent'
type State = [at: number, name: string, frames?: number, how?: How]

/**
 * The phone as it changes: each picture from its frame on. It fades in over the
 * one before, or, where the chat moves, the chat slides to its new place, so
 * that no word is ever seen twice.
 */
const Screen: React.FC<{ states: State[]; r: number }> = ({ states, r }) => {
  const f = useCurrentFrame()
  let i = 0
  while (i + 1 < states.length && f >= states[i + 1][0]) i++
  const [at, name, frames = 0, how] = states[i]
  const before = states[Math.max(0, i - 1)][1]
  const t = i === 0 || !frames ? 1 : interpolate(f, [at, at + frames], [0, 1], { ...clamp, easing: how ? glide : undefined })
  // The next picture is mounted a little early, so that it is decoded when it is wanted.
  const next = states[i + 1]?.[1]
  const still = (n: string, opacity: number) => <Img src={shot(n)} style={{ ...FULL, top: 0, opacity }} />
  return (
    <>
      {next && still(next, 0)}
      {t >= 1 ? (
        still(name, 1)
      ) : (
        <>
          {still(before, 1)}
          {!how && still(name, t)}
          {how === 'card-in' && (
            <>
              <Band name={name} r={r} from={KEYS} to={PX.h} opacity={t} />
              <Band name={name} r={r} from={HEAD + CARD_DY * (1 - t)} to={KEYS} dy={CARD_DY * (1 - t)} />
            </>
          )}
          {how === 'card-out' && (
            <>
              <Band name={name} r={r} from={KEYS} to={PX.h} opacity={t} />
              <Band name={before} r={r} from={CARD + CARD_DY * t} to={KEYS} dy={CARD_DY * t} />
              <Band name={name} r={r} from={HEAD} to={CARD + CARD_DY * t} dy={-CARD_DY * (1 - t)} />
            </>
          )}
          {/* Words that take each other's place in the bar go before the new ones come, or they print over each other. */}
          {['listening', 'thinking', 'answer'].includes(name) && (
            <>
              <div style={{ position: 'absolute', left: 0, width: BAR.w * r, top: BAR.from * r, height: (BAR.to - BAR.from) * r, background: BAR.ground, opacity: Math.min(1, 3 * t) }} />
              <Band name={name} r={r} from={BAR.from} to={BAR.to} width={BAR.w} opacity={Math.max(0, 2 * t - 1)} />
            </>
          )}
          {how === 'sent' && (
            <>
              {/* The field is empty at once, or the words would be in it and over it. */}
              <Band name={name} r={r} from={FIELD} to={PX.h} opacity={Math.min(1, (f - at) / 3)} />
              <Band name={name} r={r} from={HEAD + SENT_DY * (1 - t)} to={FIELD} dy={SENT_DY * (1 - t)} />
            </>
          )}
        </>
      )}
    </>
  )
}

/** A fingertip that comes up from below, presses at `at` and goes away. */
const Finger: React.FC<{ to: { x: number; y: number }; at: number; cam: Cam; come?: number }> = ({ to, at, cam, come = 20 }) => {
  const f = useCurrentFrame()
  if (f < at - come || f > at + 16) return null
  const t = interpolate(f, [at - come, at - 4], [0, 1], { ...clamp, easing: rise })
  const shown = Math.min(interpolate(f, [at - come, at - come + 8], [0, 1], clamp), interpolate(f, [at + 6, at + 16], [1, 0], clamp))
  const press = interpolate(f, [at - 4, at, at + 6], [0, 1, 0], clamp)
  const ring = interpolate(f, [at, at + 14], [0, 1], clamp)
  const size = 120 * cam.r
  const x = cam.cx - (PX.w * cam.r) / 2 + to.x * cam.r
  const y = cam.top + to.y * cam.r
  return (
    <div style={{ position: 'absolute', left: x + (1 - t) * 30, top: y + (1 - t) * 90, opacity: shown }}>
      {ring > 0 && ring < 1 && (
        <div style={{ position: 'absolute', left: -size / 2, top: -size / 2, width: size, height: size, borderRadius: '50%', border: '3px solid rgba(255,255,255,0.7)', boxSizing: 'border-box', transform: `scale(${1 + ring * 0.8})`, opacity: 1 - ring }} />
      )}
      <div style={{ position: 'absolute', left: -size / 2, top: -size / 2, width: size, height: size, borderRadius: '50%', boxSizing: 'border-box', background: 'rgba(255,255,255,0.3)', border: '2px solid rgba(255,255,255,0.75)', boxShadow: '0 6px 18px rgba(0,0,0,0.45)', transform: `scale(${1 - press * 0.18})` }} />
    </div>
  )
}

export const Keyboard: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const m = spec.marks!
  const said = spec.vo[0].at
  // The camera goes in while the keyboard listens, and has stopped before Sam's words show.
  const cam = cameraAt(f, m.ask + 16)
  const states: State[] = [
    [0, 'idle'],
    [m.ask, 'ask-down', 3],
    [m.ask + 5, 'listening', 10],
    ...words.words.map((w, i): State => [said + Math.round(w.start * 30) + 3, `words${i + 1}`]),
    [m.stop + 2, 'thinking', 10],
    [m.answer, 'answer', 12, 'card-in'],
    [m.insert, 'insert-down', 2],
    [m.insert + 2, 'inserted', 14, 'card-out'],
    [m.send + 2, 'sent', 14, 'sent'],
  ]
  return (
    <AbsoluteFill>
      <Backdrop />
      <Phone cam={cam}>
        <Screen states={states} r={cam.r} />
      </Phone>
      <Finger to={ASK} at={m.ask} cam={cam} />
      <Finger to={STOP} at={m.stop} cam={cam} come={12} />
      <Finger to={INSERT} at={m.insert} cam={cam} />
      <Finger to={SEND} at={m.send} cam={cam} />
      <SayDay where="side" day="Wednesday · 16:40" line={CAPTIONS.keyboard} at={m.caption} />
      {/* As `Soon` draws it, with this phone's own words: the other phones in the film are iPhones. */}
      <div style={{ position: 'absolute', left: 150, bottom: 96, fontFamily: font.sans, fontSize: 30, fontWeight: 540, letterSpacing: '-0.012em', lineHeight: 1.1, color: color.text, opacity: 0.74 * interpolate(f, [10, 32], [0, 1], { ...clamp, easing: rise }) }}>
        {CAPTIONS.soonAndroid}
      </div>
      <Sfx name="ui_tap" at={m.ask} volume={0.51} />
      <Sfx name="ui_tap" at={m.stop} volume={0.42} />
      <Sfx name="card_pop" at={m.answer} volume={0.37} />
      <Sfx name="ui_tap" at={m.insert} volume={0.51} />
      <Sfx name="ui_tap" at={m.send} volume={0.42} />
      <Sfx name="sent_swoosh" at={m.send + 4} volume={0.38} />
    </AbsoluteFill>
  )
}

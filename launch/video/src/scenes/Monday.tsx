// MONDAY -- on the phone. The episode playing on the player's page; a finger on
// Ask; Sam asks and Jatayu answers, word by word with the voice; the journal
// entry it speaks of stands beside the phone; then the second turn, and the
// line it will be on Thursday's brief stands where the entry was. One move:
// a push towards the conversation while Sam asks, so the answer can be read.

import React, { useMemo } from 'react'
import { AbsoluteFill, Img, interpolate, staticFile, useCurrentFrame } from 'remotion'
import j03 from '../../public/audio/vo/j03_seneca.json'
import j04 from '../../public/audio/vo/j04_added.json'
import journal from '../../public/shots/monday-phone/journal.json'
import playing from '../../public/shots/monday-phone/playing/index.json'
import talk from '../../public/shots/monday-phone/talk/index.json'
import brief from '../../public/shots/thu-card/meeting-card.json'
import { CAPTIONS } from '../captions'
import { Backdrop } from '../components/Backdrop'
import { Soon } from '../components/Devices'
import { AppScreen, PHONE_IMG, PhoneFrame } from '../components/Phone'
import { SayDay } from '../components/SayDay'
import { clamp, fall, glide, lerp, prog, rise } from '../lib/ease'
import { PACE } from '../pace'
import { join, retimed, Sfx, type Layer } from './Monday-kit'
import type { SceneProps } from './registry'

const SHOT = 'shots/monday-phone'
/** PhoneFrame at scale 1, and its bezel. */
const BODY = { w: 414, h: 868, bezel: 12 }

/** The phone whole: its centre, its top, its scale. */
const WHOLE = { x: 1290, y: 70, s: 940 / BODY.h }
/** And close, the reply's letters 26 px high: the frame ends between the voice
 *  bar and the player's strip, and starts just over Jatayu's name. */
const CLOSE = { x: 1405, y: 1080 - (684 + BODY.bezel) * 1.86, s: 1.86 }

const ask = playing.rects.ask
const ASK = { x: (ask.x + ask.w / 2) / PHONE_IMG.dpr, y: (ask.y + ask.h / 2) / PHONE_IMG.dpr }

/** A fingertip on glass, in phone-screen px: down, a ring, gone by `until`. */
const Finger: React.FC<{ x: number; y: number; until: number }> = ({ x, y, until }) => {
  const d = useCurrentFrame() - until
  if (d < -22 || d >= 0) return null
  const o = Math.min(interpolate(d, [-22, -12], [0, 1], { ...clamp, easing: rise }), interpolate(d, [-4, 0], [1, 0], clamp))
  const press = interpolate(d, [-10, -7], [0, 1], clamp)
  const ring = interpolate(d, [-9, 0], [0, 1], clamp)
  const disc = (r: number, style: React.CSSProperties) => (
    <div style={{ position: 'absolute', left: -r, top: -r, width: r * 2, height: r * 2, borderRadius: '50%', ...style }} />
  )
  return (
    <div style={{ position: 'absolute', left: x, top: y, opacity: o, zIndex: 20 }}>
      {d >= -9 && disc(40, { border: '2px solid rgba(255,255,255,0.7)', opacity: 1 - ring, transform: `scale(${0.5 + ring * 0.8})` })}
      {disc(25, { background: 'rgba(255,255,255,0.32)', border: '1.5px solid rgba(255,255,255,0.7)', transform: `scale(${1.15 - press * 0.2})` })}
    </div>
  )
}

type Rect = { x: number; y: number; w: number; h: number }

/** A piece of a captured screen, large, in the empty left of the frame: a quiet card. */
const Cutting: React.FC<{ src: string; img?: { w: number; h: number }; crop: Rect; at: number; until: number }> = ({ src, img = PHONE_IMG, crop, at, until }) => {
  const f = useCurrentFrame()
  if (f < at || f > until) return null
  const a = prog(f, at, PACE.arrive, rise)
  const out = prog(f, until - 20, 20, fall)
  const w = 880
  const k = w / crop.w
  const h = crop.h * k
  return (
    <div
      style={{
        position: 'absolute',
        left: 90,
        top: (1080 - h) / 2,
        width: w,
        height: h,
        borderRadius: 28,
        overflow: 'hidden',
        opacity: a * (1 - out),
        transform: `translateY(${(1 - a) * 28}px)`,
        boxShadow: '0 40px 90px rgba(0,0,0,0.55), 0 0 0 1px rgba(255,255,255,0.12)',
      }}
    >
      <Img src={staticFile(src)} style={{ position: 'absolute', left: -crop.x * k, top: -crop.y * k, width: img.w * k, height: img.h * k }} />
    </div>
  )
}

/** A captured rect with room round it, in CSS px of the phone. */
const around = (r: Rect, x: number, top: number, bottom: number): Rect => {
  const d = PHONE_IMG.dpr
  return { x: r.x - x * d, y: r.y - top * d, w: r.w + 2 * x * d, h: r.h + (top + bottom) * d }
}

/** How long a change of state in the thread takes to come: short, because the
 *  words of both states print over each other meanwhile. */
const SOFT = 5

/** The talk capture, each of `changes` (film frames) dissolved in over the state before it. */
const talking = (tap: number, end: number, changes: number[]): Layer[] => {
  const idx = (f: number) => Math.min(talk.frames - 1, Math.floor((f - tap) / 2))
  const cuts = [tap, ...changes, end]
  return join(
    ...cuts.slice(0, -1).map((from, i) => {
      const fade = i === 0 ? 7 : SOFT
      // Held on one captured frame while it comes, or the next one would cover the dissolve.
      return retimed(`${SHOT}/talk`, (f) => idx(Math.max(f, from + fade)), from, cuts[i + 1], fade)
    }),
  )
}

/** The thread, under Jatayu's name and over the chip, in the phone's CSS px. */
const THREAD = { top: 148, bottom: 553 }
/** How far it moves up when Copy and Keep come under the last reply. */
const UP = 15

/** That move, made a slide: both captured states ride up together, the new one coming in over the old. */
const Scroll: React.FC<{ at: number; before: number; after: number }> = ({ at, before, after }) => {
  const f = useCurrentFrame()
  if (f < at) return null
  const t = prog(f, at, 20, glide)
  const state = (i: number, y: number, opacity: number) => (
    <Img
      src={staticFile(`${SHOT}/talk/${String(i).padStart(4, '0')}.jpg`)}
      style={{ position: 'absolute', left: 0, top: y - THREAD.top, width: 390, height: 844, opacity }}
    />
  )
  return (
    <div style={{ position: 'absolute', left: 0, top: THREAD.top, width: 390, height: THREAD.bottom - THREAD.top, overflow: 'hidden' }}>
      {t < 1 && state(before, -UP * t, 1)}
      {state(after, UP * (1 - t), t)}
    </div>
  )
}

export const Monday: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const m = spec.marks ?? {}
  // The captures were shot against these frames (capture/scenes/monday-phone.mjs).
  const tap = m.voiceStart
  const { layers, up } = useMemo(() => {
    const cue = (id: string) => spec.vo.find((v) => v.id === id)!.at
    // Each a frame or two ahead of where the capture script changes it, so the
    // state is never seen before its dissolve: Sam's words heard, the reply
    // begun and whole, and the voice bar listening again.
    const heard = (at: number) => at - 20
    const last = (words: { start: number; end: number }[]) => words[words.length - 1]
    const whole = (at: number, words: { start: number; end: number }[]) => at + Math.round(last(words).start * 30) + 2
    const listening = (at: number, words: { start: number; end: number }[]) => at + Math.ceil(last(words).end * 30) + 4
    const a = cue('j03_seneca')
    const b = cue('j04_added')
    const up = whole(b, j04.words)
    const layers = join(
      retimed(`${SHOT}/playing`, (f) => Math.min(playing.frames - 1, Math.floor(f / 2)), 0, tap),
      talking(tap, spec.duration + 1, [
        cue('s02_stoics') - 2,
        heard(a),
        a - 3,
        whole(a, j03.words),
        listening(a, j03.words),
        cue('s03_bringup') - 2,
        heard(b),
        b - 3,
        up,
      ]),
    )
    return { layers, up }
  }, [spec, tap])
  const talkFrame = (at: number) => Math.min(talk.frames - 1, Math.floor((at - tap) / 2))

  const s = Math.exp(lerp(Math.log(WHOLE.s), Math.log(CLOSE.s), prog(f, m.push, PACE.bigMove, glide)))
  // The position goes with the size, so the phone grows about one still point.
  const u = (s - WHOLE.s) / (CLOSE.s - WHOLE.s)
  const left = lerp(WHOLE.x, CLOSE.x, u) - (BODY.w * s) / 2

  return (
    <Backdrop>
      {/* close, what leaves the top of the frame fades rather than being sliced */}
      <AbsoluteFill style={{ maskImage: `linear-gradient(180deg, rgba(0,0,0,${1 - u}) 18px, #000 44px)` }}>
        <div style={{ position: 'absolute', left, top: lerp(WHOLE.y, CLOSE.y, u), transform: `scale(${s / CLOSE.s})`, transformOrigin: '0 0' }}>
          <PhoneFrame scale={CLOSE.s}>
            <AppScreen layers={layers} />
            <Scroll at={up} before={talkFrame(up - 2)} after={talkFrame(up + SOFT)} />
            <Finger x={ASK.x} y={ASK.y} until={tap} />
          </PhoneFrame>
        </div>
      </AbsoluteFill>

      <Cutting src={`${SHOT}/journal.png`} crop={around(journal.rects.entry, 13, 9, 10)} at={m.journalFlashIn} until={m.journalFlashOut + 8} />
      {/* "It'll be on your brief for Thursday": the line of that brief, as Thursday's scene has it */}
      <Cutting
        src="shots/thu-card/meeting-card.png"
        img={{ w: brief.width, h: brief.height }}
        crop={around(brief.rects.toRaise, 12, 11, 11)}
        at={m.cardAdded + 14}
        until={spec.duration + 40}
      />

      <AbsoluteFill style={{ pointerEvents: 'none' }}>
        <Soon what="phone" style={{ position: 'absolute', right: 1920 - left + 40, top: 964 }} />
      </AbsoluteFill>
      <SayDay where="side" day="Monday · morning" line={CAPTIONS.monday} at={m.caption} until={380} />

      <Sfx name="ui_tap" at={tap - 9} volume={0.51} />
      <Sfx name="whoosh_soft" at={m.journalFlashIn} volume={0.28} />
      <Sfx name="card_pop" at={m.cardAdded} volume={0.51} />
    </Backdrop>
  )
}

// Wednesday morning. The last set of a workout is done on the phone; the
// session is finished; then Health on the computer behind comes forward and,
// once it is still, what was trained lights up on the body.
import React from 'react'
import { AbsoluteFill, Img, interpolate, staticFile, useCurrentFrame } from 'remotion'
import { Backdrop } from '../components/Backdrop'
import { Caption, Eyebrow } from '../components/Caption'
import { Soon } from '../components/Devices'
import { PHONE_IMG, PhoneFrame } from '../components/Phone'
import { CAPTIONS } from '../captions'
import { clamp, glide, lerp, prog, rise } from '../lib/ease'
import { PACE } from '../pace'
import type { SceneProps } from './registry'
import { Sfx } from './Monday-kit'

/** The Body card as captured (public/shots/health/body.json). */
const CARD = { w: 1704, h: 1152 }
const WIN = { x: 622, y: 196, w: 1240 }
const WIN_H = (WIN.w * CARD.h) / CARD.w
/**
 * Alone, the phone is as large as it can be with Finish still in the frame, and
 * runs off the bottom; aside, it stands whole beside the computer.
 */
const PHONE = { alone: { s: 1.095, x: 640, y: 190 }, aside: { s: 0.92, x: 150, y: 198 } }
/** Frames the computer takes to come forward. */
const FORWARD = 44
/** Frames a finger is down on a control before the screen answers. */
const PRESS = 9

/** Frames one screen of the phone takes to give way to the next. */
const FADE = 12

/** Where things were on the phone, CSS px (public/shots/health/phone.json). */
const AT = { done: { x: 195, y: 649 }, effort: { x: 244, y: 176 }, finish: { x: 285, y: 770 } }

const shot = (name: string) => staticFile(`shots/health/${name}`)
const full: React.CSSProperties = { position: 'absolute', left: 0, top: 0, width: '100%', height: '100%' }

export const Health: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const { caption, done, effort, finish, logged, lit, line2 } = spec.marks!
  const forward = prog(f, logged, FORWARD, glide)
  const light = prog(f, lit, PACE.arrive - 4, glide)
  const phoneScale = lerp(PHONE.alone.s, PHONE.aside.s, forward)

  // Each screen fades in over the one before, which stays whole underneath. A
  // control going down under the finger is quicker.
  const screens = [
    { name: 'last-down', at: done - PRESS, over: 4 },
    { name: 'end', at: done, over: FADE },
    { name: 'end-7', at: effort, over: FADE },
    { name: 'finish-down', at: finish - PRESS, over: 4 },
    { name: 'after', at: finish, over: FADE },
  ]

  return (
    <AbsoluteFill>
      <Backdrop />

      {/* the computer, behind */}
      <div
        style={{
          position: 'absolute',
          left: WIN.x,
          top: WIN.y,
          width: WIN.w,
          height: WIN_H,
          borderRadius: 24,
          overflow: 'hidden',
          background: '#0b1020',
          boxShadow: '0 50px 120px rgba(0,0,0,0.55), 0 0 0 1px rgba(255,255,255,0.12)',
          transform: forward < 1 ? `translateX(${(1 - forward) * -30}px) scale(${lerp(0.92, 1, forward)})` : undefined,
          opacity: lerp(0.72, 1, forward),
          filter: forward < 1 ? `blur(${(1 - forward) * 7}px) brightness(${lerp(0.9, 1, forward)})` : undefined,
        }}
      >
        <Img src={shot('body-before.png')} style={full} />
        {f >= lit && <Img src={shot('body-lit.png')} style={{ ...full, opacity: light }} />}
      </div>

      {/* "coming soon": beside the phone while it is alone, under it once aside */}
      <Soon what="phone" until={logged + 10} style={{ position: 'absolute', right: 1920 - PHONE.alone.x + 40, top: 600 }} />

      {/* the phone, in front */}
      <div style={{ position: 'absolute', left: lerp(PHONE.alone.x, PHONE.aside.x, forward), top: lerp(PHONE.alone.y, PHONE.aside.y, forward) }}>
        <PhoneFrame scale={phoneScale}>
          <Screen name="last" />
          {screens.map((x) => f >= x.at && <Screen key={x.name} name={x.name} opacity={prog(f, x.at, x.over)} />)}
          <Finger {...AT.done} until={done} />
          <Finger {...AT.effort} until={effort} />
          <Finger {...AT.finish} until={finish} />
        </PhoneFrame>
        <Soon what="phone" at={logged + 14} style={{ position: 'absolute', top: 868 * phoneScale + 14, left: 0, right: 0, textAlign: 'center' }} />
      </div>

      <Say day="Wednesday · morning" at={caption} until={lit} then={line2} />

      <Sfx name="ui_tap" at={done - PRESS} volume={0.51} />
      <Sfx name="ui_tap" at={effort - PRESS} volume={0.42} />
      <Sfx name="ui_tap" at={finish - PRESS} volume={0.51} />
      <Sfx name="whoosh_soft" at={logged} volume={0.28} />
      <Sfx name="card_pop" at={lit} volume={0.34} />
    </AbsoluteFill>
  )
}

const Screen: React.FC<{ name: string; opacity?: number }> = ({ name, opacity = 1 }) => (
  <Img src={shot(`${name}.png`)} style={{ position: 'absolute', left: 0, top: 0, width: PHONE_IMG.w / PHONE_IMG.dpr, height: PHONE_IMG.h / PHONE_IMG.dpr, opacity }} />
)

/**
 * SayDay's top place, with the day staying while its line is changed. The first
 * line has gone before the body lights; the second comes a little quicker than
 * a caption does by itself, so that it has the time to be read.
 */
const Say: React.FC<{ day: string; at: number; until: number; then: number }> = ({ day, at, until, then }) => (
  <div style={{ position: 'absolute', left: 0, right: 0, top: 54, display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 20 }}>
    <Eyebrow text={day} at={at - 10} />
    <div style={{ display: 'grid', justifyItems: 'center' }}>
      <Caption text={CAPTIONS.health1} at={at} until={until} style={{ gridArea: '1 / 1' }} />
      <Caption text={CAPTIONS.health2} at={then} stagger={2} inDur={20} style={{ gridArea: '1 / 1' }} />
    </div>
  </div>
)

/** A fingertip on glass, down for PRESS frames and gone when the screen changes. */
const Finger: React.FC<{ x: number; y: number; until: number }> = ({ x, y, until }) => {
  const f = useCurrentFrame()
  const d = f - (until - PRESS)
  if (d < -12 || d >= PRESS) return null
  const come = interpolate(d, [-12, -1], [0, 1], { ...clamp, easing: rise })
  const go = interpolate(d, [PRESS - 4, PRESS], [0, 1], clamp)
  const ring = interpolate(d, [0, PRESS], [0, 1], clamp)
  const circle = (r: number): React.CSSProperties => ({ position: 'absolute', left: x - r, top: y - r + (1 - come) * 24, width: r * 2, height: r * 2, borderRadius: '50%', zIndex: 20 })
  return (
    <>
      {d >= 0 && <div style={{ ...circle(40), border: '2px solid rgba(255,255,255,0.7)', opacity: (1 - ring) * 0.9, transform: `scale(${0.5 + ring * 0.8})` }} />}
      <div
        style={{
          ...circle(27),
          background: 'radial-gradient(circle, rgba(255,255,255,0.42) 0%, rgba(255,255,255,0.30) 55%, rgba(255,255,255,0.10) 80%, rgba(255,255,255,0) 100%)',
          boxShadow: 'inset 0 0 0 1.5px rgba(255,255,255,0.4), 0 6px 18px rgba(0,0,0,0.28)',
          opacity: come * (1 - go),
          transform: `scale(${1.25 - come * 0.25 - (d >= 0 ? 0.12 : 0)})`,
        }}
      />
    </>
  )
}

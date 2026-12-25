import React from 'react'
import { interpolate, Sequence, useCurrentFrame } from 'remotion'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { Caption, Eyebrow } from '../components/Caption'
import { AppScreen, IncomingCall, PHONE_IMG, PhoneFrame } from '../components/Phone'
import { camAt, type CamKey } from '../lib/camera'
import { clamp, glide, inOut, prog, rise } from '../lib/ease'
import { useLayout } from '../lib/layout'
import { Findings, fridayTimes, kf, Note, PRESS, Sfx, Sheen, Touch, WalkGround } from './Friday-parts'
import { voFrames } from '../timeline'
import typingIdx from '../../public/shots/friday/rail-typing/index.json'
import replyIdx from '../../public/shots/friday/rail-reply/index.json'
import cardShot from '../../public/shots/friday-phone/card.json'
import listeningIdx from '../../public/shots/friday-phone/listening/index.json'
import speakingIdx from '../../public/shots/friday-phone/speaking/index.json'
import yesIdx from '../../public/shots/friday-phone/yes/index.json'
import sendIdx from '../../public/shots/friday-phone/send/index.json'
import type { SceneProps } from './registry'
import { GoldMark } from './Thursday-parts'

/*
 * Friday -- out on a walk.
 * Film: the desk (the request typed in the rail beside the Proposals folder,
 * then the camera in on Jatayu's panel, where the request, the routine made and
 * "I'll call you on Fridays at three." fill the window and are read) recedes; the ground warms and lights drift past; the phone rises
 * as it starts to ring and is answered on the second ring; Jatayu's phone app
 * opens in the call's chat and reports, while the three proposals float beside
 * the phone; the yes; the draft and its approval land in the same chat; the
 * phone comes closer and stands still to be read; one tap on Send; sent.
 * "No message goes out without your yes."
 * The phone app is not released: "Phone app coming soon" stands under the day
 * label from the ring to the end of the scene.
 * Social: starts on the phone already ringing, under the line that says why it
 * rings, as this cut has no desk: "Every Friday at three, it reads your new
 * proposals and calls you." There "Phone app coming soon" stands on top of the
 * phone and goes with it, until the closing line needs the place.
 *
 * What is on the phone: its own incoming call screen, drawn (`IncomingCall`),
 * then the phone app, captured (shots/friday-phone/, capture/scenes/
 * friday-phone.mjs), 1170x2532 at 3x:
 *   speaking   loop: the run's chat, the bar "Speaking"
 *   listening  loop: the same, the bar "Listening"
 *   yes        sequence in film time from the start of s04_yes: heard, the
 *              reply drafted, the approval card at CARD_AT, and the card
 *              whole, "Waiting for your tap", until the tap
 *   send       sequence from the tap to the end of the scene: Send pressed,
 *              let go at LIFT, when the card becomes its line, "Sent draft to
 *              Ines Duarte...", and Jatayu's word on it. The film holds the
 *              press a little longer than it was shot (PRESS frames)
 */

/** Frames after s04_yes begins that the approval lands in `yes` (both cuts: marks.card - its cue). */
const CARD_AT = 92
/** Frame of `send` on which the finger has let go and the card has closed (friday-phone.mjs LIFT). */
const LIFT = 4

// Phone screen px (390x844) of the controls that are touched: Answer on the
// call screen, and Send on the card, by the capture's own rects.
const ACCEPT = { x: 272, y: 688 }
const onScreen = (r: { x: number; y: number; w: number; h: number }) => ({ x: (r.x + r.w / 2) / PHONE_IMG.dpr, y: (r.y + r.h / 2) / PHONE_IMG.dpr })
const SEND = onScreen(cardShot.rects.send)
/** The middle of the approval card, screen px: what the phone comes closer to. */
const CARD_Y = onScreen(cardShot.rects.card).y

// The two lights on the bar, each looping in a whole number of its own turns.
const listening = { dir: 'shots/friday-phone/listening', frames: listeningIdx.frames, loop: true }
const speaking = { dir: 'shots/friday-phone/speaking', frames: speakingIdx.frames, loop: true }
/** Frames one shot on the phone takes to give way to the next. */
const FADE = 3

export const Friday: React.FC<SceneProps> = ({ spec }) => {
  const { tall, W, H } = useLayout()
  const f = useCurrentFrame()
  const t = fridayTimes(spec)
  const { J5, S4, walk, desk, accept, card, aside, tap, sent, caption, inAt, outAt } = t
  // The film's own frame of each tap: the first one after the finger has gone.
  const opened = accept + 1
  const closed = tap + LIFT
  const D = spec.duration

  // --- the ring. Film: once the desk has gone and the walk is up, the phone
  // rises (1 s, eased) as its first ring starts and is answered on the
  // second. Social: the scene comes in on the phone already in hand and
  // ringing (a short settle, no big move under the crossfade).
  const riseA = desk ? t.ring - 8 : 0
  const riseB = desk ? t.ring + 22 : 26
  const ringSfx = desk ? t.ring - 3 : t.ring
  // phone_ring.wav: rings 0-36 and 60-96 (frames)
  const bursts = [0, 60].map((o) => [ringSfx + o, Math.min(ringSfx + o + 27, accept - 1)] as const)
  const buzz = bursts.some(([a, b]) => f >= a && f <= b) ? Math.sin(f * 2.9) * 1.4 : 0

  // The phone comes closer (and aside in the film) once the approval has
  // landed, centred on the card, and stops: the draft is read on a phone
  // standing still for more than two seconds before the tap.
  const asideA = aside
  const asideB = aside + 30
  // Tall: its top leaves room for two lines and the note under the 250 px where
  // an app that shows such a film puts its own controls, and it is as large as
  // Send allows, which stays above the 300 px they take at the foot.
  const near = tall ? 1.925 : 1.68
  const nearTop = tall ? 474 : 540 - (12 + CARD_Y) * near

  // --- where the phone is (centre x, top, scale)
  let cx: number
  let top: number
  let s: number
  if (!tall) {
    // Rises centred and rings; makes room for the findings; back to centre
    // when Sam says yes (the phone alone while Jatayu drafts); then aside and
    // closer, so the tap, the sent line and the caption all land on a phone
    // that is standing still.
    cx = kf(f, [
      [0, 960],
      [J5 - 4, 960],
      [J5 + 26, 1390],
      [outAt, 1390],
      [outAt + 40, 960],
      [asideA, 960],
      [asideB, 1400],
    ])
    s = kf(f, [
      [0, 1],
      [outAt, 1],
      [outAt + 40, 1.06],
      [asideA, 1.1],
      [asideB, near],
      [D, near * 1.02],
    ])
    top = kf(f, [
      [0, 106],
      [outAt, 106],
      [outAt + 40, 540 - 434 * 1.06],
      [asideA, 540 - 434 * 1.1],
      [asideB, nearTop],
      [D, nearTop - 8],
    ])
  } else {
    // Under the headline while it rings; down, before the proposals come up over
    // it; and up again once they have gone, so that the note that rides on the
    // phone never crosses their words.
    cx = 540
    s = kf(f, [
      [0, 1.41],
      [inAt - 14, 1.42],
      [inAt + 12, TALL.phoneS],
      [outAt + 10, TALL.phoneS + 0.02],
      [outAt + 42, 1.55],
      [asideA, 1.56],
      [asideB, near],
      [D, near * 1.015],
    ])
    top = kf(f, [
      [0, 474],
      [inAt - 14, 470],
      [inAt + 12, TALL.phoneTop],
      [outAt + 10, TALL.phoneTop - 4],
      [outAt + 42, nearTop + 2],
      [asideA, nearTop + 2],
      [asideB, nearTop],
      [D, nearTop - 8],
    ])
  }
  const lift = kf(f, [
    [riseA, desk ? H + 80 - top : 90],
    [riseB, 0],
  ], rise)
  const tiltIn = kf(f, [
    [riseA, desk ? 6 : 2],
    [riseB, 0],
  ], rise)
  const still = interpolate(f, [asideA, asideB], [1, 0.15], { ...clamp, easing: glide })
  const sway = Math.sin(f / 37) * 0.45 * still
  // a slow turn in depth while it is held (product-shot drift), flat for the reading
  const flat = interpolate(f, [asideA, asideB], [1, 0], { ...clamp, easing: glide })
  const amp = tall ? 0.75 : 1
  const rotY = Math.sin((f + 40) / 95) * 6 * amp * flat
  const rotX = Math.cos((f + 10) / 130) * 2.4 * amp * flat
  const bob = Math.sin(f / 21) * 3 * still
  const cy = top + 434 * s + lift + bob

  // --- the walk comes up as the desk recedes
  const walkOn = desk ? interpolate(f, [walk - 6, walk + 36], [0, 1], { ...clamp, easing: glide }) : 1
  const phoneVisible = f >= riseA

  const opening = 1 - interpolate(f, [accept + 1, accept + 16], [0, 1], { ...clamp, easing: rise })

  // Film: the day label and its note stand over the proposals, and when the
  // phone comes back to the middle they make room for it, to the closing
  // line's own left edge.
  const labelX = kf(f, [
    [outAt, 300],
    [outAt + 40, 130 - 66],
  ])

  // Jatayu's report ends, and the bar goes back to listening, before the yes.
  const reportEnd = J5 + voFrames('j05_call')
  // `yes` runs in film time from Sam's line, so its card is on `card`.
  const yesFrom = card - CARD_AT

  return (
    <Backdrop glow={1 - walkOn * 0.4}>
      <WalkGround on={walkOn} W={W} H={H} tall={tall} />

      {desk && <Desk spec={spec} />}
      {desk && <Sfx name="whoosh_slide" at={walk - 6} vol={0.26} dur={40} fadeOut={10} />}

      {/* ---- labels: they stay as long as the phone does */}
      {desk ? (
        <>
          <Eyebrow text="Friday · 15:00" at={walk + 14} style={{ position: 'absolute', left: labelX, top: 132 }} />
          <Note text="Phone app coming soon" at={walk + 20} style={{ position: 'absolute', left: labelX + 66, top: 172, fontSize: 32 }} />
        </>
      ) : (
        // Thursday's place and size for a day label and the line under it, which
        // are still leaving, in the dissolve, for the first ten frames
        <>
          <Eyebrow text="Friday · 15:00" at={7} until={inAt} style={{ position: 'absolute', left: 84 - 66, top: 150 }} />
          <div style={{ position: 'absolute', left: 84, top: 214 }}>
            <Caption text={'Every Friday at three, it reads\nyour new proposals and calls you.'} at={9} until={inAt} variant="line" align="left" accent={['calls']} stagger={1} inDur={12} outDur={10} maxWidth={960} />
          </div>
        </>
      )}

      {/* ---- what Jatayu found */}
      <div style={{ position: 'absolute', left: tall ? TALL.cardLeft : 300, top: tall ? TALL.cardTop : 244 }}>
        <Findings
          w={tall ? TALL.cardW : 740}
          inAt={inAt}
          outAt={outAt}
          sweepAt={t.sweepAt}
          pickAt={t.pickAt}
          fitsAt={t.fitsAt}
          clashAt={t.clashAt}
          findings
          gap={tall ? 28 : 40}
        />
      </div>

      {/* ---- the phone */}
      {phoneVisible && (
        <div
          style={{
            position: 'absolute',
            left: 0,
            top: 0,
            width: 414,
            height: 868,
            transformOrigin: '50% 50%',
            transform: `translate(${cx - 207 + buzz}px, ${cy - 434}px) perspective(2200px) rotateX(${rotX}deg) rotateY(${rotY}deg) rotate(${tiltIn + sway}deg) scale(${s})`,
          }}
        >
          <PhoneFrame
            style={{
              boxShadow:
                '0 60px 120px rgba(0,0,0,0.6), 0 0 0 1.5px rgba(255,255,255,0.12), inset 0 0 0 2px rgba(255,255,255,0.06), 24px 30px 90px rgba(255,150,70,0.10)',
            }}
          >
            {f < accept + 16 && (
              // from half a frame before: the rings round the mark start again
              // every 48 frames of it, and on a frame that is exactly there
              // (the press, in the tall cut) `Avatar` draws none of them
              <Sequence from={riseA - 0.5} layout="none">
                <IncomingCall accept={accept - 3 - (riseA - 0.5)} time="15:00" />
              </Sequence>
            )}
            {f >= accept + 1 && (
              // the app opens out of the call screen, as a phone opens an app:
              // a window onto it that grows, so the status bar both share
              // stays where it is
              <div
                style={{
                  position: 'absolute',
                  inset: 0,
                  overflow: 'hidden',
                  opacity: interpolate(f, [accept, accept + 3], [0, 1], clamp),
                  clipPath: f < accept + 16 ? `inset(${opening * 40}% ${opening * 36}% round ${opening * 54}px)` : undefined,
                }}
              >
                <AppScreen
                  layers={[
                    // each runs on under the next one's fade: a fade is over what is there
                    { source: { seq: listening }, from: accept, to: J5 + FADE },
                    { source: { seq: speaking }, from: J5, to: reportEnd + FADE, fade: FADE },
                    { source: { seq: listening }, from: reportEnd, to: yesFrom + FADE, fade: FADE },
                    { source: { seq: { dir: 'shots/friday-phone/yes', frames: yesIdx.frames } }, from: yesFrom, to: closed - PRESS, fade: FADE },
                    // Send under the finger, then let go
                    { source: { seq: { dir: 'shots/friday-phone/send', frames: sendIdx.frames, to: LIFT - 1 } }, from: closed - PRESS, to: closed },
                    { source: { seq: { dir: 'shots/friday-phone/send', frames: sendIdx.frames, from: LIFT } }, from: closed },
                  ]}
                />
              </div>
            )}
            <Touch x={ACCEPT.x} y={ACCEPT.y} until={opened} />
            <Touch x={SEND.x} y={SEND.y} until={closed} />
            <Sheen turn={rotY / 6} />
          </PhoneFrame>
        </div>
      )}

      {/* tall: what the phone shows is not released yet, said on top of the phone, wherever it is */}
      {!desk && (
        <div style={{ position: 'absolute', left: 0, right: 0, top: top - TALL.noteGap, display: 'flex', justifyContent: 'center' }}>
          <Note text="Phone app coming soon" at={2} until={caption + 2} style={{ fontSize: 46 }} />
        </div>
      )}

      {/* ---- the line, big, held to the end */}
      {tall ? (
        <div style={{ position: 'absolute', left: 0, right: 0, top: 246, display: 'flex', justifyContent: 'center' }}>
          <Caption text={'No message goes out\nwithout your yes.'} at={caption} variant="hero" accent={['yes']} stagger={2.2} inDur={18} style={{ fontSize: 86 }} />
        </div>
      ) : (
        <div style={{ position: 'absolute', left: 130, top: 430 }}>
          <Caption text={'No message goes out\nwithout your yes.'} at={caption} variant="hero" align="left" accent={['yes']} stagger={2.2} inDur={18} style={{ fontSize: 84 }} />
        </div>
      )}

      {/* ---- sound */}
      <Sfx name="street_ambience" at={desk ? walk - 6 : 0} vol={0.3} loop dur={D - (desk ? walk - 6 : 0)} fadeOut={14}
        volume={(g) =>
          interpolate(g, desk ? [walk - 6, walk + 36] : [0, 8], [0, 1], clamp) *
          interpolate(g, [J5 - 14, J5], [0.46, 0.2], clamp)
        }
      />
      <Sfx name="phone_ring" at={ringSfx} vol={0.5} dur={accept + 1 - ringSfx} fadeOut={3} />
      <Sfx name="ui_tap" at={opened - PRESS} vol={0.5} dur={10} />
      <Sfx name="notification" at={card - 1} vol={0.28} dur={28} />
      <Sfx name="ui_tap" at={closed - PRESS} vol={0.55} dur={10} />
      <Sfx name="sent_swoosh" at={sent - 2} vol={0.42} dur={22} />
    </Backdrop>
  )
}

// The tall cut's call layout: the proposals card (with the two findings under
// it) on top, the phone below it, its note between them (`noteGap` above the
// phone's edge). Placed so that the last line on the phone ends above Jatayu's
// subtitle.
const TALL = { cardLeft: 140, cardTop: 110, cardW: 800, phoneTop: 892, phoneS: 1.1, noteGap: 73 }

// ------------------------------------------------------------------ the desk (film)

// The captures (friday.manifest.json), timed by their own `beats`: rail-typing
// types two characters a frame until `typed`; rail-reply is sent at 0, the
// "Created routine" card is done at `made` and "I'll call you on Fridays at
// three." finished at `said`, and it runs on from there, the bird coming to
// rest.
const TYPED = typingIdx.beats.typed
const TYPE_RATE = 0.3 // two characters a frame at three tenths: 18 a second
const REPLY_RATE = 1.25
const IMG = { w: typingIdx.width, h: typingIdx.height }
const DESK = { w: 1500, h: 938 }

/**
 * Where the camera comes to rest: Jatayu's panel across the whole window, from
 * its name down past the reply. No line of the folder beside it is in view.
 */
const PANEL: CamKey = (() => {
  const { rail, userTurn } = replyIdx.rects
  const w = rail.w * 1.07
  const h = (w * DESK.h) / DESK.w
  // the name stands 0.095 of the panel's width above the request
  return { at: 0, cx: rail.x + rail.w / 2, cy: userTurn.y - rail.w * 0.108 + h / 2, zoom: IMG.w / w }
})()

const grow = (r: { x: number; y: number; w: number; h: number }, px: number, py: number) => ({ x: r.x - px, y: r.y - py, w: r.w + 2 * px, h: r.h + 2 * py })

/**
 * Before leaving. The folder with the three proposals is seen whole, the last
 * words of the request going in beside it; it is sent, and the camera goes in
 * to Jatayu's panel until the request, the routine and the reply fill the
 * window, a gold mark round what was asked and then round the answer. They are
 * held there, to be read in full, until the window recedes for the walk: the
 * phone ringing afterwards is this request being kept.
 */
const Desk: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const walk = spec.marks?.walk ?? 205
  const send = spec.marks?.send ?? 42
  if (f > walk + 28) return null

  // The typing (18 characters a second) ends a beat before the send, so the
  // scene opens on the request most of the way typed.
  const typed = send - 6
  const typeFrom = Math.max(6, Math.round(TYPED - typed * TYPE_RATE))
  const made = send + Math.round(replyIdx.beats.made / REPLY_RATE)
  const said = send + Math.round(replyIdx.beats.said / REPLY_RATE)

  const cam: CamKey[] = [
    { at: 0, full: true },
    { at: send - 6, cx: IMG.w / 2, cy: IMG.h / 2, zoom: 1, ease: (t) => t },
    { ...PANEL, at: send + 34, ease: inOut },
    // it goes on coming a little, as every shot does
    { ...PANEL, zoom: (PANEL as { zoom: number }).zoom * 1.018, at: walk + 24, ease: (t) => t },
  ]
  const c = camAt(f, cam, IMG.w, IMG.h, DESK.w, DESK.h)
  const k = (DESK.w / IMG.w) * c.zoom
  const askT = prog(f, send + 24, 26)
  const replyT = prog(f, said + 2, 22)
  const markOut = prog(f, walk - 14, 10)

  // Recede: the window drifts back and away as the walk begins.
  const r = interpolate(f, [walk - 4, walk + 24], [0, 1], { ...clamp, easing: inOut })
  const scale = 1 - 0.16 * interpolate(f, [walk - 6, walk + 26], [0, 1], { ...clamp, easing: glide })

  return (
    <>
      <Eyebrow text="Friday" at={4} until={walk + 2} style={{ position: 'absolute', left: 144, top: 58 }} />
      <div
        style={{
          position: 'absolute',
          left: 210,
          top: 112,
          transformOrigin: '50% 45%',
          transform: `translateY(${-r * 30}px) scale(${scale})`,
          opacity: 1 - r,
          filter: r > 0.01 ? `blur(${r * 10}px)` : undefined,
        }}
      >
        <AppWindow
          w={DESK.w}
          h={DESK.h}
          imgW={IMG.w}
          imgH={IMG.h}
          cam={cam}
          layers={[
            { source: { seq: { dir: 'shots/friday/rail-typing', frames: typingIdx.frames, from: typeFrom, to: TYPED, rate: TYPE_RATE } }, to: send },
            { source: { seq: { dir: 'shots/friday/rail-reply', frames: replyIdx.frames, rate: REPLY_RATE } }, from: send },
          ]}
        >
          {f >= send && markOut < 1 && (
            <div style={{ position: 'absolute', left: DESK.w / 2 - c.cx * k, top: DESK.h / 2 - c.cy * k, opacity: 1 - markOut }}>
              {askT > 0 && <GoldMark rect={ASK_RECT} k={k} t={askT} glow={0.8} />}
              {replyT > 0 && <GoldMark rect={REPLY_RECT} k={k} t={replyT} glow={0.8} />}
            </div>
          )}
        </AppWindow>
      </div>
      <Sfx name="room_tone" at={0} vol={0.4} dur={walk + 20} fadeOut={20} loop />
      <Sfx name="key_typing" at={0} vol={0.3} dur={typed} fadeOut={6} />
      <Sfx name="ui_tap" at={send - 1} vol={0.3} dur={8} />
      <Sfx name="whoosh_soft" at={send + 2} vol={0.14} dur={36} fadeOut={10} />
      <Sfx name="card_pop" at={made} vol={0.35} dur={8} />
    </>
  )
}

/** The request's bubble: it takes the right 0.88 of its row. */
const ASK_RECT = (() => {
  const { userTurn: u, rail } = replyIdx.rects
  return grow({ ...u, x: u.x + u.w * 0.12, w: u.w * 0.88 }, rail.w * 0.01, rail.w * 0.01)
})()

/** The reply's words, not the panel's whole width: they take 0.567 of their box. */
const REPLY_RECT = (() => {
  const { reply, rail } = replyIdx.rects
  return grow({ ...reply, w: reply.w * 0.567 }, rail.w * 0.016, rail.w * 0.008)
})()

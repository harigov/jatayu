import React from 'react'
import { Img, interpolate, Sequence, staticFile, useCurrentFrame } from 'remotion'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { Caption, Eyebrow } from '../components/Caption'
import { Soon } from '../components/Devices'
import { IncomingCall, PHONE_IMG, PhoneFrame } from '../components/Phone'
import { CAPTIONS } from '../captions'
import { camAt, type CamKey } from '../lib/camera'
import { clamp, glide, inOut, rise } from '../lib/ease'
import { useLayout } from '../lib/layout'
import { PACE } from '../pace'
import { Findings, fridayTimes, PhoneChat, PRESS, Sfx, Spotlight, Touch, WalkGround, type ChatState } from './Friday-parts'
import { voFrames } from '../timeline'
import typingIdx from '../../public/shots/friday/rail-typing/index.json'
import replyIdx from '../../public/shots/friday/rail-reply/index.json'
import cardShot from '../../public/shots/friday-phone/card.json'
import listeningIdx from '../../public/shots/friday-phone/listening/index.json'
import speakingIdx from '../../public/shots/friday-phone/speaking/index.json'
import yesIdx from '../../public/shots/friday-phone/yes/index.json'
import sendIdx from '../../public/shots/friday-phone/send/index.json'
import type { SceneProps } from './registry'

/*
 * Friday, one thing at a time.
 * The desk: one wide shot of the Proposals folder with the request going into
 * the rail; it is sent; one slow push, the window narrowing to Jatayu's panel; the routine
 * and the reply come;
 * held. The window leaves and the walk comes up. The phone comes in where it
 * stays for the call, rings, is answered into Jatayu's phone app, and the three
 * proposals stand beside it while Jatayu reports. They leave; Sam says yes; the
 * phone comes close and stands still; the approval card lands, is read, and
 * Send is tapped. The line comes, and the phone goes back to where it was,
 * whole and still: the next scene begins from it.
 *
 * What is on the phone: its own incoming call screen, drawn (`IncomingCall`),
 * then the phone app, captured (shots/friday-phone/, capture/scenes/
 * friday-phone.mjs), 1170x2532 at 3x:
 *   speaking   loop: the run's chat, the bar "Speaking"
 *   listening  loop: the same, the bar "Listening"
 *   yes        sequence in film time from the start of s04_yes: heard, the
 *              reply drafted, the approval card at CARD_AT, and the card
 *              whole, "Waiting for your tap", until the tap
 *   send       sequence from the tap: Send pressed, let go at LIFT; "Sent
 *              draft to Ines Duarte..." and Jatayu's word on it. The film holds
 *              the press a little longer than it was shot (PRESS frames), takes
 *              the card out, then brings in the line
 */

/** Frames after s04_yes begins that the approval lands in `yes` (marks.card - its cue). */
const CARD_AT = 92
/** Frame of `send` on which the finger has let go and the card has closed (friday-phone.mjs LIFT). */
const LIFT = 4
/** Frames of `send` from which the line says "Sent", and Jatayu's word is there. */
const MARKED = 15
const SAID = 24
/** How far the chat goes up for the card (CSS px, from the captures). */
const CARD_RISE = 216
/** Frames the card takes to leave; then the chat closes up over its place. */
const OUT = 6

// Phone screen px (390x844) of the controls that are touched: Answer on the
// call screen, and Send on the card, by the capture's own rects.
const ACCEPT = { x: 272, y: 688 }
type Rect = { x: number; y: number; w: number; h: number }
const onScreen = (r: Rect) => ({ x: (r.x + r.w / 2) / PHONE_IMG.dpr, y: (r.y + r.h / 2) / PHONE_IMG.dpr })
const boxOf = (r: Rect) => ({ x: r.x / PHONE_IMG.dpr, y: r.y / PHONE_IMG.dpr, w: r.w / PHONE_IMG.dpr, h: r.h / PHONE_IMG.dpr })
const SEND = onScreen(cardShot.rects.send)
/** Frames the phone takes to go back to where it stood. */
const BACK = 32
/** The middle of the approval card, screen px: what the phone comes closer to. */
const CARD_Y = onScreen(cardShot.rects.card).y

// Where the phone stands (centre, scale): whole, for the call and at the end;
// and close, its card in the middle of the frame, to read the draft.
const WHOLE = { x: 1390, y: 540, s: 1.15 }
const CLOSE = { x: 1390, y: 540 - (12 + CARD_Y - 434) * 2, s: 2 }

/** Frame `i` of one of the phone's captured sequences, held at its ends. */
const shot = (dir: string, i: number, n: number) => `shots/friday-phone/${dir}/${String(Math.max(0, Math.min(n - 1, Math.round(i)))).padStart(4, '0')}.jpg`
// The two lights on the bar, each looping in a whole number of its own turns.
const loop = (dir: string, from: number, n: number) => (f: number) => shot(dir, (((f - from) % n) + n) % n, n)

export const Friday: React.FC<SceneProps> = ({ spec }) => {
  const { W, H } = useLayout()
  const f = useCurrentFrame()
  const t = fridayTimes(spec)
  const { J5, walk, accept, near, card, tap, sent, caption, back } = t
  // The film's own frame of each tap: the first one after the finger has gone.
  const opened = accept + 1
  const callOn = interpolate(f, [accept + 1, accept + 6], [1, 0], clamp)
  const closed = tap + LIFT
  const D = spec.duration

  // --- the phone comes in once the desk has gone, and rings
  const inAt = walk + 22
  const arrive = interpolate(f, [inAt, inAt + 36], [0, 1], { ...clamp, easing: rise })
  const ringSfx = accept - 60
  // phone_ring.wav rings for its first 36 frames
  const buzz = f >= ringSfx && f <= ringSfx + 27 ? Math.sin(f * 2.9) * 1.2 : 0

  // --- one move in, to read the card; one move back, to the end
  const toClose = interpolate(f, [near, near + PACE.bigMove], [0, 1], { ...clamp, easing: glide })
  const toWhole = interpolate(f, [back, back + BACK], [0, 1], { ...clamp, easing: glide })
  const close = toClose * (1 - toWhole)
  const cx = WHOLE.x + (CLOSE.x - WHOLE.x) * close
  const cy = WHOLE.y + (CLOSE.y - WHOLE.y) * close
  const s = WHOLE.s + (CLOSE.s - WHOLE.s) * close

  const walkOn = interpolate(f, [walk - 4, walk + 36], [0, 1], { ...clamp, easing: glide })

  // Jatayu's report ends, and the bar goes back to listening, before the yes.
  const reportEnd = J5 + voFrames('j05_call')
  // `yes` runs in film time from Sam's line, so its card is on `card`.
  const yesFrom = card - CARD_AT

  // Every state of the chat, each one softened into the next.
  const yes = (from: number, to: number) => (g: number) => shot('yes', Math.max(from, Math.min(to, g - yesFrom)), yesIdx.frames)
  const sending = (from: number, at: number, to: number) => (g: number) => shot('send', Math.min(to, from + g - at), sendIdx.frames)
  const line = closed + OUT
  const said = sent + 14
  /** 1 to 0 over 8 frames from `at`: what is under the veil comes in. */
  const unveil = (at: number) => (g: number) => interpolate(g, [at, at + 8], [1, 0], clamp)
  const states: ChatState[] = [
    { at: accept, src: loop('listening', accept, listeningIdx.frames) },
    // the bar's word and the status lines change in one frame
    { at: J5, src: loop('speaking', J5, speakingIdx.frames) },
    { at: reportEnd, src: loop('listening', reportEnd, listeningIdx.frames) },
    // Sam is heard, the reply is drafted
    { at: yesFrom, src: yes(0, 69) },
    { at: yesFrom + 70, src: yes(70, 73), fade: 8 },
    { at: yesFrom + 74, src: yes(74, 81) },
    { at: yesFrom + 82, src: yes(82, 91) },
    // the card comes up
    { at: card, src: yes(CARD_AT, yesIdx.frames - 1), fade: 5, rise: CARD_RISE, move: 20 },
    // Send under the finger, let go, and the card leaves
    {
      at: closed - PRESS,
      src: (g) => shot('send', Math.min(LIFT - 1, g - (closed - PRESS)), sendIdx.frames),
      fade: 3,
      veil: { top: 290, o: (g) => interpolate(g, [closed, line], [0, 1], clamp) },
    },
    // the chat closes up and the line it became comes in, then Jatayu's word
    { at: line, src: sending(MARKED, line, SAID - 1), rise: -CARD_RISE, move: 16, veil: { top: 502, o: unveil(line + 2) } },
    { at: said, src: sending(SAID, said, sendIdx.frames - 1), veil: { top: 570, o: unveil(said) } },
    // the end of it, as a still: the next scene begins on this picture
    { at: back + 24, src: () => 'shots/friday-phone/sent.png', fade: 12 },
  ]

  return (
    <Backdrop glow={1 - walkOn * 0.4}>
      <WalkGround on={walkOn} W={W} H={H} />

      <Desk spec={spec} />

      {/* ---- labels: they stay as long as the phone does */}
      <Eyebrow text="Friday · 15:00" at={inAt} style={LABEL} />
      {/* beside the phone, left of it in every place it stands */}
      <Soon what="phone" at={inAt} style={{ position: 'absolute', right: W - 930, top: 962 }} />

      {/* ---- what Jatayu found */}
      <div style={{ position: 'absolute', left: 130, top: 190 }}>
        <Findings w={820} inAt={t.inAt} outAt={t.outAt} pickAt={t.pickAt} fitsAt={t.fitsAt} clashAt={t.clashAt} />
      </div>

      {/* ---- the phone */}
      {f >= inAt && (
        <div
          style={{
            position: 'absolute',
            left: 0,
            top: 0,
            width: 414,
            height: 868,
            transformOrigin: '50% 50%',
            opacity: arrive,
            transform: `translate(${cx - 207 + buzz}px, ${cy - 434 + (1 - arrive) * 30}px) scale(${s})`,
          }}
        >
          <PhoneFrame
            style={{
              boxShadow:
                '0 60px 120px rgba(0,0,0,0.6), 0 0 0 1.5px rgba(255,255,255,0.12), inset 0 0 0 2px rgba(255,255,255,0.06), 24px 30px 90px rgba(255,150,70,0.10)',
            }}
          >
            {f >= accept + 1 && <div style={{ position: 'absolute', inset: 0, background: '#0b0d2a' }} />}
            {f < accept + 6 && (
              // from half a frame before: the rings round the mark start again
              // every 48 frames of it, and on a frame that is exactly there
              // `Avatar` draws none of them
              <div style={{ position: 'absolute', inset: 0, opacity: callOn }}>
                <Sequence from={inAt - 0.5} layout="none">
                  <IncomingCall accept={accept - 3 - (inAt - 0.5)} time="15:00" />
                </Sequence>
              </div>
            )}
            {f >= accept + 1 && (
              <>
                {/* the status bar both share stays */}
                <div style={{ position: 'absolute', left: 0, top: 0, width: 390, height: 47, overflow: 'hidden', opacity: 1 - callOn }}>
                  <Img src={staticFile(shot('listening', 0, listeningIdx.frames))} style={{ width: 390, height: 844 }} />
                </div>
                <div style={{ position: 'absolute', inset: 0, opacity: interpolate(f, [accept + 6, accept + 14], [0, 1], clamp) }}>
                  <PhoneChat states={states} />
                </div>
              </>
            )}
            <Spotlight card={boxOf(cardShot.rects.card)} message={boxOf(cardShot.rects.message)} send={boxOf(cardShot.rects.send)} on={card + 22} move={tap - 36} off={closed + 2} />
            <Touch x={ACCEPT.x} y={ACCEPT.y} until={opened} />
            <Touch x={SEND.x} y={SEND.y} until={closed} />
          </PhoneFrame>
        </div>
      )}

      {/* ---- the line, held to the end */}
      <div style={{ position: 'absolute', left: 130, top: 430 }}>
        <Caption text={CAPTIONS.friday} at={caption} variant="hero" align="left" accent={['yes']} stagger={0.6} inDur={12} maxWidth={800} style={{ fontSize: 80 }} />
      </div>

      {/* ---- sound */}
      <Sfx name="street_ambience" at={walk - 6} vol={0.3} loop dur={D - (walk - 6)} fadeOut={14}
        volume={(g) =>
          interpolate(g, [walk - 6, walk + 36], [0, 1], clamp) *
          interpolate(g, [J5 - 14, J5], [0.46, 0.2], clamp)
        }
      />
      <Sfx name="phone_ring" at={ringSfx} vol={0.8} dur={accept + 1 - ringSfx} fadeOut={3} />
      <Sfx name="ui_tap" at={opened - PRESS} vol={0.59} dur={10} />
      <Sfx name="notification" at={card - 1} vol={0.38} dur={28} />
      <Sfx name="ui_tap" at={closed - PRESS} vol={0.59} dur={10} />
      <Sfx name="sent_swoosh" at={sent - 2} vol={0.45} dur={22} />
    </Backdrop>
  )
}

// ------------------------------------------------------------------ the desk (film)

// The captures (friday.manifest.json), timed by their own `beats`: rail-typing
// types one character a frame until `typed`; rail-reply is sent at 0, the
// "Created routine" card is done at `made` and "I'll call you on Fridays at
// three." finished at `said`, and it runs on from there, the bird coming to
// rest.
const TYPED = typingIdx.beats.typed
const TYPE_RATE = PACE.cps / 30
const IMG = { w: typingIdx.width, h: typingIdx.height }
const DESK = { w: 1440, h: 900 }

// The window on screen at the start and at the end of the push, and the part of
// the capture (image px) it shows. The push narrows it to Jatayu's panel alone,
// from its head to a little under the reply, as a card in the middle.
const rail = replyIdx.rects.rail
const OPEN = { x: 240, y: 150, w: DESK.w, h: DESK.h, right: IMG.w, top: 0, s: DESK.w / IMG.w, r: 14 }
const CARD = { x: 455, y: 110, w: 1010, h: 860, right: rail.x + rail.w - 8, top: rail.y + 8, s: 1010 / (rail.w - 16), r: 40 }

/** The window at `k` of the way in: where it stands and what its camera sees. */
const narrowed = (k: number) => {
  const mix = (a: number, b: number) => a + (b - a) * k
  const w = mix(OPEN.w, CARD.w)
  const h = mix(OPEN.h, CARD.h)
  const s = Math.exp(mix(Math.log(OPEN.s), Math.log(CARD.s)))
  // held by its right and top edges, so that the panel is never cut on the way
  const cam: CamKey = { at: 0, cx: mix(OPEN.right, CARD.right) - w / s / 2, cy: mix(OPEN.top, CARD.top) + h / s / 2, zoom: (s * IMG.w) / w }
  return { x: mix(OPEN.x, CARD.x), y: mix(OPEN.y, CARD.y), w, h, r: mix(OPEN.r, CARD.r), cam }
}

/** The day labels, on the desk and beside the phone. */
const LABEL: React.CSSProperties = { position: 'absolute', left: 64, top: 100 }

/** The push, after the request has been sent. */
const PUSH = 6
/** When the routine and the reply are there, after the send: the camera has stopped by then. */
const MADE = 90

/** A frame of rail-reply by which the words are whole and the status line under them is gone. */
const SAID_FROM = 60

/** The reply comes in softly: the bare rail (frame 0) lies over it and goes. */
const ReplyIn: React.FC<{ at: number; cam: CamKey; w: number; h: number }> = ({ at, cam, w, h }) => {
  const f = useCurrentFrame()
  if (f < at || f >= at + 10 || !('zoom' in cam)) return null
  const s = (cam.zoom! * w) / IMG.w
  const r = replyIdx.rects.reply
  const x = r.x - 8
  const y = r.y - 6
  return (
    <div style={{ position: 'absolute', left: (x - cam.cx! + w / s / 2) * s, top: (y - cam.cy! + h / s / 2) * s, width: (r.w + 16) * s, height: (r.h + 12) * s, overflow: 'hidden', opacity: interpolate(f, [at, at + 10], [1, 0], clamp) }}>
      <Img src={staticFile('shots/friday/rail-reply/0000.jpg')} style={{ position: 'absolute', left: -x * s, top: -y * s, width: IMG.w * s, height: IMG.h * s, maxWidth: 'none' }} />
    </div>
  )
}

/**
 * Before leaving. The folder with the three proposals is seen whole, the last
 * words of the request going in beside it; it is sent; the camera goes in, once
 * and slowly, and only Jatayu's panel is left; then the routine is made and the reply comes,
 * and they are held until the window leaves for the walk: the phone ringing
 * afterwards is this request being kept.
 */
const Desk: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const walk = spec.marks!.walk
  const send = spec.marks!.send
  if (f > walk + 26) return null

  const typeFrom = Math.max(0, Math.round(TYPED - send * TYPE_RATE))
  const made = send + MADE

  const win = narrowed(interpolate(f, [send + PUSH, send + PUSH + PACE.bigMove], [0, 1], { ...clamp, easing: inOut }))
  const gone = interpolate(f, [walk - 4, walk + 24], [0, 1], { ...clamp, easing: inOut })
  const reply = { dir: 'shots/friday/rail-reply', frames: replyIdx.frames }

  return (
    <>
      <Eyebrow text="Friday" at={4} until={walk} style={LABEL} />
      <div style={{ position: 'absolute', left: win.x, top: win.y, transform: `scale(${1 - 0.03 * gone})`, opacity: 1 - gone }}>
        <AppWindow
          w={win.w}
          h={win.h}
          radius={win.r}
          imgW={IMG.w}
          imgH={IMG.h}
          cam={[win.cam]}
          layers={[
            { source: { seq: { dir: 'shots/friday/rail-typing', frames: typingIdx.frames, from: typeFrom, to: TYPED, rate: TYPE_RATE } }, to: send + 4 },
            // the request becomes a sent turn, "Thinking" under it
            { source: { seq: { ...reply, to: 7 } }, from: send, to: made, fade: 4 },
            // one change of status, in one frame: the routine made, and the reply
            { source: { seq: { ...reply, from: SAID_FROM } }, from: made },
          ]}
        >
          <ReplyIn at={made} cam={win.cam} w={win.w} h={win.h} />
        </AppWindow>
      </div>
      <Sfx name="room_tone" at={0} vol={0.3} dur={walk + 20} fadeOut={20} loop />
      <Sfx name="key_typing" at={0} vol={0.42} dur={send - 4} fadeOut={6} />
      <Sfx name="ui_tap" at={send - 1} vol={0.42} dur={8} />
      <Sfx name="card_pop" at={made} vol={0.42} dur={8} />
    </>
  )
}

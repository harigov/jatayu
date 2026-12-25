import React from 'react'
import { AbsoluteFill, Easing, useCurrentFrame } from 'remotion'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { Caption } from '../components/Caption'
import type { CamKey } from '../lib/camera'
import { envelope, glide, inOut, lerp, prog } from '../lib/ease'
import { XFADE } from '../timeline'
import lockIdx from '../../public/shots/private/lock/index.json'
import unlockIdx from '../../public/shots/private/unlock/index.json'
import { Pointer, Sfx, trackKeys, type Track } from './Open-parts'
import type { SceneProps } from './registry'

// 5. Private (film only). Friday evening: the pointer goes to Lock at the foot
// of the app bar and clicks; the lock is instant, and the camera walks into
// the vault -- the window opens out to the whole frame around the lock
// screen, "Jatayu is locked". The password goes in, Unlock, and as
// "Unlocking…" shows the window steps back, the app coming straight back
// inside it (no boot screen: the real unlock has none).
//
// The three lines stack under it and stay: each arrives at its mark
// and nothing leaves before it has been read, so the scene ends on all three
// together under the open app. The first says what is sealed, on two rows: the
// film has shown files too, and the Files folder is an ordinary folder.
//
// Paced to be followed (Dec 5 review): the app is seen whole before the
// push to Lock; the lock screen is seen whole as the window opens out, and
// only then does the camera ease in to the field for the password; the step
// back after Unlock takes most of two seconds. Every move eases in and out.

const IMG = { w: 3072, h: 1920 } // every private/* capture is 3072x1920
const back = Easing.bezier(0.6, 0, 0.3, 1) // the window stepping back after the unlock (in and out)
// Mark, title, field and Unlock (lock-screen.json: 731 to 1205 down) above the middle, room for the words below.
const CARD_VIEW = { cx: 1536, cy: 1106, zoom: 1.6 }
const LINE3_MIN = 100 // frames line 3 is on screen before the cut, at least
const LINE = { size: 54, row: 61, gap: 23 } // the stacked lines: a row's height, and what stands between two of them
/** The unlock as it was shot: the first dot, the last, the pointer setting off, Unlock pressed, the app back. */
const SHOT = unlockIdx.beats

export const Private: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const D = spec.duration
  const m = spec.marks ?? {}
  const lockClick = m.lockClick ?? 28
  const line1 = m.line1 ?? 48
  const line2 = m.line2 ?? 132
  const line3 = Math.min(m.line3 ?? 200, D - XFADE / 2 - LINE3_MIN)

  // lock: captured 4..34 (pointer travel, press at 34) over film 0..lockClick,
  // at about real speed
  const lockRate = Math.min(1.5, 30 / lockClick)
  const locked = lockClick + 1
  // unlock, as it was shot, a frame for a frame: the dots go in as line 2
  // lands, the pointer goes to Unlock, "Unlocking…", and the app is back
  const typeAt = line2 - 16 // its first frame here
  const uFilm = (i: number) => typeAt + i
  const moveAt = uFilm(SHOT.move)
  const unlockClick = uFilm(SHOT.click)
  const appBack = uFilm(SHOT.open)
  const seqEnd = uFilm(unlockIdx.frames - 1)
  // the window steps back as the pointer reaches Unlock, so that it has
  // mostly cleared the lines' rows as line 3 arrives; the camera has been
  // easing out since the pointer set off, so the app comes back already
  // seen nearly whole rather than as a close crop
  const stepAt = Math.min(unlockClick - 4, line3 - 18)
  const STEP = 54

  // the window: floating -> the whole frame (locked) -> floating again
  const OPEN = 40 // the window opening out to the frame around the lock screen
  const e1 = prog(f, locked, OPEN, glide)
  const e2 = prog(f, stepAt, STEP, back)
  // the lock screen is held whole, then the camera eases in to it,
  // arriving as the password starts
  const pushAt = locked + OPEN + 14
  const pushEnd = Math.max(pushAt + 24, typeAt + 2)
  // once it has settled it goes on coming forward a little, the whole window
  // in view: a closer camera would cut the app bar's words
  const drift = 1 + 0.016 * prog(f, stepAt + STEP, D - stepAt - STEP, (t) => t)
  const w = lerp(lerp(1560, 1920, e1), 992, e2) * drift
  const h = lerp(lerp(975, 1080, e1), 620, e2) * drift
  const cy = lerp(540, 378, e2)
  const radius = lerp(lerp(22, 0, e1), 18, e2)
  // the lock screen sits a touch dim; the app wakes from dim to full
  // once it has cleared the lines, so that they stay legible over it
  const wake = prog(f, Math.max(appBack, stepAt + STEP - 24), 30, inOut)
  const dim = f < appBack ? 1 - 0.1 * e1 : lerp(0.64, 1, wake)

  // while the window steps back past the lines, the ground comes up behind
  // them, so that nothing of the app is read through them
  const veil = prog(f, stepAt - 4, 16) * (1 - prog(f, stepAt + STEP - 10, 16))

  const cam: CamKey[] = [
    { at: 0, cx: 1536, cy: 960, zoom: 1 },
    { at: 4, cx: 1536, cy: 960, zoom: 1 },
    { at: locked, cx: 1200, cy: 1220, zoom: 1.2, ease: inOut },
    { at: locked + OPEN, cx: 1536, cy: 1000, zoom: 1.04, ease: inOut },
    { at: pushAt, cx: 1536, cy: 1010, zoom: 1.06, ease: (t) => t },
    { at: pushEnd, ...CARD_VIEW, ease: inOut },
    { at: moveAt, cx: 1536, cy: 1101, zoom: 1.63, ease: (t) => t },
    { at: stepAt + STEP, cx: 1536, cy: 960, zoom: 1, ease: inOut },
  ]

  const keys = [
    ...trackKeys(lockIdx.cursor as Track, (i) => (i - 4) / lockRate, 4, 34),
    ...trackKeys(unlockIdx.cursor as Track, uFilm, SHOT.move, SHOT.open),
  ]
  // the pointer only while a hand is on it
  const pointerOn = Math.max(envelope(f, -10, locked + 26, 1, 14), envelope(f, moveAt - 2, appBack + 10, 4, 12))

  const capY = 724
  const rowY = (rows: number, gaps: number) => rows * LINE.row + gaps * LINE.gap
  const capStyle: React.CSSProperties = { position: 'absolute', fontSize: LINE.size, lineHeight: `${LINE.row}px`, textShadow: '0 2px 30px rgba(5,6,26,0.6)' }

  return (
    <Backdrop>
      <AbsoluteFill>
        <div style={{ position: 'absolute', left: 960 - w / 2, top: cy - h / 2, filter: dim < 1 ? `brightness(${dim})` : undefined }}>
          <AppWindow
            imgW={IMG.w}
            imgH={IMG.h}
            w={w}
            h={h}
            radius={radius}
            cam={cam}
            layers={[
              { source: { seq: { dir: 'shots/private/lock', frames: lockIdx.frames, from: 4, rate: lockRate } }, from: 0, to: locked },
              { source: { still: 'shots/private/lock-screen.png' }, from: locked, to: typeAt },
              { source: { seq: { dir: 'shots/private/unlock', frames: unlockIdx.frames } }, from: typeAt, to: seqEnd },
              { source: { still: 'shots/private/overview.png' }, from: seqEnd },
            ]}
          >
            <Pointer keys={keys} cam={cam} imgW={IMG.w} imgH={IMG.h} w={w} h={h} opacity={pointerOn} />
          </AppWindow>
        </div>

        {veil > 0 && (
          <AbsoluteFill style={{ opacity: veil, background: `linear-gradient(180deg, rgba(6,8,32,0) ${capY - 130}px, rgb(6,8,32) ${capY - 24}px, rgb(5,6,28) 100%)` }} />
        )}

        <AbsoluteFill style={{ alignItems: 'center', top: capY, height: 'auto', bottom: 'auto' }}>
          <Caption text={'Your mail, notes and journal are kept\non your computer, sealed with your key.'} variant="line" at={line1} stagger={2.6} inDur={20} maxWidth={1700} style={capStyle} />
          <Caption text="No account. No telemetry. No data on our servers." variant="line" at={line2} stagger={3.6} inDur={20} maxWidth={1700} style={{ ...capStyle, top: rowY(2, 1) }} />
          <Caption text="Bring your own AI — or run every model on your own machine." variant="line" at={line3} stagger={2.4} inDur={20} maxWidth={1700} style={{ ...capStyle, top: rowY(3, 2) }} />
        </AbsoluteFill>
      </AbsoluteFill>
      <Sfx name="ui_click" at={lockClick - 7} volume={0.3} />
      <Sfx name="lock_click" at={lockClick} volume={0.5} />
      <Sfx name="key_typing" at={uFilm(SHOT.typeFrom)} volume={0.28} dur={SHOT.typed - SHOT.typeFrom + 4} fadeOut={5} />
      <Sfx name="ui_click" at={unlockClick - 6} volume={0.34} />
      <Sfx name="whoosh_soft" at={stepAt + 2} volume={0.16} />
    </Backdrop>
  )
}

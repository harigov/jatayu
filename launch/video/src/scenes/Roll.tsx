import React from 'react'
import { AbsoluteFill, interpolate, Sequence, useCurrentFrame } from 'remotion'
import { CAPTIONS } from '../captions'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { Caption } from '../components/Caption'
import type { CursorKey } from '../components/Cursor'
import type { CamKey, Rect } from '../lib/camera'
import { clamp, glide, rise } from '../lib/ease'
import { PACE } from '../pace'
import { Sfx } from './Open-parts'
import type { SceneProps } from './registry'
import mail from '../../public/shots/roll-mail/open/index.json'
import drag from '../../public/shots/roll-calendar/drag/index.json'

// 2. Roll call, on the computer: three beats. In each a window arrives, one
// thing happens in it, it is held, and it gives way to the next.

/** Each beat's Sequence begins this long before its mark. */
const HALF = 10
// The old beat is all but gone before the new one shows: pages of text laid
// over each other read as a fault.
const LAG = 4
/** A change of state inside a capture is crossfaded over this many frames. */
const SOFT = 12

/** A view of a capture, in image px: its left edge, top and width. */
const view = (x: number, y: number, w: number, imgW: number, vw: number, vh: number) => ({
  cx: x + w / 2,
  cy: y + (w * vh) / vw / 2,
  zoom: imgW / w,
})

/** A captured pointer, its captured frame 0 shown at local frame `at`. */
const pointer = (track: Array<{ i: number; x: number; y: number; down: boolean }>, at: number): CursorKey[] =>
  track.map((p, i) => ({ at: at + p.i, x: p.x, y: p.y, click: p.down && !track[i - 1]?.down }))

const pad4 = (i: number) => String(i).padStart(4, '0')

/**
 * A captured action from local frame `at`, up to its frame `change`, where the
 * app redraws at once: the frame before is held and the sequence's last frame
 * comes in over it.
 */
const action = (dir: string, m: { frames: number; ext: string }, at: number, change: number) => [
  { source: { seq: { dir, frames: m.frames, ext: m.ext as 'jpg', start: at, rate: 1 } }, to: at + change },
  { source: { still: `${dir}/${pad4(change - 1)}.${m.ext}` }, from: at + change, to: at + change + SOFT + 1 },
  { source: { still: `${dir}/${pad4(m.frames - 1)}.${m.ext}` }, from: at + change, fade: SOFT },
]

/** A window that settles into its place from a little below, at local frame `at`. */
const Settle: React.FC<{ at: number; x: number; y: number; children: React.ReactNode }> = ({ at, x, y, children }) => {
  const f = useCurrentFrame()
  const o = interpolate(f, [at + HALF - LAG, at + 2 * HALF + LAG], [0, 1], clamp)
  const t = interpolate(f, [at, at + PACE.arrive], [0, 1], { ...clamp, easing: rise })
  return <div style={{ position: 'absolute', left: x, top: y, opacity: o, transform: `translateY(${(1 - t) * 24}px)` }}>{children}</div>
}

// The one-window beats: the window every beat and the turn share.
export const WIN = { x: 272, y: 176, w: 1376, h: 860 }

// Frames below are of the beat's Sequence, which begins HALF before its mark.

/** The pointer opens Marta's note, which is then left to be read. */
const Mail: React.FC = () => {
  // the captured pointer sets off at its frame 4 and presses at 28
  const at = 36
  // the window without the bar of apps
  const cam: CamKey[] = [{ at: 0, ...view(150, 96, 2050, mail.width, WIN.w, WIN.h) }]
  return (
    <>
      <Settle at={0} x={WIN.x} y={WIN.y}>
        <AppWindow layers={action('shots/roll-mail/open', mail, at, 29)} imgW={mail.width} imgH={mail.height} w={WIN.w} h={WIN.h} cam={cam} cursor={pointer(mail.cursor, at)} />
      </Settle>
      <Sfx name="ui_click" at={at + 28 - 6} volume={0.51} />
    </>
  )
}

/** A block is dragged from Monday to Wednesday, in the week after the film's. */
const Calendar: React.FC = () => {
  const at = HALF + 22
  // the whole week, without the bar of apps
  const cam: CamKey[] = [{ at: 0, ...view(182, 97, 1876, drag.width, WIN.w, WIN.h) }]
  return (
    <>
      <Settle at={0} x={WIN.x} y={WIN.y}>
        <AppWindow layers={action('shots/roll-calendar/drag', drag, at, 46)} imgW={drag.width} imgH={drag.height} w={WIN.w} h={WIN.h} cam={cam} cursor={pointer(drag.cursor, at)} />
      </Settle>
      <Sfx name="ui_tap" at={at + 46} volume={0.48} />
    </>
  )
}

/** A board's painted card: `rect` of the capture fills the window. */
const Card: React.FC<{ src: string; imgW: number; imgH?: number; rect: Rect; w: number; h: number }> = ({ src, imgW, imgH = imgW * 0.625, rect, w, h }) => (
  <AppWindow layers={[{ source: { still: src } }]} imgW={imgW} imgH={imgH} w={w} h={h} cam={[{ at: 0, ...view(rect.x, rect.y, rect.w, imgW, w, h) }]} />
)

/** Health, then Money and Screen time, settle in one after another. */
const Life: React.FC = () => {
  const big = { x: 120, y: 192, w: 1680, h: 400 }
    // as tall as makes the screen time card's two margins alike
  const small = { w: 828, h: 394, y: big.y + big.h + 24 }
  // all three have landed within 40 frames of the beat's mark
  const money = 10
  const time = 18
  return (
    <>
      <Settle at={0} x={big.x} y={big.y}>
        {/* up to the card's last column (medications), which is left out */}
        <Card src="shots/roll-life/health.png" imgW={2880} rect={{ x: 728, y: 224, w: 1712, h: 0 }} w={big.w} h={big.h} />
      </Settle>
      <Settle at={money} x={big.x} y={small.y}>
        <Card src="shots/roll-life/money.png" imgW={2332} imgH={1600} rect={{ x: 728, y: 224, w: 1552, h: 0 }} w={small.w} h={small.h} />
      </Settle>
      <Settle at={time} x={big.x + big.w - small.w} y={small.y}>
        <Card src="shots/roll-life/screentime.png" imgW={2560} rect={{ x: 728, y: 224, w: 726, h: 0 }} w={small.w} h={small.h} />
      </Settle>
      <Sfx name="card_pop" at={money + 4} volume={0.34} />
      <Sfx name="card_pop" at={time + 4} volume={0.34} />
    </>
  )
}

const BEATS = [
  { Beat: Mail, caption: CAPTIONS.rollMail },
  { Beat: Calendar, caption: CAPTIONS.rollCalendar },
  { Beat: Life, caption: CAPTIONS.rollLife },
]

export const Roll: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const lead = spec.marks?.lead ?? 14
  const L = spec.marks?.beat ?? 97
  // the first beat is longer, so that the letter can be read
  const first = spec.marks?.first ?? L
  return (
    <Backdrop>
      {BEATS.map(({ Beat, caption }, i) => {
        const mark = lead + (i ? first + (i - 1) * L : 0)
        const len = i ? L : first
        const last = i === BEATS.length - 1
        const from = mark - HALF
        const to = last ? spec.duration : mark + len + HALF
        const out = last ? 1 : interpolate(f, [mark + len - HALF - LAG, mark + len - 2], [1, 0], { ...clamp, easing: glide })
        return (
          <React.Fragment key={i}>
            <Sequence from={from} durationInFrames={to - from} name={`roll:${i + 1}`}>
              <AbsoluteFill style={{ opacity: out }}>
                <Beat />
              </AbsoluteFill>
            </Sequence>
            <Caption
              text={caption}
              at={mark - 2}
              until={last ? Infinity : mark + len - 2}
              stagger={2}
              inDur={20}
              outDur={12}
              maxWidth={1700}
              style={{ position: 'absolute', left: 0, right: 0, margin: '0 auto', top: 74 }}
            />
            {i > 0 && <Sfx name="whoosh_soft" at={mark - 6} volume={0.28} />}
          </React.Fragment>
        )
      })}
    </Backdrop>
  )
}

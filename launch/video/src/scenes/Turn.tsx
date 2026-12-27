import React from 'react'
import { AbsoluteFill, Img, staticFile, useCurrentFrame } from 'remotion'
import { CAPTIONS } from '../captions'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { Caption } from '../components/Caption'
import { glide, inOut, lerp, prog } from '../lib/ease'
import { Sfx } from './Open-parts'
import { win } from '../theme'
import type { SceneProps } from './registry'
import { WIN } from './Roll'
import before from '../../public/shots/roll-mail/ask-before.json'
import after from '../../public/shots/roll-mail/rail.json'

// 3. The turn. The windows of the roll call slide together into one; in it the
// pointer presses Ask and the assistant opens beside the page.

// Where each window floats before they close, and how late it sets off. The
// last is the one they close into, so it is drawn on top.
const FLOAT = [
  { src: 'shots/roll-calendar/moved.png', x: 1305, y: 430, late: 3 },
  { src: 'shots/roll-life/health.png', x: 450, y: 760, late: 2 },
  { src: 'shots/roll-life/money.png', x: 960, y: 760, late: 4 },
  { src: 'shots/roll-life/screentime.png', x: 1470, y: 760, late: 1 },
  { src: 'shots/roll-mail/ask-before.png', x: 615, y: 430, late: 0 },
]
const SMALL = 420

const JOIN = 4
const JOINED = 46
// the first line is leaving as the pointer presses
const CLICK = 155
// the panel slides in from the window's edge, and is in as the second line rises
const OPEN = CLICK + 2
const SLIDE = 20
// the page beside it has made room by then: it redraws under the middle of the
// slide, quickly, since two settings of one letter are hard on the eye
const PAGE = { from: OPEN + 7, fade: 10 }

export const Turn: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const line1 = spec.marks?.line1 ?? 48
  const line2 = spec.marks?.line2 ?? 176
  // a few percent nearer while the second line is read
  const near = lerp(1, 1.03, prog(f, line2 + 20, spec.duration - line2 - 20, inOut))
  const s = WIN.w / after.width
  const rail = after.rects.rail
  const slid = prog(f, OPEN, SLIDE)
  const ask = before.rects.ask
  const press = { x: ask.x + ask.w * 0.55, y: ask.y + ask.h * 0.6 }
  return (
    <Backdrop>
      {f < JOINED &&
        FLOAT.map((k, i) => {
          const t = prog(f, JOIN + k.late, JOINED - JOIN - k.late, glide)
          const w = lerp(SMALL, WIN.w, t)
          const h = w * 0.625
          return (
            <Img
              key={i}
              src={staticFile(k.src)}
              style={{
                position: 'absolute',
                left: lerp(k.x, WIN.x + WIN.w / 2, t) - w / 2,
                top: lerp(k.y, WIN.y + WIN.h / 2, t) - h / 2,
                width: w,
                height: h,
                borderRadius: win.radius,
                boxShadow: '0 30px 70px rgba(0,0,0,0.5), 0 0 0 1px rgba(255,255,255,0.10)',
              }}
            />
          )
        })}
      {f >= JOINED && (
        <div style={{ position: 'absolute', left: WIN.x, top: WIN.y, transform: `scale(${near})`, transformOrigin: '50% 40%' }}>
          <AppWindow
            layers={[{ source: { still: 'shots/roll-mail/ask-before.png' } }, { source: { still: 'shots/roll-mail/rail.png' }, ...PAGE }]}
            imgW={before.width}
            imgH={before.height}
            w={WIN.w}
            h={WIN.h}
            cursor={
              f >= CLICK - 24
                ? [
                    { at: CLICK - 24, x: press.x + 420, y: press.y + 420 },
                    { at: CLICK - 3, ...press },
                    { at: CLICK, ...press, click: true },
                  ]
                : undefined
            }
          >
            {f >= OPEN && (
              <div style={{ position: 'absolute', left: rail.x * s, top: rail.y * s, width: rail.w * s, height: rail.h * s, overflow: 'hidden' }}>
                <Img
                  src={staticFile('shots/roll-mail/rail.png')}
                  style={{ position: 'absolute', left: (1 - slid) * rail.w * s - rail.x * s, top: -rail.y * s, width: WIN.w, height: after.height * s, clipPath: `inset(0 0 0 ${rail.x * s}px)` }}
                />
              </div>
            )}
          </AppWindow>
        </div>
      )}
      <AbsoluteFill style={{ alignItems: 'center' }}>
        <Caption text={CAPTIONS.turn1} variant="title" at={line1} stagger={1} inDur={16} until={CLICK + 2} outDur={8} maxWidth={1700} style={{ position: 'absolute', top: 58 }} />
        <Caption text={CAPTIONS.turn2} variant="title" at={line2} stagger={1} inDur={12} maxWidth={1700} style={{ position: 'absolute', top: 58 }} />
      </AbsoluteFill>
      <Sfx name="whoosh_soft" at={JOIN + 2} volume={0.35} />
      <Sfx name="ui_click" at={CLICK - 6} volume={0.51} />
    </Backdrop>
  )
}

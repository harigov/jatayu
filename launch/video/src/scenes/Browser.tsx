// Tuesday, in the browser: Jatayu's side panel beside a swimming pool's page.
// The window is seen whole, the film goes in once to the two lesson times and
// the panel, and there Sam asks and the answer comes.
import React from 'react'
import { AbsoluteFill, useCurrentFrame } from 'remotion'
import pool from '../../public/shots/browser/pool/index.json'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { SayDay } from '../components/SayDay'
import { CAPTIONS, ON_SCREEN } from '../captions'
import { PACE } from '../pace'
import type { SceneSpec } from '../timeline'
import { Sfx } from './Monday-kit'

/** Clear of the caption above it. */
const WIN = { x: 200, y: 190, w: 1520, h: 860 }

export const Browser: React.FC<{ spec: SceneSpec }> = ({ spec }) => {
  const f = useCurrentFrame()
  const m = spec.marks!
  // The pictures may have been taken with a later answer than the timeline has
  // now: the difference is left out of the wait, where only the dot moves.
  const late = pool.replyStart - m.replyStart
  const taken = f >= m.replied ? Infinity : f >= m.send + 8 ? f + late : f
  const i = Math.max(0, Math.min(pool.frames - 1, taken - pool.from))
  // Close: from under the address bar, to the window's right and bottom edges.
  const close = {
    cx: pool.width - pool.close / 2,
    cy: (pool.top + pool.height) / 2,
    zoom: pool.width / pool.close,
  }
  return (
    <AbsoluteFill>
      <Backdrop />
      <SayDay where="top" day="Tuesday" line={CAPTIONS.browser} at={m.caption} />
      <div style={{ position: 'absolute', left: WIN.x, top: WIN.y }}>
        <AppWindow
          layers={[{ source: { still: `shots/browser/pool/${String(i).padStart(4, '0')}.jpg` } }]}
          imgW={pool.width}
          imgH={pool.height}
          w={WIN.w}
          h={WIN.h}
          cam={[
            { at: m.look, full: true },
            { at: m.look + PACE.move, ...close },
          ]}
        />
      </div>
      <Sfx name="key_typing" at={m.typeStart} dur={Math.ceil((ON_SCREEN.browserAsk.length / PACE.cps) * 30)} volume={0.42} />
      <Sfx name="sent_swoosh" at={m.send} volume={0.38} />
    </AbsoluteFill>
  )
}

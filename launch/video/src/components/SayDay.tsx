// The day and the line of one of the four screens (Monday on the phone, Tuesday
// in the browser and on the iPad, Wednesday on the keyboard). The four are a
// set, and are seen as one because they are always the same thing in the same
// place: the day in gold, and under it one line, in one size, arriving at the
// same moment of its scene.
import React from 'react'
import { AbsoluteFill } from 'remotion'
import { Caption, Eyebrow } from './Caption'

/**
 * `side`: beside a tall device (a phone), in the left of the frame and level
 * with its middle. `top`: over a wide one (a browser, a tablet).
 */
export const SayDay: React.FC<{ day: string; line: string; at: number; until?: number; where: 'side' | 'top' }> = ({ day, line, at, until, where }) => (
  <AbsoluteFill style={{ pointerEvents: 'none' }}>
    {where === 'top' ? (
      <div style={{ position: 'absolute', left: 0, right: 0, top: 54, display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 20 }}>
        <Eyebrow text={day} at={at - 10} until={until} />
        <Caption text={line} at={at} until={until} variant="line" align="center" />
      </div>
    ) : (
      <div style={{ position: 'absolute', left: 150, top: 0, bottom: 0, width: 760, display: 'flex', flexDirection: 'column', justifyContent: 'center', gap: 26 }}>
        <Eyebrow text={day} at={at - 10} until={until} />
        <Caption text={line} at={at} until={until} variant="line" align="left" maxWidth={760} />
      </div>
    )}
  </AbsoluteFill>
)

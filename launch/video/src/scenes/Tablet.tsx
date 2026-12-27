import React from 'react'
import { Audio, Img, interpolate, Sequence, staticFile, useCurrentFrame } from 'remotion'
import { Backdrop } from '../components/Backdrop'
import { Soon } from '../components/Devices'
import { Frames } from '../components/Frames'
import { SayDay } from '../components/SayDay'
import { CAPTIONS } from '../captions'
import { clamp, glide, prog } from '../lib/ease'
import { PACE } from '../pace'
import reading from '../../public/shots/tablet/reading.json'
import typing from '../../public/shots/tablet/typing/index.json'
import { color } from '../theme'
import type { SceneProps } from './registry'

// The iPad, on its side: The Hound of the Baskervilles in the reader and Jatayu
// beside the page (capture/scenes/tablet-book.mjs). The page is read and Sam
// types who Mortimer is, with the whole iPad in view. Once it is sent, the
// camera goes in by the iPad's top right corner until the answer can be read,
// and stays there.

const SHOT = 'shots/tablet'
// The iPad that was captured (CSS px), and its bezel.
const SCREEN = { w: reading.width / reading.dpr, h: reading.height / reading.dpr }
const BEZEL = 16
const PAD = { w: SCREEN.w + 2 * BEZEL, h: SCREEN.h + 2 * BEZEL }
const TOP = 206
// Whole, then close: the panel's 14 px words are 26 px in the frame, and the
// left edge falls between the app's own sidebar and the page.
const WIDE = { s: 1, right: (1920 + PAD.w) / 2 }
const NEAR = { s: 1.87, right: 1896 }
const WORD = reading.rects.mortimer

const mix = (a: number, b: number, t: number) => a + (b - a) * t

// Frames of the reply capture: the search done and Jatayu thinking, the first
// word, the last word, and the reply closed.
const THINKING = 36
const FIRST = 42
const LAST = 72
const CLOSED = 99
const still = (dir: string, i: number) => staticFile(`${SHOT}/${dir}/${String(i).padStart(4, '0')}.jpg`)
/** How long one state of the screen takes to become the next. */
const FADE = 14
// On sending, the empty chat's words go over the first frames and the question
// comes over the next ones; the message box changes in one frame.
const GONE = 6
const COME = 8
/** Above this line of the screen is the chat, below it the message box. */
const BOX = 700
/** One captured state, filling the screen (or a band of it) over what is under it. */
const screen = (src: string, opacity = 1, clip?: string) => (
  <Img src={src} style={{ position: 'absolute', inset: 0, width: '100%', height: '100%', opacity, clipPath: clip }} />
)

export const Tablet: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const m = spec.marks ?? {}
  const T = m.typeStart
  const S = m.send
  const line = prog(f, T - 24, 18, glide)
  const e = prog(f, m.push, PACE.move + 4, glide)
  // the words stream from `replyStart` and are all there at `replied`
  const word = Math.round(interpolate(f, [m.replyStart, m.replied], [FIRST, LAST], clamp))
  const sent = f < m.replyStart ? THINKING : word
  const closeAt = m.replied + 2
  const s = mix(WIDE.s, NEAR.s, e)
  const left = mix(WIDE.right, NEAR.right, e) - PAD.w * s

  return (
    <Backdrop>
      <SayDay where="top" day="Tuesday · evening" line={CAPTIONS.tablet} at={m.caption} />
      {/* laid out at 1x and scaled whole, so that the word's line goes with it */}
      <div
        style={{
          position: 'absolute',
          left: 0,
          top: 0,
          width: PAD.w,
          height: PAD.h,
          transformOrigin: '0 0',
          transform: `translate(${left}px, ${TOP}px) scale(${s})`,
          boxSizing: 'border-box',
          padding: BEZEL,
          borderRadius: 40,
          background: 'linear-gradient(160deg, #3a3d4f 0%, #15161d 40%, #0c0d12 100%)',
          boxShadow: '0 60px 120px rgba(0,0,0,0.6), 0 0 0 1.5px rgba(255,255,255,0.12), inset 0 0 0 2px rgba(255,255,255,0.06)',
        }}
      >
        <div style={{ position: 'relative', width: SCREEN.w, height: SCREEN.h, borderRadius: 25, overflow: 'hidden', background: '#000' }}>
          {f < T ? (
            screen(staticFile(`${SHOT}/reading.png`))
          ) : f < S + GONE + COME ? (
            // the last of the typing stays under what was sent while that comes in
            <Frames seq={{ dir: `${SHOT}/typing`, frames: typing.frames, start: T }} />
          ) : null}
          {f >= S && f < S + GONE + COME && (
            <>
              {screen(staticFile(`${SHOT}/cleared.png`), prog(f, S, GONE, glide), `inset(0 0 ${SCREEN.h - BOX}px 0)`)}
              {screen(still('reply', THINKING), 1, `inset(${BOX}px 0 0 0)`)}
            </>
          )}
          {f >= S + GONE && f < closeAt + FADE && screen(still('reply', sent), prog(f, S + GONE, COME, glide))}
          {f >= closeAt && screen(still('reply', CLOSED), prog(f, closeAt, FADE, glide))}
          <div
            style={{
              position: 'absolute',
              left: WORD.x / reading.dpr,
              top: (WORD.y + WORD.h) / reading.dpr - 3,
              width: (WORD.w / reading.dpr) * line,
              height: 3,
              borderRadius: 2,
              background: color.gold,
            }}
          />
        </div>
      </div>
      <Soon what="tablet" style={{ position: 'absolute', right: 80, top: 50 }} />

      <Sequence from={T} durationInFrames={typing.frames - 1} layout="none">
        <Audio src={staticFile('audio/sfx/key_typing.wav')} volume={0.48} />
      </Sequence>
      <Sequence from={S - 1} durationInFrames={12} layout="none">
        <Audio src={staticFile('audio/sfx/ui_tap.wav')} volume={0.51} />
      </Sequence>
      <Sequence from={m.push} durationInFrames={PACE.bigMove} layout="none">
        <Audio src={staticFile('audio/sfx/whoosh_soft.wav')} volume={0.28} />
      </Sequence>
    </Backdrop>
  )
}

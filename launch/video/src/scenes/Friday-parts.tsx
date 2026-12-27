import React from 'react'
import { AbsoluteFill, Audio, Img, interpolate, Sequence, staticFile, useCurrentFrame } from 'remotion'
import { AppWindow } from '../components/AppWindow'
import { PACE } from '../pace'
import { Caption } from '../components/Caption'
import { clamp, fall, glide, inOut, rise } from '../lib/ease'
import { color, font } from '../theme'
import type { SceneSpec } from '../timeline'
import j05 from '../../public/audio/vo/j05_call.json'
import s04 from '../../public/audio/vo/s04_yes.json'
import j06 from '../../public/audio/vo/j06_approve.json'
import folder from '../../public/shots/friday/files-proposals.json'

// Helpers for the Friday scene (the walk, the call, the yes).

// ------------------------------------------------------------------ sound

/** A one-shot (or trimmed) SFX at scene frame `at`. */
export const Sfx: React.FC<{ name: string; at: number; vol: number; dur?: number; fadeOut?: number; loop?: boolean; volume?: (f: number) => number }> = ({
  name,
  at,
  vol,
  dur,
  fadeOut = 4,
  loop,
  volume,
}) => {
  if (at < 0 && !loop) return null
  const len = dur ?? 120
  return (
    <Sequence from={Math.max(0, at)} durationInFrames={len} layout="none" name={`sfx:${name}`}>
      <Audio
        src={staticFile(`audio/sfx/${name}.wav`)}
        loop={loop}
        // else a looped sound's volume starts again at every turn
        loopVolumeCurveBehavior={loop ? 'extend' : undefined}
        volume={(f) => {
          const base = volume ? volume(f + Math.max(0, at)) : vol
          return dur ? base * interpolate(f, [len - fadeOut, len], [1, 0], clamp) : base
        }}
      />
    </Sequence>
  )
}

// ------------------------------------------------------------- the beats, from the words

type Words = { words: Array<{ word: string; start: number; end: number }> }

export const vo = { j05: j05 as Words, s04: s04 as Words, j06: j06 as Words }
/** Scene frame at which word `i` of a clip starting at `at` begins. */
export const wordAt = (w: Words, at: number, i: number) => at + Math.round(w.words[i].start * 30)

/**
 * Every beat of the scene in scene frames, from the marks and voice cues. The
 * words said on the call place the findings.
 */
export function fridayTimes(spec: SceneSpec) {
  const m = spec.marks ?? {}
  const cue = (id: string) => spec.vo.find((c) => c.id === id)?.at ?? 0
  const J5 = cue('j05_call')
  const S4 = cue('s04_yes')
  const J6 = cue('j06_approve')
  return {
    J5,
    S4,
    J6,
    send: m.send,
    walk: m.walk,
    accept: m.accept,
    near: m.near,
    // the approval lands on "You'll need to approve...", never before it
    card: Math.max(m.card, wordAt(vo.j06, J6, 1)),
    tap: m.tap,
    sent: m.sent,
    caption: m.caption,
    back: m.back,
    // the proposals come once the app has opened, and have gone before the
    // phone moves
    inAt: m.accept + 24,
    outAt: m.near - 30,
    pickAt: wordAt(vo.j05, J5, 5), // "second"
    fitsAt: wordAt(vo.j05, J5, 6), // "fits"
    clashAt: wordAt(vo.j05, J5, 12), // "clashes"
  }
}

// ------------------------------------------------------------- the small print

/** One quiet line in the film's own type, under a day label: what the picture alone would mislead about. */
export const Note: React.FC<{ text: string; at: number; until?: number; style?: React.CSSProperties }> = ({ text, at, until = Infinity, style }) => {
  const f = useCurrentFrame()
  if (f < at || f > until) return null
  const a = interpolate(f, [at, at + 14], [0, 1], { ...clamp, easing: rise })
  const b = until === Infinity ? 1 : interpolate(f, [until - 10, until], [1, 0], { ...clamp, easing: fall })
  return (
    <div
      style={{
        fontFamily: font.sans,
        fontWeight: 540,
        letterSpacing: '-0.012em',
        lineHeight: 1.1,
        whiteSpace: 'nowrap',
        color: 'rgba(245,243,238,0.86)',
        opacity: Math.min(a, b),
        transform: `translateY(${(1 - a) * 8}px)`,
        ...style,
      }}
    >
      {text}
    </div>
  )
}

// ------------------------------------------------------------- the walk

// Out-of-focus lights: a few big near ones (soft, faint, drifting faster), a
// middle layer, and small far points (crisper, brighter, slower).
const BOKEH = Array.from({ length: 30 }).map((_, i) => {
  const r = (n: number) => {
    const x = Math.sin(i * 127.1 + n * 311.7) * 43758.5453
    return x - Math.floor(x)
  }
  const tones = ['255,198,128', '255,172,100', '255,216,168', '255,150,112', '196,206,255', '255,228,196']
  const layer = i % 3 // 0 near, 1 middle, 2 far
  const size = layer === 0 ? 210 + r(3) * 130 : layer === 1 ? 90 + r(3) * 80 : 26 + r(3) * 34
  return {
    x: r(1),
    y: r(2),
    size,
    speed: layer === 0 ? 0.6 : layer === 1 ? 0.36 : 0.18,
    tone: tones[Math.floor(r(5) * tones.length)],
    a: layer === 0 ? 0.045 + r(6) * 0.04 : layer === 1 ? 0.06 + r(6) * 0.05 : 0.07 + r(6) * 0.06,
    edge: layer === 0 ? 0.6 : layer === 1 ? 0.75 : 0.85, // where the rim sits (softer when near)
    ph: r(7) * 6.28,
  }
})

/**
 * Out on a walk: the midnight ground warms towards late-afternoon gold, and
 * soft out-of-focus lights drift past (as if walking a street, the camera
 * focused on the phone). `on` 0..1 fades the whole thing in.
 */
export const WalkGround: React.FC<{ on: number; W: number; H: number }> = ({ on, W, H }) => {
  const f = useCurrentFrame()
  if (on <= 0) return null
  return (
    <AbsoluteFill style={{ opacity: on, pointerEvents: 'none' }}>
      {/* warm light from low and to one side */}
      <AbsoluteFill
        style={{
          background: 'linear-gradient(180deg, rgba(20,22,70,0) 0%, rgba(88,52,110,0.22) 48%, rgba(190,108,78,0.28) 82%, rgba(255,170,96,0.30) 100%)',
        }}
      />
      <AbsoluteFill
        style={{
          background: `radial-gradient(55% 70% at 88% 96%, rgba(255,176,96,${0.34 + Math.sin(f / 70) * 0.03}) 0%, rgba(255,140,80,0.10) 45%, transparent 72%)`,
        }}
      />
      {BOKEH.map((b, i) => {
        const sz = b.size
        const span = W + sz * 2
        const x = (((b.x * span - f * b.speed) % span) + span) % span - sz
        // mostly in the warm lower part of the frame, bobbing a touch with the walk
        const y = H * (0.22 + b.y * 0.8) + Math.sin(f / 46 + b.ph) * 5 * b.speed - sz / 2
        const a = b.a * (0.8 + 0.2 * Math.sin(f / 33 + b.ph))
        const e = b.edge * 70
        return (
          <div
            key={i}
            style={{
              position: 'absolute',
              left: x,
              top: y,
              width: sz,
              height: sz,
              borderRadius: '50%',
              background: `radial-gradient(circle closest-side, rgba(${b.tone},${a * 0.62}) 0%, rgba(${b.tone},${a * 0.78}) ${e}%, rgba(${b.tone},${a}) ${e + 18}%, rgba(${b.tone},0) 100%)`,
            }}
          />
        )
      })}
      {/* keep the top calm for type */}
      <AbsoluteFill style={{ background: 'linear-gradient(180deg, rgba(5,6,26,0.55) 0%, rgba(5,6,26,0) 34%)' }} />
    </AbsoluteFill>
  )
}

// ------------------------------------------------------------- touches on the phone

/** Frames a finger is down on a control, from landing on it to letting go. */
export const PRESS = 9

/**
 * A fingertip on glass: a soft disc that comes down on a control, presses for
 * PRESS frames with a ring going out from it, and is gone, ring and all, on
 * `until`, the frame on which the screen has changed. The ring is the press's:
 * it never plays over what the press brought. Phone-screen px.
 */
export const Touch: React.FC<{ x: number; y: number; until: number }> = ({ x, y, until }) => {
  const f = useCurrentFrame()
  const d = f - (until - PRESS) // frames since it landed
  if (d < -8 || d >= PRESS) return null
  const inT = interpolate(d, [-8, -1], [0, 1], { ...clamp, easing: rise })
  const outT = interpolate(d, [PRESS - 4, PRESS], [0, 1], clamp)
  const press = interpolate(d, [-2, 1, PRESS - 4, PRESS - 1], [0, 1, 1, 0], clamp)
  const ring = interpolate(d, [0, PRESS], [0, 1], clamp)
  const r = 26
  return (
    <div style={{ position: 'absolute', left: x, top: y, width: 0, height: 0, zIndex: 20, pointerEvents: 'none' }}>
      {d >= 0 && (
        <div
          style={{
            position: 'absolute',
            left: -40,
            top: -40,
            width: 80,
            height: 80,
            borderRadius: '50%',
            border: '2px solid rgba(255,255,255,0.7)',
            opacity: (1 - ring) * 0.9,
            transform: `scale(${0.5 + ring * 0.8})`,
          }}
        />
      )}
      <div
        style={{
          position: 'absolute',
          left: -r,
          top: -r,
          width: r * 2,
          height: r * 2,
          borderRadius: '50%',
          background: 'radial-gradient(circle, rgba(255,255,255,0.30) 0%, rgba(255,255,255,0.22) 55%, rgba(255,255,255,0.08) 80%, rgba(255,255,255,0) 100%)',
          boxShadow: 'inset 0 0 0 1.5px rgba(255,255,255,0.35), 0 0 18px rgba(255,255,255,0.12)',
          opacity: inT * (1 - outT),
          transform: `scale(${(1.25 - inT * 0.25) * (1 - press * 0.18)})`,
        }}
      />
    </div>
  )
}

// ------------------------------------------------------------- what it found

// The proposals folder, cropped from the real Files capture (image px): from
// its name down to the third file, and across as far as the longest name.
const ROWS = [folder.rects.fileAtelier, folder.rects.fileCasaVerde, folder.rects.fileNorthlight]
const CROP = { x: folder.rects.head.x - 20, y: folder.rects.head.y - 12, w: 880, h: ROWS[2].y + ROWS[2].h + 36 - folder.rects.head.y }

/**
 * The three proposals (a crop of the real Files list) beside the phone while
 * Jatayu reports: the second row picked out on "the second", and the two
 * findings as the line's own words when they are said.
 */
export const Findings: React.FC<{ w: number; inAt: number; outAt: number; pickAt: number; fitsAt: number; clashAt: number }> = ({ w, inAt, outAt, pickAt, fitsAt, clashAt }) => {
  const f = useCurrentFrame()
  if (f < inAt || f > outAt + 16) return null
  const s = w / CROP.w
  const h = Math.round(CROP.h * s)
  const zoom = (s * 2880) / w
  const a = interpolate(f, [inAt, inAt + PACE.arrive], [0, 1], { ...clamp, easing: rise })
  const o = interpolate(f, [outAt, outAt + 16], [0, 1], { ...clamp, easing: fall })
  const pick = interpolate(f, [pickAt, pickAt + 12], [0, 1], { ...clamp, easing: rise })
  const rowY = (top: number) => (top - CROP.y) * s
  const rowH = ROWS[0].h * s
  return (
    <div style={{ opacity: a * (1 - o), transform: `translateY(${(1 - a) * 24}px)` }}>
      <AppWindow
        layers={[{ source: { still: 'shots/friday/files-proposals.png' } }]}
        w={w}
        h={h}
        radius={20}
        cam={[{ at: 0, cx: CROP.x + CROP.w / 2, cy: CROP.y + CROP.h / 2, zoom }]}
      >
        {pick > 0 &&
          [0, 2].map((i) => (
            <div key={i} style={{ position: 'absolute', left: 0, right: 0, top: rowY(ROWS[i].y), height: rowH, background: `rgba(24,25,52,${pick * 0.66})` }} />
          ))}
        {pick > 0 && (
          <div
            style={{
              position: 'absolute',
              left: 10,
              right: 10,
              top: rowY(ROWS[1].y) + 3,
              height: rowH - 6,
              borderRadius: 14,
              border: `2px solid rgba(255,179,71,${0.9 * pick})`,
              background: `rgba(255,179,71,${0.1 * pick})`,
              boxShadow: `0 0 ${28 * pick}px rgba(255,154,61,${0.35 * pick})`,
            }}
          />
        )}
      </AppWindow>
      <div style={{ marginTop: 40, display: 'flex', flexDirection: 'column', gap: 18 }}>
        <Finding at={fitsAt} good text="Fits the budget." size={40} stagger={5} />
        <Finding at={clashAt} good={false} text="Clashes with your trip in March." size={40} stagger={6} />
      </div>
    </div>
  )
}

const Finding: React.FC<{ at: number; good: boolean; text: string; size: number; stagger: number }> = ({ at, good, text, size, stagger }) => {
  const f = useCurrentFrame()
  const a = interpolate(f, [at - 2, at + 10], [0, 1], { ...clamp, easing: rise })
  const tint = good ? color.gold : '#ff8f7a'
  const d = size * 1.05
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: size * 0.45, minHeight: size * 1.25 }}>
      <div
        style={{
          width: d,
          height: d,
          flex: 'none',
          borderRadius: '50%',
          border: `2px solid ${tint}`,
          background: good ? 'rgba(255,179,71,0.14)' : 'rgba(255,143,122,0.12)',
          display: 'grid',
          placeItems: 'center',
          opacity: a,
        }}
      >
        <svg width={d * 0.5} height={d * 0.5} viewBox="0 0 20 20">
          {good ? (
            <path d="M4 10.5 L8.2 14.5 L16 6" fill="none" stroke={tint} strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
          ) : (
            <path d="M5.5 5.5 L14.5 14.5 M14.5 5.5 L5.5 14.5" fill="none" stroke={tint} strokeWidth="2.6" strokeLinecap="round" />
          )}
        </svg>
      </div>
      <Caption text={text} at={at} variant="sub" align="left" stagger={stagger} inDur={14} style={{ fontSize: size, whiteSpace: 'nowrap' }} />
    </div>
  )
}

// ------------------------------------------------------------- the chat on the phone

/** The part of the phone's screen that is the chat, CSS px: under the header, over the voice bar. */
const CHAT = { top: 101, bottom: 672 }

/**
 * One state of the phone's chat, from film frame `at`: `src` is its capture on
 * a given frame. It crossfades over the one before in `fade` frames. `rise` is
 * how far (CSS px) the chat's content goes up as it arrives (down if negative):
 * old and new are slid together over `move` frames, so that what both show
 * stays one thing and never prints twice. `veil` lays the bare ground over a
 * band of this state (screen px), to take something out of it or bring it in.
 */
export type ChatState = { at: number; src: (f: number) => string; fade?: number; rise?: number; move?: number; veil?: Veil }
type Veil = { top: number; bottom?: number; o: (f: number) => number }

export const PhoneChat: React.FC<{ states: ChatState[] }> = ({ states }) => {
  const f = useCurrentFrame()
  const now = states.filter((s) => f >= s.at)
  if (!now.length) return null
  const alpha = (s: ChatState) => (s.fade ? interpolate(f, [s.at, s.at + s.fade], [0, 1], { ...clamp, easing: inOut }) : 1)
  const way = (s: ChatState) => (s.rise ? interpolate(f, [s.at, s.at + s.move!], [0, 1], { ...clamp, easing: glide }) : 1)
  // the last one that hides all before it
  let base = 0
  now.forEach((s, i) => {
    if (alpha(s) >= 1) base = i
  })
  const shown = now.slice(base)
  const shot: React.CSSProperties = { position: 'absolute', left: 0, top: 0, width: 390, height: 844 }
  const region: React.CSSProperties = { position: 'absolute', left: 0, top: CHAT.top, width: 390, height: CHAT.bottom - CHAT.top, overflow: 'hidden' }
  return (
    <div style={{ position: 'absolute', inset: 0, background: '#0b0d2a' }}>
      {/* the header and the foot: in place */}
      {shown.map((s) => (
        <Img key={s.at} src={staticFile(s.src(f))} style={{ ...shot, opacity: alpha(s) }} />
      ))}
      {shown.map((s, i) => {
        const later = shown.slice(i + 1).reduce((a, n) => a + (n.rise ?? 0) * way(n), 0)
        const y = (s.rise ?? 0) * (1 - way(s)) - later
        return (
          <div key={s.at} style={{ ...region, opacity: alpha(s) }}>
            {/* behind what has slid away */}
            <Ground top={0} height={CHAT.bottom - CHAT.top} />
            <div style={{ position: 'absolute', left: 0, top: y, width: 390, height: CHAT.bottom - CHAT.top, overflow: 'hidden' }}>
              <Img src={staticFile(s.src(f))} style={{ ...shot, top: -CHAT.top }} />
              {s.veil && s.veil.o(f) > 0 && (
                <div style={{ position: 'absolute', left: 0, top: s.veil.top - CHAT.top, width: 390, height: (s.veil.bottom ?? CHAT.bottom) - s.veil.top, overflow: 'hidden', opacity: s.veil.o(f) }}>
                  <Ground top={0} height={(s.veil.bottom ?? CHAT.bottom) - s.veil.top} />
                </div>
              )}
            </div>
          </div>
        )
      })}
    </div>
  )
}

/** A band of the chat with nothing on it, screen px. */
const BARE = { src: 'shots/friday-phone/listening/0000.jpg', top: 400, bottom: 660 }

/** The chat's bare ground over `height` px from `top`: that band, stretched down only, so its shading across stays. */
const Ground: React.FC<{ top: number; height: number }> = ({ top, height }) => (
  <div style={{ position: 'absolute', left: 0, top, width: 390, height, overflow: 'hidden' }}>
    <Img
      src={staticFile(BARE.src)}
      style={{ position: 'absolute', left: 0, top: (-BARE.top * height) / (BARE.bottom - BARE.top), width: 390, height: (844 * height) / (BARE.bottom - BARE.top), maxWidth: 'none' }}
    />
  </div>
)

type Box = { x: number; y: number; w: number; h: number }

/**
 * The approval is what the film has to show: the rest of the screen dims, and a
 * soft light rests on the message, then moves down to Send. Phone-screen px.
 */
export const Spotlight: React.FC<{ card: Box; message: Box; send: Box; on: number; move: number; off: number }> = ({ card, message, send, on, move, off }) => {
  const f = useCurrentFrame()
  const a = Math.min(interpolate(f, [on, on + 16], [0, 1], { ...clamp, easing: inOut }), interpolate(f, [off - 10, off], [1, 0], clamp))
  if (a <= 0) return null
  const k = interpolate(f, [move, move + 16], [0, 1], { ...clamp, easing: glide })
  const mix = (p: number, q: number) => p + (q - p) * k
  return (
    <div style={{ position: 'absolute', inset: 0, opacity: a, pointerEvents: 'none' }}>
      <div style={{ position: 'absolute', left: card.x - 3, top: card.y - 3, width: card.w + 6, height: card.h + 6, borderRadius: 16, boxShadow: '0 0 0 1000px rgba(3,4,16,0.5)' }} />
      <div
        style={{
          position: 'absolute',
          left: mix(message.x, send.x) - 2,
          top: mix(message.y, send.y) - 2,
          width: mix(message.w, send.w) + 4,
          height: mix(message.h, send.h) + 4,
          borderRadius: mix(10, send.h / 2 + 2),
          border: '1.5px solid rgba(255,196,120,0.75)',
          boxShadow: '0 0 22px 5px rgba(255,170,80,0.32), inset 0 0 34px rgba(255,190,110,0.14)',
          background: 'rgba(255,214,160,0.05)',
        }}
      />
    </div>
  )
}

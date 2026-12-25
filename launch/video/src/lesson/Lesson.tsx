import React from 'react'
import { AbsoluteFill, Audio, interpolate, Sequence, staticFile, useCurrentFrame, type CalculateMetadataFunction } from 'remotion'
import { loadFonts } from '../fonts'
import { clamp, fall, glide, rise } from '../lib/ease'
import { face, hueOf, ink, WIN } from './look'
import { Stage } from './Stage'
import { AppSymbol } from './Symbol'
import type { Timeline } from './types'

loadFonts()

export type LessonProps = { id: string; T?: Timeline }

export const lessonMetadata: CalculateMetadataFunction<LessonProps> = async ({ props }) => {
  const T = (await (await fetch(staticFile(`lessons/${props.id}/timeline.json`))).json()) as Timeline
  return { durationInFrames: T.frames, props: { ...props, T } }
}

const Ground: React.FC<{ hue: number }> = ({ hue }) => (
  <AbsoluteFill
    style={{
      background: `radial-gradient(70% 90% at 88% -14%, ${hueOf(hue, 0.86, 0.075)} 0%, transparent 62%), radial-gradient(60% 80% at 4% 112%, ${hueOf(hue + 32, 0.9, 0.05)} 0%, transparent 60%), #efede7`,
    }}
  />
)

const Title: React.FC<{ T: Timeline; leave: number }> = ({ T, leave }) => {
  const f = useCurrentFrame()
  const up = (d: number) => interpolate(f, [d, d + 18], [0, 1], { ...clamp, easing: rise })
  const out = interpolate(f, [leave, leave + 11], [0, 1], { ...clamp, easing: fall })
  if (out === 1) return null
  const row = (d: number): React.CSSProperties => ({ opacity: up(d), transform: `translateY(${(1 - up(d)) * 26}px)` })
  return (
    <AbsoluteFill style={{ alignItems: 'center', justifyContent: 'center', fontFamily: face, color: ink.fg, opacity: 1 - out, transform: `translateY(${-out * 40}px)` }}>
      <div style={{ ...row(0), marginBottom: 34 }}>
        <AppSymbol art={T.symbol} size={148} color={hueOf(T.hue, 0.58, 0.14)} />
      </div>
      <div style={{ ...row(4), fontSize: 108, fontWeight: 640, letterSpacing: '-0.035em', lineHeight: 1.05 }}>{T.title}</div>
      <div style={{ ...row(8), fontSize: 42, fontWeight: 460, letterSpacing: '-0.012em', color: ink.muted, marginTop: 20 }}>{T.promise}</div>
    </AbsoluteFill>
  )
}

/** The line over the window: which app, and what this part is about. */
const Over: React.FC<{ T: Timeline; from: number; until: number }> = ({ T, from, until }) => {
  const f = useCurrentFrame()
  if (f < from || f > until) return null
  let i = 0
  while (i < T.chapters.length - 1 && T.chapters[i + 1].at <= f) i++
  const now = T.chapters[i]
  if (!now) return null
  const a = interpolate(f, [Math.max(from, now.at), Math.max(from, now.at) + 14], [0, 1], { ...clamp, easing: rise })
  const next = T.chapters[i + 1]
  const o = Math.min(a, interpolate(f, [until - 10, until], [1, 0], clamp), next ? interpolate(f, [next.at - 6, next.at], [1, 0], clamp) : 1)
  return (
    <div style={{ position: 'absolute', left: WIN.x + 4, top: 32, height: 44, display: 'flex', alignItems: 'center', gap: 16, fontFamily: face, color: ink.fg }}>
      <AppSymbol art={T.symbol} size={38} color={hueOf(T.hue, 0.58, 0.14)} />
      <div style={{ fontSize: 33, fontWeight: 600, letterSpacing: '-0.018em', opacity: o, transform: `translateY(${(1 - a) * 12}px)` }}>{now.title}</div>
    </div>
  )
}

const Keys: React.FC<{ T: Timeline }> = ({ T }) => {
  const f = useCurrentFrame()
  const k = [...T.keys].reverse().find((x) => f >= x.at - 3 && f < x.at + 44)
  if (!k) return null
  const inn = interpolate(f, [k.at - 3, k.at + 5], [0, 1], { ...clamp, easing: rise })
  const out = interpolate(f, [k.at + 34, k.at + 44], [1, 0], clamp)
  const down = interpolate(f, [k.at, k.at + 3, k.at + 9], [0, 1, 0], clamp)
  return (
    <div style={{ position: 'absolute', left: 0, right: 0, bottom: 92, display: 'flex', justifyContent: 'center', opacity: Math.min(inn, out), transform: `translateY(${(1 - inn) * 22}px)`, fontFamily: face }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 14, padding: '18px 24px', borderRadius: 26, background: 'rgba(31,29,26,0.90)', boxShadow: '0 22px 50px rgba(40,34,24,0.30)' }}>
        {k.keys.map((c, i) => (
          <React.Fragment key={i}>
            {i > 0 && <span style={{ color: 'rgba(255,255,255,0.55)', fontSize: 34, fontWeight: 500 }}>+</span>}
            <span style={{ minWidth: 72, height: 72, padding: '0 20px', boxSizing: 'border-box', borderRadius: 15, background: '#fffefd', color: ink.fg, fontSize: 38, fontWeight: 600, display: 'flex', alignItems: 'center', justifyContent: 'center', transform: `translateY(${down * 5}px)`, boxShadow: `0 ${6 - down * 5}px 0 #cfcac0` }}>{c}</span>
          </React.Fragment>
        ))}
        {k.label && <span style={{ color: '#fff', fontSize: 34, fontWeight: 560, letterSpacing: '-0.012em', padding: '0 10px 0 8px' }}>{k.label}</span>}
      </div>
    </div>
  )
}

const Words: React.FC<{ T: Timeline }> = ({ T }) => {
  const f = useCurrentFrame()
  const w = T.words.find((x) => f >= x.at && f < x.until + 8)
  if (!w) return null
  const inn = interpolate(f, [w.at, w.at + 12], [0, 1], { ...clamp, easing: rise })
  const out = interpolate(f, [w.until, w.until + 8], [1, 0], clamp)
  return (
    <div style={{ position: 'absolute', left: 0, right: 0, bottom: 92, display: 'flex', justifyContent: 'center', opacity: Math.min(inn, out), transform: `translateY(${(1 - inn) * 22}px)`, fontFamily: face }}>
      <div style={{ padding: '22px 36px', borderRadius: 26, background: 'rgba(31,29,26,0.90)', color: '#fff', fontSize: 38, fontWeight: 580, letterSpacing: '-0.016em', boxShadow: '0 22px 50px rgba(40,34,24,0.30)' }}>{w.text}</div>
    </div>
  )
}

const Recap: React.FC<{ T: Timeline }> = ({ T }) => {
  const f = useCurrentFrame()
  const r = T.recap
  if (!r || f < r.at) return null
  const a = interpolate(f, [r.at, r.at + 16], [0, 1], { ...clamp, easing: rise })
  const end = interpolate(f, [T.frames - 12, T.frames - 1], [1, 0], clamp)
  return (
    <AbsoluteFill style={{ fontFamily: face, color: ink.fg, opacity: Math.min(a, end), justifyContent: 'center', paddingLeft: 330, paddingRight: 200 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 20, marginBottom: 58, transform: `translateY(${(1 - a) * 20}px)` }}>
        <AppSymbol art={T.symbol} size={58} color={hueOf(T.hue, 0.58, 0.14)} />
        <div style={{ fontSize: 44, fontWeight: 600, letterSpacing: '-0.02em', color: ink.muted }}>Try it today</div>
      </div>
      {r.lines.map((l, i) => {
        const t = interpolate(f, [l.at - 4, l.at + 14], [0, 1], { ...clamp, easing: rise })
        return (
          <div key={i} style={{ display: 'flex', alignItems: 'baseline', gap: 34, marginBottom: 36, opacity: t, transform: `translateY(${(1 - t) * 24}px)` }}>
            <span style={{ width: 46, fontSize: 40, fontWeight: 600, color: hueOf(T.hue, 0.58, 0.14), fontVariantNumeric: 'tabular-nums' }}>{i + 1}</span>
            <span style={{ fontSize: 62, fontWeight: 600, letterSpacing: '-0.028em', lineHeight: 1.16 }}>{l.text}</span>
          </div>
        )
      })}
    </AbsoluteFill>
  )
}

/** What a surface stands in: a window, a phone, or a desktop to itself. */
const Frame: React.FC<{ T: Timeline; name: string }> = ({ T, name }) => {
  const s = T.surfaces[name]
  if (s.kind === 'phone') {
    const h = 936
    const w = Math.round((h * s.w) / s.h)
    return (
      <div style={{ position: 'absolute', left: (1920 - w) / 2 - 14, top: 96, width: w + 28, height: h + 28, borderRadius: 66, background: '#1b1917', boxShadow: '0 40px 90px rgba(40,34,24,0.28), 0 10px 26px rgba(40,34,24,0.16)' }}>
        <div style={{ position: 'absolute', inset: 14, borderRadius: 53, overflow: 'hidden' }}>
          <Stage T={T} name={name} w={w} h={h} />
        </div>
      </div>
    )
  }
  return (
    <div style={{ position: 'absolute', left: WIN.x, top: WIN.y, width: WIN.w, height: WIN.h, borderRadius: WIN.r, overflow: 'hidden', boxShadow: `0 44px 100px -22px rgba(40,34,24,0.34), 0 14px 34px -12px rgba(40,34,24,0.16), 0 0 0 1px ${ink.border}` }}>
      <Stage T={T} name={name} w={WIN.w} h={WIN.h} />
    </div>
  )
}

/** The music: up while the title stands, far down under the voice, and up
 *  again for its own ending, which starts 149 s into the recording and is put
 *  under the lesson's last ten seconds. */
const Bed: React.FC<{ frames: number }> = ({ frames }) => {
  const last = 300
  const turn = frames - last
  const low = 0.17
  return (
    <>
      <Sequence durationInFrames={turn + 30} layout="none">
        <Audio src={staticFile('audio/music/lesson.wav')} volume={(n) => interpolate(n, [0, 10, 40, 80], [0, 0.6, 0.6, low], clamp) * interpolate(n, [turn, turn + 30], [1, 0], clamp)} />
      </Sequence>
      <Sequence from={turn} layout="none">
        <Audio src={staticFile('audio/music/lesson.wav')} startFrom={149 * 30} volume={(n) => interpolate(n, [0, 30, last - 70, last - 45, last - 1], [0, low, low, 0.5, 0], clamp)} />
      </Sequence>
    </>
  )
}

export const Lesson: React.FC<LessonProps> = ({ T }) => {
  const f = useCurrentFrame()
  if (!T) return null
  const enter = T.switches[0]?.at ?? 46
  const leave = T.recap ? T.recap.at - 8 : T.frames - 14
  let i = 0
  while (i < T.switches.length - 1 && T.switches[i + 1].at <= f) i++
  const now = T.switches[i]
  const was = T.switches[i - 1]
  const x = now ? interpolate(f, [now.at, now.at + (i === 0 ? 24 : 12)], [0, 1], { ...clamp, easing: i === 0 ? rise : glide }) : 0
  const gone = interpolate(f, [leave, leave + 14], [0, 1], { ...clamp, easing: fall })
  return (
    <AbsoluteFill style={{ backgroundColor: '#efede7' }}>
      <Ground hue={T.hue} />
      <Title T={T} leave={enter - 11} />
      {now && f >= enter && gone < 1 && (
        <AbsoluteFill style={{ opacity: 1 - gone, transform: `translateY(${-gone * 46}px) scale(${1 - gone * 0.02})` }}>
          {was && x < 1 && (
            <AbsoluteFill style={{ opacity: 1 - x }}>
              <Frame T={T} name={was.surface} />
            </AbsoluteFill>
          )}
          <AbsoluteFill style={{ opacity: x, transform: i === 0 ? `translateY(${(1 - x) * 130}px)` : `scale(${0.985 + x * 0.015})` }}>
            <Frame T={T} name={now.surface} />
          </AbsoluteFill>
        </AbsoluteFill>
      )}
      <Over T={T} from={enter + 10} until={leave + 8} />
      <Keys T={T} />
      <Words T={T} />
      <Recap T={T} />
      {T.vo.map((v, n) => (
        <Sequence key={`v${n}`} from={v.at} durationInFrames={v.frames} layout="none">
          <Audio src={staticFile(v.src)} />
        </Sequence>
      ))}
      {T.sfx.map((s, n) => (
        <Sequence key={`s${n}`} from={s.at} durationInFrames={s.frames ?? 20} layout="none">
          <Audio src={staticFile(`audio/sfx/${s.src}.wav`)} volume={s.vol} loop={!!s.frames} />
        </Sequence>
      ))}
      <Bed frames={T.frames} />
    </AbsoluteFill>
  )
}

import React from 'react'
import { AbsoluteFill, Audio, interpolate, staticFile, useVideoConfig } from 'remotion'
import { linearTiming, TransitionSeries } from '@remotion/transitions'
import type { TransitionPresentation } from '@remotion/transitions'
import { fade } from '@remotion/transitions/fade'
import { Backdrop } from './components/Backdrop'
import { SceneVo } from './components/SceneVo'
import { Subtitles, type Cue } from './components/Subtitles'
import { loadFonts } from './fonts'
import { LayoutProvider } from './lib/layout'
import { through } from './lib/through'
import { SCENES } from './scenes/registry'
import { absoluteVo, starts, total, XFADE, type SceneSpec } from './timeline'
import manifest from '../public/audio/manifest.json'
import p01Words from '../public/audio/vo/p01_podcast.json'

const WORDS = { p01_podcast: p01Words }

loadFonts()

const WHO: Record<string, string> = { j: 'Jatayu', s: 'Sam', p: 'Lantern' }

/** Subtitle cues from the voice lines (social cut; also exported as VTT). */
export function cuesFor(specs: SceneSpec[], fps: number): Cue[] {
  return absoluteVo(specs).map((c) => {
    const v = (manifest.vo as Record<string, { text: string }>)[c.id]
    let text = v.text.replace(/--/g, '—')
    // A trimmed clip shows only the words that start inside the trim.
    if (c.trim) {
      const words = (WORDS as Record<string, { words: { word: string; start: number }[] }>)[c.id]?.words ?? []
      const kept = words.filter((w) => w.start * fps < c.trim! - 2).map((w) => w.word)
      if (kept.length) text = kept.join(' ').replace(/[—-]+$/, '') + '—'
    }
    return { start: c.start / fps, end: c.end / fps, text, who: WHO[c.id[0]], over: c.over }
  })
}

/**
 * When the music gives way: under each voice line, and while the phone rings on
 * Friday. What is less than two seconds apart is one span, so that the music
 * does not come up for a breath between a question and its answer.
 */
function quiet(specs: SceneSpec[]) {
  const st = starts(specs)
  const spans = absoluteVo(specs).map((c) => ({ start: c.start, end: c.end }))
  for (const s of specs) {
    const m = s.marks
    if (s.id === 'friday' && m && m.accept > 0) spans.push({ start: st.friday + Math.max(0, m.walk) + 20, end: st.friday + m.accept })
  }
  spans.sort((a, b) => a.start - b.start)
  const out: { start: number; end: number }[] = []
  for (const s of spans) {
    const last = out[out.length - 1]
    if (last && s.start - last.end < 80) last.end = Math.max(last.end, s.end)
    else out.push({ ...s })
  }
  return out
}

/** Music level: full in the gaps, ducked under every voice line (with soft ramps). */
function duck(f: number, spans: { start: number; end: number }[], base: number, under: number) {
  let v = base
  for (const c of spans) {
    const a = interpolate(f, [c.start - 14, c.start], [0, 1], { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' })
    const b = interpolate(f, [c.end, c.end + 36], [1, 0], { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' })
    const k = Math.min(a, b)
    v = Math.min(v, base - (base - under) * k)
  }
  return v
}

// Scene-level music shape (the generated score doesn't dip on its own where
// the film wants quiet): multiplier per scene, ramped over 24 frames -- and out
// of the scene at home over twice that, so that the close rises instead of
// jumping.
const SHAPE: Partial<Record<string, number>> = { home: 0.75 }
function shape(f: number, specs: SceneSpec[]) {
  const st = starts(specs)
  let g = 1
  for (const s of specs) {
    const k = SHAPE[s.id]
    if (k === undefined) continue
    const a = st[s.id]
    const b = a + s.duration
    const t = Math.min(
      interpolate(f, [a - 12, a + 12], [0, 1], { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' }),
      interpolate(f, [b - 12, b + (s.id === 'home' ? 36 : 12)], [1, 0], { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' }),
    )
    g *= 1 - (1 - k) * t
  }
  return g
}

export const Cut: React.FC<{ specs: SceneSpec[]; tall: boolean; music?: string; subtitles?: boolean }> = ({ specs, tall, music, subtitles }) => {
  const { width, height, fps, durationInFrames } = useVideoConfig()
  const cut = tall ? 'social' : 'film'
  const spans = React.useMemo(() => quiet(specs), [specs])
  return (
    <LayoutProvider value={{ tall, W: width, H: height, cut }}>
      <AbsoluteFill style={{ backgroundColor: '#05061a' }}>
        <Backdrop />
        <TransitionSeries>
          {specs.map((s, i) => {
            const C = SCENES[s.id]
            return (
              <React.Fragment key={s.id}>
                {i > 0 && <TransitionSeries.Transition presentation={(s.id === 'home' ? fade() : through()) as TransitionPresentation<Record<string, unknown>>} timing={linearTiming({ durationInFrames: XFADE })} />}
                <TransitionSeries.Sequence durationInFrames={s.duration} name={s.id}>
                  <C spec={s} />
                  <SceneVo spec={s} />
                </TransitionSeries.Sequence>
              </React.Fragment>
            )
          })}
        </TransitionSeries>
        {music && (
          <Audio
            src={staticFile(music)}
            volume={(f) => {
              // The score ends by itself: its last chord lands with the logo and
              // dies away to the last frame (scripts/music-fit.mjs). This is only
              // so that a score laid to another length is not cut off.
              const fadeOut = interpolate(f, [durationInFrames - 8, durationInFrames - 1], [1, 0], { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' })
              return duck(f, spans, 0.9, 0.32) * shape(f, specs) * fadeOut
            }}
          />
        )}
        {subtitles && <Subtitles cues={cuesFor(specs, fps)} bottom={tall ? 300 : 70} top={238} size={tall ? 46 : 40} width={tall ? 940 : 1400} />}
      </AbsoluteFill>
    </LayoutProvider>
  )
}

export const filmLength = (specs: SceneSpec[]) => total(specs)

import React from 'react'
import { AbsoluteFill, interpolate, useCurrentFrame } from 'remotion'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import type { CamKey } from '../lib/camera'
import { clamp, glide, inOut, prog } from '../lib/ease'
import home from '../../public/shots/open/home-listen.json'
import { Sfx } from './Open-parts'
import { IntroCard } from './Open-intro'
import type { SceneProps } from './registry'

// 1. Open. Near-black dawn: "Introducing" -- the gold wing and "Jatayu" -- "A
// private assistant for everything you do." The card forms in calm steps,
// is held whole (about 2 s), then dissolves slowly into Home as the ground
// warms: the window rises in and is first seen whole -- an app's home
// screen, the brief painted across the top of it and being read aloud (Listen
// pressed: "Stop" on the card, the app bar's player on "Morning brief") -- and
// then, once, the camera settles on the brief and rests there.

const SHOT = { ...home, src: 'shots/open/home-listen.png' }
/**
 * The camera at rest: the brief's card with a little of the page round it. Any
 * closer cuts the day's line at the foot of the card; here the top edge clears
 * the page's heading and the foot clears the sleep card's last line.
 */
const REST = { zoom: 1.17, top: 198 }

const rest = (zoom: number) => {
  const card = SHOT.rects.briefCard
  return { cx: card.x + card.w / 2, cy: REST.top + (SHOT.width / REST.zoom) * (975 / 1560) * 0.5, zoom }
}

export const Open: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const D = spec.duration
  const m = spec.marks ?? {}
  const introIn = m.introIn ?? 8
  const introOut = m.introOut ?? 128
  const homeIn = m.homeIn ?? introOut - 8
  const voAt = spec.vo[0]?.at ?? homeIn + 30

  // The intro dissolves (>= 0.8 s) as the window rises in under it.
  const outAt = introOut - 2
  const outDur = 32
  const riseDur = 44
  // The window is seen whole for a second once it has settled; the one move to
  // the brief starts on "Your morning's clear..." (1.43 s into the line).
  const settled = homeIn + riseDur
  const pushAt = Math.max(settled + 30, voAt + 43)
  const pushEnd = pushAt + 62

  // The dawn: from black to a near-black ground under the intro, then warm as
  // Home arrives.
  const black = 1 - prog(f, 0, introIn + 16, inOut)
  const dawn = prog(f, outAt - 10, 70, inOut)
  const tone = 0.08 + 0.92 * dawn
  const glow = 0.3 + 0.7 * dawn

  // The window rising in.
  const inT = prog(f, homeIn, riseDur, glide)
  // (its light lags the motion a little, so the intro's words have mostly
  // gone before the screen behind them is clear)
  const inO = prog(f, homeIn + 6, riseDur - 2, inOut)
  const cam: CamKey[] = [
    { at: homeIn, full: true },
    { at: pushAt, full: true },
    { at: pushEnd, ...rest(REST.zoom) },
    { at: D, ...rest(REST.zoom * 1.012), ease: (t) => t },
  ]

  // seen whole, the window still breathes (the camera stays wide: any zoom
  // would crop the sidebar)
  const breathe = 0.012 * prog(f, settled - 10, pushAt - settled + 10, inOut)
  const scale = 0.94 + 0.06 * inT + breathe
  const lift = (1 - inT) * 70
  const blur = (1 - inT) * 12

  return (
    <Backdrop tone={tone} glow={glow}>
      <AbsoluteFill>
        {inO > 0.001 && (
          <div
            style={{
              position: 'absolute',
              left: 180,
              top: 52,
              transform: `translateY(${lift}px) scale(${scale})`,
              opacity: inO,
              filter: blur > 0.05 ? `blur(${blur}px)` : undefined,
            }}
          >
            <AppWindow layers={[{ source: { still: SHOT.src } }]} imgW={SHOT.width} imgH={SHOT.height} w={1560} h={975} cam={cam} />
          </div>
        )}

        <IntroCard introIn={introIn} outAt={outAt} outDur={outDur} tall={false} />

        {/* the first frame is true black */}
        <AbsoluteFill style={{ backgroundColor: '#000', opacity: black }} />
        {/* a breath of vignette while the window is near */}
        <AbsoluteFill
          style={{
            background: 'radial-gradient(120% 100% at 50% 50%, transparent 60%, rgba(0,0,0,0.35) 100%)',
            opacity: interpolate(f, [homeIn, D], [0.6, 1], clamp),
          }}
        />
      </AbsoluteFill>
      <Sfx name="whoosh_soft" at={outAt} volume={0.28} />
      <Sfx name="whoosh_soft" at={pushAt + 2} volume={0.17} />
    </Backdrop>
  )
}

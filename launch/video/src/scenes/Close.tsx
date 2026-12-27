import React from 'react'
import { AbsoluteFill, interpolate, useCurrentFrame } from 'remotion'
import { CAPTIONS } from '../captions'
import { Backdrop } from '../components/Backdrop'
import { AppIcon } from '../components/Mark'
import { clamp, glide, inOut, prog, rise } from '../lib/ease'
import { useLayout } from '../lib/layout'
import { color, font } from '../theme'
import { arrive, Hairline, Pillar, PILLARS, Platforms } from './Close-card'
import { Bloom, RevealLines } from './Open-parts'
import type { SceneProps } from './registry'

// 13. Close. The headline, its second line in the site's gold, held long enough
// to be read; then the end card, built in calm stages: the app icon and
// "Jatayu", on the music's last chord; three pillars side by side (stacked in
// the tall cut), each with a line icon that draws itself and a sublabel that
// keeps it literally true; the platforms as icons (the phone apps marked
// "Soon": not released yet); and the link. The finished card is held while the
// chord dies away, and is the film's last frame: a player on a page stops on
// the address, not on black.

/** The last words said on screen: the white line, then the gold one. */
const HEADLINE = [CAPTIONS.close1, CAPTIONS.close2] as const
export const Close: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const { tall } = useLayout()
  const D = spec.duration
  const tagIn = spec.marks?.tagIn ?? 16
  const cardIn = spec.marks?.cardIn ?? 140
  // the social cut builds the card a little quicker
  const pace = tall ? 0.88 : 1
  const at = (x: number) => cardIn + x * pace

  // the headline is gone before the icon arrives
  const tagOut = cardIn
  const push = 1 + 0.035 * prog(f, tagIn, tagOut - tagIn, (t) => t)

  // the end card
  const t = f - cardIn
  const iconIn = prog(f, at(0), 34 * pace, rise)
  const wordIn = prog(f, at(8), 32 * pace, rise)
  const wordWipe = interpolate(f, [at(8), at(8) + 34 * pace], [-12, 120], { ...clamp, easing: glide })
  const track = interpolate(f, [at(8), at(8) + 52 * pace], [0.05, -0.015], { ...clamp, easing: rise })
  const cardBreathe = 1 + 0.015 * prog(f, cardIn, D - cardIn, (x) => x)

  const headline: React.CSSProperties = {
    fontFamily: font.display,
    fontSize: tall ? 92 : 104,
    fontWeight: 700,
    letterSpacing: '-0.038em',
    lineHeight: 1.05,
    color: color.text,
    textAlign: 'center',
  }

  const L = tall
    ? {
        cx: 540,
        tagY: 900,
        icon: 190,
        iconY: 380,
        word: 124,
        wordY: 506,
        pillarsY: 730,
        pillarIcon: 60,
        pillarTitle: 46,
        pillarSub: 31,
        rowH: 164,
        colW: 880,
        platY: 1300,
        platIcon: 58,
        platLabel: 33,
        platGap: 14,
        linkY: 1534,
        link: 56,
      }
    : {
        cx: 960,
        tagY: 540,
        icon: 120,
        iconY: 222,
        word: 110,
        wordY: 0,
        pillarsY: 374,
        pillarIcon: 54,
        pillarTitle: 38,
        pillarSub: 27,
        rowH: 0,
        colW: 540,
        platY: 666,
        platIcon: 46,
        platLabel: 27,
        platGap: 20,
        linkY: 880,
        link: 46,
      }

  const iconStyle: React.CSSProperties = {
    opacity: iconIn,
    transform: `translateY(${(1 - iconIn) * 22}px) scale(${0.92 + 0.08 * iconIn})`,
    filter: iconIn < 1 ? `blur(${(1 - iconIn) * 10}px)` : undefined,
    flex: 'none',
  }
  const wordStyle: React.CSSProperties = {
    fontFamily: font.word,
    fontWeight: 650,
    fontSize: L.word,
    lineHeight: 1,
    letterSpacing: `${track}em`,
    color: color.text,
    paddingRight: '0.05em',
    opacity: wordIn,
    transform: `translateY(${(1 - wordIn) * 0.14}em)`,
    filter: wordIn < 1 ? `blur(${(1 - wordIn) * 9}px)` : undefined,
    WebkitMaskImage: `linear-gradient(90deg, #000 ${wordWipe - 20}%, transparent ${wordWipe + 12}%)`,
    maskImage: `linear-gradient(90deg, #000 ${wordWipe - 20}%, transparent ${wordWipe + 12}%)`,
  }
  const band = (top: number): React.CSSProperties => ({ position: 'absolute', left: 0, right: 0, top, display: 'flex', justifyContent: 'center' })

  return (
    <Backdrop glow={1.1}>
      <AbsoluteFill>
        {/* the headline */}
        <AbsoluteFill style={{ justifyContent: 'center', alignItems: 'center', top: L.tagY - (tall ? 960 : 540), transform: `scale(${push})` }}>
          <RevealLines
            lines={HEADLINE.map((text) => ({ text, gold: text === HEADLINE[1] }))}
            at={tagIn}
            until={tagOut}
            stagger={4}
            inDur={28}
            outDur={20}
            style={headline}
          />
        </AbsoluteFill>

        {/* the end card */}
        {t > -1 && (
          <AbsoluteFill style={{ transform: `scale(${cardBreathe})` }}>
            <Bloom x={L.cx} y={L.iconY} size={tall ? 900 : 760} strength={0.36 * iconIn} />

            {/* icon + wordmark: side by side in the film, stacked in the tall cut */}
            {tall ? (
              <>
                <div style={{ ...band(L.iconY - L.icon / 2) }}>
                  <div style={iconStyle}>
                    <AppIcon size={L.icon} />
                  </div>
                </div>
                <div style={{ ...band(L.wordY) }}>
                  <div style={wordStyle}>Jatayu</div>
                </div>
              </>
            ) : (
              <div style={{ ...band(L.iconY - L.icon / 2), alignItems: 'center', height: L.icon, gap: 30 }}>
                <div style={iconStyle}>
                  <AppIcon size={L.icon} />
                </div>
                <div style={{ ...wordStyle, marginTop: L.word * 0.02 }}>Jatayu</div>
              </div>
            )}

            {/* the three pillars */}
            {tall ? (
              <div style={{ position: 'absolute', left: L.cx - L.colW / 2, width: L.colW, top: L.pillarsY, display: 'flex', flexDirection: 'column' }}>
                {PILLARS.map((p, i) => (
                  <React.Fragment key={p.title}>
                    {i > 0 && <Hairline at={at(30 + 10 * (i - 1))} dur={32 * pace} vertical={false} length={L.colW} />}
                    <div style={{ height: L.rowH, display: 'flex', alignItems: 'center', paddingLeft: 24 }}>
                      <Pillar p={p} at={at(24 + 10 * i)} pace={pace} icon={L.pillarIcon} title={L.pillarTitle} sub={L.pillarSub} row />
                    </div>
                  </React.Fragment>
                ))}
              </div>
            ) : (
              <div style={{ ...band(L.pillarsY), alignItems: 'flex-start' }}>
                {PILLARS.map((p, i) => (
                  <React.Fragment key={p.title}>
                    {i > 0 && (
                      <div style={{ alignSelf: 'center' }}>
                        <Hairline at={at(30 + 10 * (i - 1))} dur={32 * pace} vertical length={150} />
                      </div>
                    )}
                    <Pillar p={p} at={at(24 + 10 * i)} pace={pace} icon={L.pillarIcon} title={L.pillarTitle} sub={L.pillarSub} width={L.colW} />
                  </React.Fragment>
                ))}
              </div>
            )}

            {/* where it runs */}
            <div style={band(L.platY)}>
              <Platforms at={at(46)} pace={pace} icon={L.platIcon} label={L.platLabel} gap={L.platGap} />
            </div>

            {/* the link */}
            <div
              style={{
                ...band(L.linkY),
                ...arrive(f, at(62), 28 * pace),
                fontFamily: font.sans,
                fontSize: L.link,
                fontWeight: 600,
                letterSpacing: '-0.004em',
                color: color.gold,
              }}
            >
              getjatayu.app
            </div>
          </AbsoluteFill>
        )}

      </AbsoluteFill>
    </Backdrop>
  )
}

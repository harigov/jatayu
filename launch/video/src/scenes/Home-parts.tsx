// What the scene `home` draws besides captures: the browser's window, the small
// computer on its shelf, the gold lines, and a screen that is off or locked.
import React from 'react'
import { Img, staticFile } from 'remotion'
import { color, font } from '../theme'

/** A browser window, no maker's: an address bar over a 1280x800 page. */
export const BROWSER = { w: 1280, h: 864, bar: 64 }
export const BrowserFrame: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <div style={{ width: BROWSER.w, height: BROWSER.h, borderRadius: 22, overflow: 'hidden', background: '#262838', boxShadow: '0 60px 120px rgba(0,0,0,0.6), 0 0 0 3px rgba(255,255,255,0.14)' }}>
    <div style={{ height: BROWSER.bar, display: 'flex', alignItems: 'center', gap: 12, padding: '0 22px' }}>
      {[0, 1, 2].map((i) => (
        <span key={i} style={{ width: 17, height: 17, borderRadius: 9, background: '#5a5d72' }} />
      ))}
      <div style={{ marginLeft: 60, width: 760, height: 44, borderRadius: 22, background: '#14151f', color: '#b9bbcc', fontFamily: font.sans, fontSize: 25, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
        studio.example.ts.net
      </div>
    </div>
    <div style={{ position: 'relative', width: 1280, height: 800 }}>{children}</div>
  </div>
)

/**
 * A screen's content in its own CSS px: the chat, the lock screen fading over
 * it (`locked` 0..1), and the dark of a screen not yet woken (`off` 0..1).
 */
export const Screen: React.FC<{ w: number; h: number; chat: string; lock?: string; locked: number; off: number }> = ({ w, h, chat, lock, locked, off }) => {
  const img: React.CSSProperties = { position: 'absolute', left: 0, top: 0, width: w, height: h }
  return (
    <div style={{ position: 'absolute', left: 0, top: 0, width: w, height: h }}>
      {locked < 1 && <Img src={staticFile(chat)} style={img} />}
      {lock && locked > 0 && <Img src={staticFile(lock)} style={{ ...img, opacity: locked }} />}
      {off > 0 && <div style={{ ...img, background: '#04040b', opacity: off }} />}
    </div>
  )
}

/** The small computer: a plain dark box with one warm light, on a shelf. Centred on (0, 0). */
export const BOX = { w: 276, h: 108 }
export const HomeBox: React.FC<{ glow: number }> = ({ glow }) => (
  <div style={{ position: 'absolute', left: 0, top: 0 }}>
    {/* the light it throws */}
    <div style={{ position: 'absolute', left: -340, top: -220, width: 680, height: 440, background: `radial-gradient(50% 50% at 50% 50%, rgba(255,160,70,${0.14 + 0.2 * glow}), transparent 72%)` }} />
    {/* shelf */}
    <div style={{ position: 'absolute', left: -310, top: BOX.h / 2, width: 620, height: 18, borderRadius: 5, background: 'linear-gradient(180deg, #6a5647 0%, #3b2f29 45%, #1b1614 100%)', boxShadow: '0 30px 46px rgba(0,0,0,0.6)' }} />
    <div style={{ position: 'absolute', left: -BOX.w / 2 - 14, top: BOX.h / 2 - 6, width: BOX.w + 28, height: 14, borderRadius: '50%', background: 'rgba(0,0,0,0.55)', filter: 'blur(5px)' }} />
    {/* box: a lid seen a little from above, and its front */}
    <div style={{ position: 'absolute', left: -BOX.w / 2, top: -BOX.h / 2, width: BOX.w, height: BOX.h, borderRadius: 24, background: 'linear-gradient(180deg, #5c5f78 0%, #43465c 30%, #20212e 36%, #11121a 100%)', boxShadow: 'inset 0 1.5px 0 rgba(255,255,255,0.3), 0 0 0 1px rgba(255,255,255,0.1)' }}>
      <div style={{ position: 'absolute', left: BOX.w - 52, top: 72, width: 10, height: 10, borderRadius: 5, background: '#ffd08a', boxShadow: `0 0 ${10 + 8 * glow}px 3px rgba(255,150,50,0.95), 0 0 ${34 + 26 * glow}px ${10 + 6 * glow}px rgba(255,140,40,0.45)` }} />
      <div style={{ position: 'absolute', left: 32, top: 76, width: 52, height: 3, borderRadius: 2, background: 'rgba(255,255,255,0.12)' }} />
    </div>
  </div>
)

export type Pt = [number, number]
export type Curve = [Pt, Pt, Pt, Pt]

/** A thin, soft gold line along a cubic, drawn as far as `p`. */
export const GoldLine: React.FC<{ curve: Curve; p: number; dim: number }> = ({ curve: [a, b, c, d], p, dim }) => {
  if (p <= 0) return null
  const path = `M${a} C${b} ${c} ${d}`
  const dash = { pathLength: 1, strokeDasharray: '1 1', strokeDashoffset: 1 - p, fill: 'none', strokeLinecap: 'round' as const }
  return (
    <g opacity={1 - dim * 0.84}>
      <path d={path} {...dash} stroke={color.glow} strokeWidth={10} opacity={0.3} style={{ filter: 'blur(6px)' }} />
      <path d={path} {...dash} stroke={color.gold} strokeWidth={2.4} />
    </g>
  )
}

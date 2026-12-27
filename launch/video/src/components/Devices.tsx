// The other things the app stands in, besides the desktop window (AppWindow)
// and the phone (Phone.tsx): a tablet, a laptop, and the line that says an app
// is still to come. Drawn plain and in no maker's likeness; what is on their
// screens is always a capture.
import React from 'react'
import { interpolate, useCurrentFrame } from 'remotion'
import { CAPTIONS } from '../captions'
import { clamp, fall, rise } from '../lib/ease'
import { color, font } from '../theme'

/** A tablet on its side: 1194x834 CSS px of screen, 16 px of bezel round it, at scale 1. */
export const TABLET = { w: 1226, h: 866, screenW: 1194, screenH: 834, bezel: 16 }

const METAL = 'linear-gradient(160deg, #3a3d4f 0%, #15161d 40%, #0c0d12 100%)'
const shell = (s: number): React.CSSProperties => ({
  background: METAL,
  boxShadow: `0 ${60 * s}px ${120 * s}px rgba(0,0,0,0.6), 0 0 0 ${1.5 * s}px rgba(255,255,255,0.12), inset 0 0 0 ${2 * s}px rgba(255,255,255,0.06)`,
})

/**
 * A tablet held on its side. Its children are laid out in 1194x834 (CSS px of
 * its own screen) and scaled with it, as PhoneFrame's are in 390x844.
 */
export const TabletFrame: React.FC<{ scale?: number; children: React.ReactNode; style?: React.CSSProperties }> = ({ scale = 1, children, style }) => (
  <div style={{ width: TABLET.w * scale, height: TABLET.h * scale, borderRadius: 40 * scale, padding: TABLET.bezel * scale, boxSizing: 'border-box', ...shell(scale), ...style }}>
    <div style={{ position: 'relative', width: TABLET.screenW * scale, height: TABLET.screenH * scale, borderRadius: 25 * scale, overflow: 'hidden', background: '#000' }}>
      <div style={{ position: 'absolute', left: 0, top: 0, width: TABLET.screenW, height: TABLET.screenH, transform: `scale(${scale})`, transformOrigin: '0 0' }}>{children}</div>
    </div>
  </div>
)

/** A laptop, open, seen from the front: 1440x900 CSS px of screen and the edge it stands on. */
export const LAPTOP = { w: 1660, h: 1010, screenW: 1440, screenH: 900 }
export const LaptopFrame: React.FC<{ scale?: number; children: React.ReactNode; style?: React.CSSProperties }> = ({ scale = 1, children, style }) => (
  <div style={{ position: 'relative', width: LAPTOP.w * scale, height: LAPTOP.h * scale, ...style }}>
    <div style={{ position: 'absolute', left: (LAPTOP.w - 1476) * 0.5 * scale, top: 0, width: 1476 * scale, height: 944 * scale, borderRadius: `${34 * scale}px ${34 * scale}px ${10 * scale}px ${10 * scale}px`, padding: 18 * scale, boxSizing: 'border-box', ...shell(scale) }}>
      <div style={{ position: 'relative', width: LAPTOP.screenW * scale, height: LAPTOP.screenH * scale, borderRadius: 18 * scale, overflow: 'hidden', background: '#000' }}>
        <div style={{ position: 'absolute', left: 0, top: 0, width: LAPTOP.screenW, height: LAPTOP.screenH, transform: `scale(${scale})`, transformOrigin: '0 0' }}>{children}</div>
      </div>
    </div>
    <div style={{ position: 'absolute', left: 0, top: 940 * scale, width: LAPTOP.w * scale, height: 34 * scale, borderRadius: `${6 * scale}px ${6 * scale}px ${26 * scale}px ${26 * scale}px`, background: 'linear-gradient(180deg, #4a4d61 0%, #23252f 30%, #101118 100%)', boxShadow: `0 ${40 * scale}px ${70 * scale}px rgba(0,0,0,0.55)` }}>
      <div style={{ position: 'absolute', left: '43%', top: 0, width: '14%', height: 11 * scale, borderRadius: `0 0 ${9 * scale}px ${9 * scale}px`, background: '#0b0c11' }} />
    </div>
  </div>
)

/**
 * "Phone app coming soon", "iPad app coming soon": beside the device for as
 * long as it is on screen, in one size and one type wherever it stands. Quiet,
 * but read: never under 30 px in the film.
 */
export const Soon: React.FC<{ what: 'phone' | 'tablet'; at?: number; until?: number; size?: number; style?: React.CSSProperties }> = ({ what, at = 10, until = Infinity, size = 30, style }) => {
  const f = useCurrentFrame()
  if (f < at || f > until) return null
  const a = interpolate(f, [at, at + 22], [0, 1], { ...clamp, easing: rise })
  const b = until === Infinity ? 1 : interpolate(f, [until - 16, until], [1, 0], { ...clamp, easing: fall })
  return (
    <div style={{ fontFamily: font.sans, fontSize: size, fontWeight: 540, letterSpacing: '-0.012em', lineHeight: 1.1, whiteSpace: 'nowrap', color: color.text, opacity: Math.min(a, b) * 0.74, ...style }}>
      {what === 'phone' ? CAPTIONS.soonPhone : CAPTIONS.soonTablet}
    </div>
  )
}

import React from 'react'
import { Img, interpolate, staticFile, useCurrentFrame } from 'remotion'
import { camAt, camTransform, mapPoint, type CamKey } from '../lib/camera'
import { clamp, glide, rise } from '../lib/ease'
import { ink } from './look'
import type { CursorKey, Timeline } from './types'

/** Pointer at a frame: it glides from key to key, and is out of sight before
 *  its first and after a `hide`. */
function pointerAt(f: number, keys: CursorKey[]) {
  if (!keys.length || f < keys[0].at) return null
  let i = 0
  while (i < keys.length - 1 && keys[i + 1].at <= f) i++
  const a = keys[i]
  const b = keys[i + 1]
  let x = a.x
  let y = a.y
  let o = 1
  if (a.hide) {
    o = interpolate(f, [a.at, a.at + 8], [1, 0], clamp)
    if (o === 0) return null
  } else if (b && !b.show) {
    const t = b.line ? (f - a.at) / Math.max(1, b.at - a.at) : interpolate(f, [a.at, b.at], [0, 1], { ...clamp, easing: glide })
    x += (b.x - a.x) * t
    y += (b.y - a.y) * t
  }
  if (a.show) o = interpolate(f, [a.at, a.at + 7], [0, 1], clamp)
  let press = a.down && b?.down ? 1 : 0
  let ring = 0
  for (const k of keys) {
    if (!k.click) continue
    const d = f - k.at
    if (d >= -3 && d <= 5) press = Math.max(press, 1 - Math.abs(d) / 5)
    if (d >= 0 && d <= 16) ring = d / 16
  }
  return { x, y, o, press, ring }
}

/** One surface: its pictures, camera, marks and pointer, in a w x h box. */
export const Stage: React.FC<{ T: Timeline; name: string; w: number; h: number }> = ({ T, name, w, h }) => {
  const f = useCurrentFrame()
  const s = T.surfaces[name]
  const layers = T.layers.filter((l) => l.surface === name)
  // Before its first picture a surface shows that picture: the window rises
  // with it already there.
  let i = 0
  while (i < layers.length - 1 && layers[i + 1].at <= f) i++
  const now = layers[i]
  const before = layers[i - 1]
  const keys: CamKey[] = (T.cams[name] ?? []).map((k) => (k.rect ? { at: k.at, rect: k.rect, pad: k.pad, maxZoom: k.max } : { at: k.at, full: true as const }))
  const c = camAt(f, keys, s.w, s.h, w, h)
  const t = camTransform(c, s.w, w, h)
  const pic = (l: (typeof layers)[number], opacity: number) => {
    let src = l.src
    if (l.dir) {
      const n = Math.max(0, Math.min(l.frames! - 1, Math.floor(((f - l.at) / T.fps) * l.fps!)))
      src = `${l.dir}/${String(n).padStart(4, '0')}.jpg`
    }
    return (
      <Img
        key={`${l.at}-${l.src ?? l.dir}`}
        src={staticFile(`lessons/${T.id}/${src}`)}
        style={{ position: 'absolute', left: 0, top: 0, width: s.w, height: s.h, transform: t.transform, transformOrigin: '0 0', opacity, maxWidth: 'none' }}
      />
    )
  }
  const k = now ? interpolate(f, [now.at, now.at + Math.max(1, now.fade)], [0, 1], clamp) : 1
  const p = pointerAt(f, T.cursors[name] ?? [])
  const at = p && mapPoint(p, c, s.w, w, h)
  // A finger on a phone, whether the phone is the frame or lies on a desk.
  const finger = s.kind === 'phone' || s.touch
  const size = finger ? 0 : 40
  return (
    <div style={{ position: 'absolute', inset: 0, overflow: 'hidden', background: ink.paper }}>
      {before && k < 1 && pic(before, 1)}
      {now && pic(now, before ? k : 1)}
      {T.marks
        .filter((m) => m.surface === name && f >= m.at && f <= m.until + 8)
        .map((m, n) => {
          const a = mapPoint({ x: m.rect.x, y: m.rect.y }, c, s.w, w, h)
          const b = mapPoint({ x: m.rect.x + m.rect.w, y: m.rect.y + m.rect.h }, c, s.w, w, h)
          const inn = interpolate(f, [m.at, m.at + 11], [0, 1], { ...clamp, easing: rise })
          const out = interpolate(f, [m.until, m.until + 8], [1, 0], clamp)
          const pad = m.pad + (1 - inn) * 16
          return (
            <div key={n} style={{ position: 'absolute', left: a.x - pad, top: a.y - pad, width: b.x - a.x + pad * 2, height: b.y - a.y + pad * 2, borderRadius: 14, border: `3.5px solid ${ink.gold}`, boxShadow: `0 0 0 5px rgba(229,165,44,0.20), 0 6px 24px rgba(180,123,10,0.18)`, opacity: Math.min(inn, out) }} />
          )
        })}
      {p && at && finger && (
        <div style={{ position: 'absolute', left: at.x - 34, top: at.y - 34, width: 68, height: 68, borderRadius: 34, background: 'rgba(31,29,26,0.22)', border: '2px solid rgba(255,255,255,0.75)', opacity: p.o, transform: `scale(${1 - p.press * 0.22})` }} />
      )}
      {p && at && size > 0 && (
        <div style={{ position: 'absolute', left: at.x, top: at.y, opacity: p.o }}>
          {p.ring > 0 && p.ring < 1 && (
            <div style={{ position: 'absolute', left: -36, top: -36, width: 72, height: 72, borderRadius: 36, border: `4px solid rgba(229,165,44,${0.9 * (1 - p.ring)})`, transform: `scale(${0.35 + p.ring * 0.85})` }} />
          )}
          <svg width={size * (1 - p.press * 0.12)} height={size * (1 - p.press * 0.12)} viewBox="0 0 28 28" style={{ position: 'absolute', left: -7, top: -4, filter: 'drop-shadow(0 3px 5px rgba(40,34,24,0.35))' }}>
            <path d="M6 3 L6 23 L11 18.5 L14.5 26 L18 24.5 L14.6 17.2 L21.5 17.2 Z" fill="#1b1917" stroke="#fff" strokeWidth="1.7" strokeLinejoin="round" />
          </svg>
        </div>
      )}
    </div>
  )
}

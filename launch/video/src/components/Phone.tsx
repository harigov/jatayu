import React from 'react'
import { useCurrentFrame, useVideoConfig } from 'remotion'
import { color, font } from '../theme'
import { AppWindow } from './AppWindow'
import { Mark } from './Mark'

/**
 * A generic modern phone (no brand), 390x844 CSS screen inside a slim bezel.
 * Two things are ever on it: Jatayu's own phone app, always a real capture
 * (`AppScreen`, or Roll-phone.tsx in the roll call), and the phone's own
 * incoming call screen (`IncomingCall`), which belongs to the phone and not to
 * the app, so it is drawn, in no maker's likeness.
 */
export const PhoneFrame: React.FC<{ scale?: number; children: React.ReactNode; style?: React.CSSProperties }> = ({ scale = 1, children, style }) => (
  <div
    style={{
      width: 414 * scale,
      height: 868 * scale,
      borderRadius: 66 * scale,
      padding: 12 * scale,
      background: 'linear-gradient(160deg, #3a3d4f 0%, #15161d 40%, #0c0d12 100%)',
      boxShadow: `0 ${60 * scale}px ${120 * scale}px rgba(0,0,0,0.6), 0 0 0 ${1.5 * scale}px rgba(255,255,255,0.12), inset 0 0 0 ${2 * scale}px rgba(255,255,255,0.06)`,
      ...style,
    }}
  >
    <div style={{ position: 'relative', width: 390 * scale, height: 844 * scale, borderRadius: 54 * scale, overflow: 'hidden', background: '#000' }}>
      <div style={{ position: 'absolute', inset: 0, transform: `scale(${scale})`, transformOrigin: '0 0', width: 390, height: 844 }}>
        {children}
        {/* camera pill */}
        <div style={{ position: 'absolute', top: 11, left: 390 / 2 - 60, width: 120, height: 34, borderRadius: 20, background: '#000', zIndex: 10 }} />
      </div>
    </div>
  </div>
)

/** The status bar, as mobile-stage.mjs lays it over a capture: the two never jump between the ring and the app. */
const statusBar = (time = '15:00') => (
  <div
    style={{
      position: 'absolute',
      top: 0,
      left: 0,
      right: 0,
      height: 47,
      boxSizing: 'border-box',
      padding: '9px 26px 0 34px',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      color: '#fff',
      fontFamily: font.sans,
      fontSize: 16.5,
      lineHeight: 1,
      fontWeight: 600,
      letterSpacing: '-0.01em',
      fontVariantNumeric: 'tabular-nums',
      zIndex: 5,
    }}
  >
    <span>{time}</span>
    <span style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
      <svg width="18" height="12" viewBox="0 0 18 12" fill="currentColor"><rect x="0" y="8" width="3" height="4" rx="1" /><rect x="5" y="5.5" width="3" height="6.5" rx="1" /><rect x="10" y="3" width="3" height="9" rx="1" /><rect x="15" y="0" width="3" height="12" rx="1" /></svg>
      <svg width="16" height="12" viewBox="0 0 16 12" fill="currentColor"><path d="M8 2.2c2.4 0 4.6.9 6.3 2.5l1.2-1.3C13.5 1.5 10.9.4 8 .4S2.5 1.5.5 3.4l1.2 1.3C3.4 3.1 5.6 2.2 8 2.2Z" /><path d="M8 5.6c1.5 0 2.8.5 3.9 1.5l1.2-1.3C11.7 4.5 9.9 3.8 8 3.8s-3.7.7-5.1 2l1.2 1.3c1.1-1 2.4-1.5 3.9-1.5Z" /><path d="M8 9c.6 0 1.1.2 1.5.6L8 11.6 6.5 9.6C6.9 9.2 7.4 9 8 9Z" /></svg>
      <svg width="27" height="13" viewBox="0 0 27 13" fill="none"><rect x=".5" y=".5" width="23" height="12" rx="3.6" stroke="currentColor" strokeOpacity=".4" /><rect x="2" y="2" width="16.5" height="9" rx="2.2" fill="currentColor" /><path d="M25 4.4v4.2c.8-.3 1.4-1.1 1.4-2.1s-.6-1.8-1.4-2.1Z" fill="currentColor" fillOpacity=".45" /></svg>
    </span>
  </div>
)

const Avatar: React.FC<{ size: number; ring?: number }> = ({ size, ring = 0 }) => (
  <div style={{ position: 'relative', width: size, height: size }}>
    {ring > 0 &&
      [0, 1, 2].map((i) => {
        const t = (ring + i / 3) % 1
        return (
          <div
            key={i}
            style={{ position: 'absolute', inset: 0, borderRadius: '50%', border: '2px solid rgba(255,180,90,0.5)', transform: `scale(${1 + t * 0.9})`, opacity: 1 - t }}
          />
        )
      })}
    <div
      style={{
        position: 'absolute',
        inset: 0,
        borderRadius: '50%',
        background: `radial-gradient(circle at 50% 35%, ${color.midnightHi}, ${color.midnightLo})`,
        display: 'grid',
        placeItems: 'center',
        boxShadow: '0 10px 30px rgba(0,0,0,0.4), inset 0 0 0 1px rgba(255,255,255,0.12)',
      }}
    >
      <Mark size={size * 0.62} glow={0.4} />
    </div>
  </div>
)

const RoundBtn: React.FC<{ bg: string; icon: React.ReactNode; label?: string; press?: number }> = ({ bg, icon, label, press = 0 }) => (
  <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 10 }}>
    <div style={{ width: 76, height: 76, borderRadius: '50%', background: bg, display: 'grid', placeItems: 'center', transform: `scale(${1 - press * 0.1})`, boxShadow: '0 8px 24px rgba(0,0,0,0.35)' }}>{icon}</div>
    {label && <span style={{ color: 'rgba(255,255,255,0.85)', fontFamily: font.sans, fontSize: 15 }}>{label}</span>}
  </div>
)

const phoneIcon = (rot = 0) => (
  <svg width="34" height="34" viewBox="0 0 24 24" style={{ transform: `rotate(${rot}deg)` }}>
    <path fill="#fff" d="M6.6 10.8a15.1 15.1 0 0 0 6.6 6.6l2.2-2.2a1 1 0 0 1 1-.25 11.4 11.4 0 0 0 3.6.57 1 1 0 0 1 1 1V20a1 1 0 0 1-1 1A17 17 0 0 1 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.45.57 3.57a1 1 0 0 1-.25 1z" />
  </svg>
)

const wallpaper = (
  <div style={{ position: 'absolute', inset: 0, background: `radial-gradient(120% 70% at 50% 10%, #3b3f86 0%, #1b1e4f 45%, #0a0b22 100%)` }}>
    <div style={{ position: 'absolute', inset: 0, background: 'radial-gradient(60% 40% at 50% 85%, rgba(255,140,60,0.18), transparent 70%)' }} />
  </div>
)

/**
 * The phone's own screen for an incoming call, as the phone app has it ring:
 * CallKit on an iPhone, a full-screen call notification on Android. What the
 * phone is told is "Jatayu is calling" (crates/jatayu-service/src/push/calls.rs),
 * and that is what stands here, on two lines. The buttons say what the app's own
 * do (ui shell/IncomingCall.svelte): Decline and Answer. `accept` = frame
 * (relative) the green one is pressed.
 */
export const IncomingCall: React.FC<{ accept?: number; time?: string }> = ({ accept = Infinity, time }) => {
  const f = useCurrentFrame()
  const { fps } = useVideoConfig()
  const ring = (f / fps / 1.6) % 1
  const press = f >= accept - 3 && f <= accept + 5 ? 1 - Math.abs(f - accept) / 5 : 0
  return (
    <div style={{ position: 'absolute', inset: 0 }}>
      {wallpaper}
      {statusBar(time)}
      <div style={{ position: 'absolute', top: 130, width: '100%', display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 22, fontFamily: font.sans }}>
        <Avatar size={120} ring={ring} />
        <div style={{ color: '#fff', fontSize: 40, fontWeight: 600, letterSpacing: '-0.02em' }}>Jatayu</div>
        <div style={{ color: 'rgba(255,255,255,0.65)', fontSize: 18 }}>is calling</div>
      </div>
      <div style={{ position: 'absolute', bottom: 90, width: '100%', display: 'flex', justifyContent: 'space-around', padding: '0 40px' }}>
        <RoundBtn bg="#ff3b30" icon={phoneIcon(135)} label="Decline" />
        <RoundBtn bg="#34c759" icon={phoneIcon(0)} label="Answer" press={press} />
      </div>
    </div>
  )
}

/** A phone capture's size in image px: 390x844 at 3x (capture/scenes/mobile-stage.mjs). */
export const PHONE_IMG = { w: 1170, h: 2532, dpr: 3 }

/**
 * Jatayu's phone app on the PhoneFrame's screen: real captures, 1170x2532,
 * layered and timed as AppWindow's are. The status bar and the home indicator
 * are in the capture; the frame draws the camera over the middle.
 */
export const AppScreen: React.FC<Pick<React.ComponentProps<typeof AppWindow>, 'layers' | 'cam' | 'children'>> = ({ layers, cam, children }) => (
  <AppWindow layers={layers} cam={cam} imgW={PHONE_IMG.w} imgH={PHONE_IMG.h} w={390} h={844} chrome={false} radius={0} style={{ position: 'absolute', left: 0, top: 0 }}>
    {children}
  </AppWindow>
)

import { Easing, interpolate, spring } from 'remotion'

// `glide` for camera moves (slow in, slow out), `rise` for things arriving,
// `fall` for things leaving. v3's were steeper: most of a move was over in its
// first third, which read as hurried however long the move was given.
export const glide = Easing.bezier(0.42, 0, 0.28, 1)
export const rise = Easing.bezier(0.22, 0.75, 0.3, 1)
export const fall = Easing.bezier(0.5, 0, 0.8, 0.4)
export const inOut = Easing.bezier(0.5, 0, 0.5, 1)

export const clamp = { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' } as const

/** 0→1 over [start, start+dur) with an easing, clamped. */
export function prog(frame: number, start: number, dur: number, easing = rise) {
  return interpolate(frame, [start, start + Math.max(1, dur)], [0, 1], { ...clamp, easing })
}

/** Fade in at `start` over `inDur`, fade out ending at `end` over `outDur`. */
export function envelope(frame: number, start: number, end: number, inDur = 12, outDur = 10) {
  const a = interpolate(frame, [start, start + inDur], [0, 1], { ...clamp, easing: rise })
  const b = interpolate(frame, [end - outDur, end], [1, 0], { ...clamp, easing: fall })
  return Math.min(a, b)
}

export function soft(frame: number, fps: number, delay = 0, damping = 200) {
  return spring({ frame: frame - delay, fps, config: { damping, mass: 0.9, stiffness: 120 } })
}

export const lerp = (a: number, b: number, t: number) => a + (b - a) * t

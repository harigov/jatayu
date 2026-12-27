// How one scene gives way to the next: the old one goes, for a moment there is
// only the film's ground, and the new one comes. In a plain crossfade the words
// of both lie over each other, and the days (TUESDAY, WEDNESDAY) print as one
// smear. The ground is `Cut`'s own `Backdrop`, the same as every scene's.
import React from 'react'
import { AbsoluteFill, interpolate } from 'remotion'
import type { TransitionPresentation, TransitionPresentationComponentProps } from '@remotion/transitions'
import { clamp, inOut } from './ease'

const Through: React.FC<TransitionPresentationComponentProps<Record<string, never>>> = ({ children, presentationDirection, presentationProgress }) => {
  const opacity =
    presentationDirection === 'entering'
      ? interpolate(presentationProgress, [0.42, 1], [0, 1], { ...clamp, easing: inOut })
      : interpolate(presentationProgress, [0, 0.55], [1, 0], { ...clamp, easing: inOut })
  return <AbsoluteFill style={{ opacity }}>{children}</AbsoluteFill>
}

export const through = (): TransitionPresentation<Record<string, never>> => ({ component: Through, props: {} })

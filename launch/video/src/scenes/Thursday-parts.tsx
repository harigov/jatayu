import React from 'react'
import { Audio, Img, interpolate, Sequence, staticFile } from 'remotion'
import { clamp, glide } from '../lib/ease'
import type { Rect } from '../lib/camera'

// Helpers for the Thursday scene: Jatayu's panel card over the desktop, and
// SFX one-shots.

/** The panel's corner radius, --radius-xl, in the capture's 3x px. */
const CARD_RADIUS = 48
/** The panel card's own ground, as captured. */
const PLATE = '#2b2f62'
const SHADOW = '0 18px 46px rgba(2,3,20,0.6), 0 0 0 0.5px rgba(255,255,255,0.14)'

/** A panel card (a transparent capture) with its shadow; `bare` when it lies over one that has it. */
export const PanelCard: React.FC<{ card: CardShot; k: number; opacity?: number; dx?: number; bare?: boolean }> = ({ card: { src, imgW, imgH, x, y, body }, k, opacity = 1, dx = 0, bare }) => {
  if (opacity <= 0.001) return null
  return (
    <div style={{ position: 'absolute', left: x + dx, top: y, width: imgW * k, height: imgH * k, opacity }}>
      <div style={{ position: 'absolute', left: body.x * k, top: body.y * k, width: body.w * k, height: body.h * k, borderRadius: CARD_RADIUS * k, boxShadow: bare ? undefined : SHADOW }} />
      <Img src={src} style={{ position: 'absolute', left: 0, top: 0, width: imgW * k, height: imgH * k }} />
    </div>
  )
}

/** A part of a capture (image px), placed with the whole capture's corner at (x, y). */
const Part: React.FC<{ src: string; imgW: number; imgH: number; x: number; y: number; k: number; area: Rect; opacity: number }> = ({ src, imgW, imgH, x, y, k, area, opacity }) =>
  opacity <= 0.001 ? null : (
    <Img
      src={src}
      style={{
        position: 'absolute',
        left: x,
        top: y,
        width: imgW * k,
        height: imgH * k,
        opacity,
        clipPath: `inset(${area.y * k}px ${(imgW - area.x - area.w) * k}px ${Math.max(0, imgH - area.y - area.h) * k}px ${area.x * k}px)`,
      }}
    />
  )

export type CardShot = { src: string; imgW: number; imgH: number; x: number; y: number; body: Rect }

/** Rows of the card's head, image px: the kicker's line ends, the title's line ends. */
const KICKER = 135
const HEAD = 245
/** Between these the kicker differs; the name before it and the buttons after it do not. */
const WORDS: [number, number] = [405, 950]

/**
 * One card becomes another in its place. The old words go in the first half and
 * the new ones come in the second, so that they never lie over each other. What
 * both say in the same place stays, so that the card is never empty. `t` 0..1.
 */
export const CardSwap: React.FC<{ from: CardShot; to: CardShot; t: number; k: number; sameTitle?: boolean }> = ({ from, to, t, k, sameTitle }) => {
  const step = (a: number, b: number) => interpolate(t, [a, b], [0, 1], { ...clamp, easing: glide })
  const out = 1 - step(0, 0.54)
  const come = step(0.46, 1)
  const h = interpolate(glide(t), [0, 1], [from.body.h, to.body.h])
  const bottom = from.body.y + h
  const both = (area: (c: CardShot) => Rect, keep: boolean) => (
    <>
      <Part {...from} k={k} area={area(from)} opacity={keep ? 1 : out} />
      <Part {...to} k={k} area={area(to)} opacity={keep ? step(0.25, 0.75) : come} />
    </>
  )
  const cols = (x0: number, x1: number) => (c: CardShot) => ({ x: x0, y: 0, w: Math.min(x1, c.imgW) - x0, h: KICKER })
  return (
    <>
      <div
        style={{
          position: 'absolute',
          left: from.x + from.body.x * k,
          top: from.y + from.body.y * k,
          width: from.body.w * k,
          height: h * k,
          borderRadius: CARD_RADIUS * k,
          background: PLATE,
          boxShadow: SHADOW,
        }}
      />
      {both(cols(0, WORDS[0]), true)}
      {both(cols(WORDS[0], WORDS[1]), false)}
      {both(cols(WORDS[1], Infinity), true)}
      {both((c) => ({ x: 0, y: KICKER, w: c.imgW, h: HEAD - KICKER }), !!sameTitle)}
      {both((c) => ({ x: 0, y: HEAD, w: c.imgW, h: bottom - HEAD }), false)}
    </>
  )
}

/** A soft light on one part of a card (image px): the rest of the card dims a little. */
export const CardLight: React.FC<{ card: CardShot; on: Rect; k: number; t: number }> = ({ card, on, k, t }) =>
  t <= 0.001 ? null : (
    <div
      style={{
        position: 'absolute',
        left: card.x + card.body.x * k,
        top: card.y + card.body.y * k,
        width: card.body.w * k,
        height: card.body.h * k,
        borderRadius: CARD_RADIUS * k,
        overflow: 'hidden',
        opacity: t,
      }}
    >
      <div
        style={{
          position: 'absolute',
          left: (on.x - card.body.x - 24) * k,
          top: (on.y - card.body.y - 14) * k,
          width: (on.w + 48) * k,
          height: (on.h + 28) * k,
          borderRadius: 10,
          background: 'rgba(255,196,130,0.08)',
          boxShadow: '0 0 7px 600px rgba(6,7,30,0.38), 0 0 12px rgba(255,190,110,0.35), inset 0 0 10px rgba(255,190,110,0.18)',
        }}
      />
    </div>
  )

/** One sound at a frame. */
export const Sfx: React.FC<{ id: string; at: number; volume?: number; dur?: number }> = ({ id, at, volume = 0.3, dur = 60 }) => (
  <Sequence from={Math.round(at)} durationInFrames={dur} layout="none" name={`sfx:${id}`}>
    <Audio src={staticFile(`audio/sfx/${id}.wav`)} volume={(fr) => volume * interpolate(fr, [dur - 4, dur], [1, 0], clamp)} />
  </Sequence>
)

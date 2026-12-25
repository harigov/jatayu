import React from 'react'
import { AbsoluteFill, Img, interpolate, staticFile, useCurrentFrame } from 'remotion'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { Caption } from '../components/Caption'
import { camAt as cameraAt, mapPoint, type CamKey } from '../lib/camera'
import { clamp, glide, inOut, lerp, prog } from '../lib/ease'
import { useLayout } from '../lib/layout'
import { Sfx } from './Open-parts'
import type { SceneProps } from './registry'
import one from '../../public/shots/roll-mail/rail.json'

// 3. The turn. Every app from the roll call, floating as its own window,
// glides slowly in until the windows close into one tile-perfect mosaic --
// which becomes a single Jatayu window, every app in the rail down its left
// (Home, Notes, Tasks, Calendar, Library, Mail, Feed, Money, Screen time,
// Files, Health, Practice, Journal, Assistant). "Everything you do, in one
// place." Then the camera settles on the assistant open on its right, with
// nothing asked yet, which says it can read and change your journal, notes,
// tasks, calendar, library, mail, health and files. "And one assistant who
// knows it all." arrives under the first line, which stays (a little
// quieter): the scene is too short to show the two one after the other and
// still give each time to be read.
//
// Paced to be followed (Dec 5 review): the mosaic dissolves into the one
// window over most of a second, the window is seen whole for about a second,
// and only then does the camera glide to the assistant (about 1.6 s).

const FILM_TILES = [
  'shots/roll-mail/thread.png',
  'shots/roll-calendar/moved.png',
  'shots/roll-notes/summary.png',
  'shots/roll-files/folder.png',
  'shots/roll-podcast/player.png',
  'shots/roll-read/book.png',
  'shots/roll-life/health.png',
  'shots/roll-life/money.png',
  'shots/roll-life/screentime.png',
]
const TALL_TILES = [
  'shots/roll-mail/thread.png',
  'shots/roll-calendar/moved.png',
  'shots/roll-notes/summary.png',
  'shots/roll-files/folder.png',
  'shots/roll-podcast/player.png',
  'shots/roll-read/book.png',
  'shots/roll-life/health.png',
  'shots/roll-life/money.png',
]
// The one window: Mail in the roll call's own Monday, the assistant beside it.
const ONE = 'shots/roll-mail/rail.png'
// The assistant from its top down: the eaglet, "Ask about anything in Jatayu",
// what it can read and change, and three things to ask.
const { rail, empty } = one.rects
const ASSISTANT = { x: rail.x, y: rail.y, w: rail.w, h: empty.y + empty.h - rail.y }

type Geo = {
  cols: number
  rows: number
  final: { cx: number; cy: number; w: number; h: number }
  spreadX: number
  rowsY: number[]
  rowScale: number[]
  radius: number
}

// The final window sits a little low so the two lines fit above it: on the tall
// cut, under the 250 px where the apps that show such films put their controls,
// and under Monday's day label, which comes up in the dissolve at the end.
const FILM_GEO: Geo = {
  cols: 3,
  rows: 3,
  final: { cx: 960, cy: 652, w: 1200, h: 750 },
  spreadX: 800,
  rowsY: [318, 724, 1130],
  rowScale: [1.26, 1.32, 1.38],
  radius: 18,
}
const TALL_GEO: Geo = {
  cols: 2,
  rows: 4,
  final: { cx: 540, cy: 1180, w: 856, h: 1070 },
  spreadX: 700,
  rowsY: [624, 1004, 1384, 1764],
  rowScale: [1.08, 1.12, 1.16, 1.2],
  radius: 22,
}

// small fixed irregularities so the field doesn't look like a spreadsheet
const JX = [-18, 10, 22, -8, 0, 14, 20, -12, -24]
const JY = [12, -16, 6, -10, 0, 12, -6, 14, -8]
const JS = [0.03, -0.02, 0.01, -0.03, 0, 0.02, -0.01, 0.03, -0.02]
const DELAY = [3, 1, 4, 0, 2, 5, 2, 4, 1]

export const Turn: React.FC<SceneProps> = ({ spec }) => {
  const f = useCurrentFrame()
  const { tall } = useLayout()
  const D = spec.duration
  const line1 = spec.marks?.line1 ?? 26
  const line2 = spec.marks?.line2 ?? 80
  const g = tall ? TALL_GEO : FILM_GEO
  const tiles = tall ? TALL_TILES : FILM_TILES
  const merge = line2 - (tall ? 14 : 20) // the mosaic closes here
  const fin = g.final
  const tw = fin.w / g.cols
  const th = fin.h / g.rows

  // the one window, dissolving in over the closed mosaic (>= 0.6 s)
  const ONE_IN = tall ? 18 : 24
  const oneAt = merge - 2
  const oneIn = prog(f, oneAt, ONE_IN, inOut)
  const settle = 1 - 0.012 * (1 - prog(f, oneAt, ONE_IN + 24, glide))
  const sweep = interpolate(f, [oneAt - 6, oneAt + ONE_IN + 12], [-30, 130], { ...clamp, easing: glide })

  // The window is held whole (about a second, less in the short social cut),
  // then one glide to the assistant (>= 1.2 s), then a slow drift on the
  // rail for the rest of the scene.
  const camAt = oneAt + ONE_IN + (tall ? 12 : 30)
  const camDur = Math.max(36, Math.min(50, D - camAt - 40))
  const cam: CamKey[] = tall
    ? [
        { at: 0, cx: 2160, cy: 900, zoom: 2 },
        { at: camAt, cx: 2180, cy: 890, zoom: 2.04 },
        { at: camAt + camDur, rect: ASSISTANT, pad: 1.1, maxZoom: 3.5 },
        { at: D, rect: ASSISTANT, pad: 1.06, maxZoom: 3.6, ease: (t) => t },
      ]
    : [
        { at: 0, full: true },
        { at: camAt, cx: 1450, cy: 900, zoom: 1.02 },
        { at: camAt + camDur, rect: ASSISTANT, pad: 1.1 },
        { at: D, rect: ASSISTANT, pad: 1.05, ease: (t) => t },
      ]

  // what is left of Mail beside the assistant steps back as the camera
  // arrives: the picture is the assistant's, and Mail's lines are cut there
  const edge = mapPoint({ x: rail.x - 20, y: rail.y }, cameraAt(f, cam, one.width, one.height, fin.w, fin.h), one.width, fin.w, fin.h)
  const quietMail = 0.72 * prog(f, camAt + 6, camDur - 6, inOut)

  // the first line steps back a little when the second arrives
  const quiet = 1 - 0.3 * prog(f, line2 + 4, 26, inOut)
  const stagger = tall ? 2.6 : 3
  const inDur = tall ? 18 : 20

  const cards = tiles.map((src, i) => {
    const r = Math.floor(i / g.cols)
    const c = i % g.cols
    const oc = c - (g.cols - 1) / 2
    const or = r - (g.rows - 1) / 2
    const p = prog(f, DELAY[i] ?? 0, merge - (DELAY[i] ?? 0), glide)
    const sway = (1 - p) * 7
    const ix = fin.cx + oc * g.spreadX + JX[i] + Math.sin(f / 26 + i * 1.7) * sway
    const iy = g.rowsY[r] + JY[i] + Math.cos(f / 31 + i) * sway
    const s0 = g.rowScale[r] + JS[i]
    const x = lerp(ix, fin.cx + oc * tw, p)
    const y = lerp(iy, fin.cy + or * th, p)
    const s = lerp(s0, 1, p)
    const w = tw * s
    const h = th * s
    // inner corners square off as the tiles meet; the mosaic's own corners
    // become the window's
    const inner = lerp(14, 0, p)
    const outer = lerp(14, g.radius, p)
    const top = r === 0
    const bot = r === g.rows - 1
    const left = c === 0
    const right = c === g.cols - 1
    const radius = `${top && left ? outer : inner}px ${top && right ? outer : inner}px ${bot && right ? outer : inner}px ${bot && left ? outer : inner}px`
    return { src, x, y, w, h, p, radius, i }
  })

  return (
    <Backdrop>
      <AbsoluteFill>
        {/* shadows first, so no window's shadow falls on its neighbour */}
        {cards.map((k) => (
          <div
            key={`s${k.i}`}
            style={{
              position: 'absolute',
              left: k.x - k.w / 2,
              top: k.y - k.h / 2,
              width: k.w,
              height: k.h,
              borderRadius: k.radius,
              boxShadow: `0 ${lerp(26, 40, k.p)}px ${lerp(60, 110, k.p)}px rgba(0,0,0,${lerp(0.5, 0.42, k.p)})`,
              opacity: 1 - oneIn,
            }}
          />
        ))}
        {cards.map((k) => (
          <div
            key={k.i}
            style={{
              position: 'absolute',
              left: k.x - k.w / 2,
              top: k.y - k.h / 2,
              width: k.w,
              height: k.h,
              borderRadius: k.radius,
              overflow: 'hidden',
              filter: `brightness(${lerp(0.8, 1, k.p)})`,
              boxShadow: `inset 0 0 0 1px rgba(255,255,255,${0.14 * (1 - k.p)})`,
              opacity: oneIn >= 1 ? 0 : 1,
            }}
          >
            <Img src={staticFile(k.src)} style={{ width: '100%', height: '100%', display: 'block' }} />
          </div>
        ))}

        {/* the one window */}
        <div
          style={{
            position: 'absolute',
            left: fin.cx - fin.w / 2,
            top: fin.cy - fin.h / 2,
            opacity: oneIn,
            transform: `scale(${settle})`,
          }}
        >
          <AppWindow layers={[{ source: { still: ONE } }]} imgW={one.width} imgH={one.height} w={fin.w} h={fin.h} cam={cam} radius={g.radius}>
            {quietMail > 0 && edge.x > 0 && <div style={{ position: 'absolute', left: -2, top: edge.y, bottom: 0, width: edge.x + 2, borderTopRightRadius: 22, background: 'rgb(16,17,42)', opacity: quietMail }} />}
          </AppWindow>
        </div>

        {/* a soft light passes as nine become one */}
        <div
          style={{
            position: 'absolute',
            left: fin.cx - fin.w / 2,
            top: fin.cy - fin.h / 2,
            width: fin.w,
            height: fin.h,
            borderRadius: g.radius,
            overflow: 'hidden',
            pointerEvents: 'none',
            opacity: f > oneAt - 6 && f < oneAt + ONE_IN + 12 ? 1 : 0,
          }}
        >
          <div
            style={{
              position: 'absolute',
              inset: 0,
              background: `linear-gradient(105deg, transparent ${sweep - 18}%, rgba(255,236,200,0.20) ${sweep}%, transparent ${sweep + 18}%)`,
              mixBlendMode: 'screen',
            }}
          />
        </div>

        {/* the words: the second line arrives under the first */}
        <AbsoluteFill style={{ alignItems: 'center', top: tall ? 262 : 62, height: 'auto', bottom: 'auto' }}>
          <Caption
            text={tall ? 'Everything you do,\nin one place.' : 'Everything you do, in one place.'}
            variant="title"
            at={line1}
            stagger={stagger}
            inDur={inDur}
            maxWidth={tall ? 1000 : 1500}
            style={{ position: 'absolute', opacity: quiet }}
          />
          <Caption
            text={tall ? 'And one assistant\nwho knows it all.' : 'And one assistant who knows it all.'}
            variant="title"
            at={line2}
            stagger={stagger}
            inDur={inDur}
            accent={['assistant']}
            maxWidth={tall ? 1000 : 1500}
            style={{ position: 'absolute', top: tall ? 186 : 94 }}
          />
        </AbsoluteFill>
      </AbsoluteFill>
      <Sfx name="whoosh_slide" at={1} volume={0.42} />
      <Sfx name="card_pop" at={oneAt} volume={0.32} />
      <Sfx name="whoosh_soft" at={camAt + 2} volume={0.18} />
    </Backdrop>
  )
}

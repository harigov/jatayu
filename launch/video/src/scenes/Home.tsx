import React from 'react'
import { AbsoluteFill, Audio, Img, interpolate, Sequence, staticFile, useCurrentFrame } from 'remotion'
import { CAPTIONS } from '../captions'
import { Backdrop } from '../components/Backdrop'
import { Caption } from '../components/Caption'
import { Cursor } from '../components/Cursor'
import { LAPTOP, LaptopFrame, Soon, TABLET, TabletFrame } from '../components/Devices'
import { PhoneFrame } from '../components/Phone'
import { clamp, glide, lerp, prog, rise } from '../lib/ease'
import { useLayout } from '../lib/layout'
import hover from '../../public/shots/home/laptop-hover.json'
import type { SceneProps } from './registry'
import { BROWSER, BrowserFrame, BOX, GoldLine, HomeBox, Screen, type Curve } from './Home-parts'

/*
 * Home: it was one Jatayu all week. Friday's phone, then a long pull back to
 * the other screens with the same chat; lines from the laptop, the computer
 * that stays on. Or a small server at home, which no browser opens: so the
 * browser leaves, the other three step into a row over the server, and one
 * press on Lock locks them. The 9:16 cut has no `home`.
 */

/** Where Friday leaves its phone, and its "coming soon" (scenes/Friday.tsx). */
const START = { x: 1390, y: 540, s: 1.15, noteX: 771, noteY: 979 }

// The pull back begins only when the crossfade from Friday is over: until then
// the phone stands exactly where, and as, Friday left it.
const PULL = [30, 114] as const

/** Friday's own shadow under its phone, which the pull back lets go of. */
const FRIDAY_SHADOW = (o: number) =>
  `0 60px 120px rgba(0,0,0,0.6), 0 0 0 1.5px rgba(255,255,255,0.12), inset 0 0 0 2px rgba(255,255,255,0.06), 24px 30px 90px rgba(255,150,70,${0.1 * o})`

// Centre and scale of each screen: round the laptop (A), then three in a row over
// the server (B), standing on one line with even gaps and margins.
type Place = { x: number; y: number; s: number }
const A = {
  laptop: { x: 930, y: 610, s: 0.52 },
  tablet: { x: 240, y: 660, s: 0.29 },
  browser: { x: 1665, y: 400, s: 0.3 },
  phone: { x: 1665, y: 800, s: 0.42 },
}
const FLOOR = 680
const B = {
  tablet: { x: 360, y: FLOOR - 433 * 0.42, s: 0.42 },
  laptop: { x: 1110, y: FLOOR - 469 * 0.46, s: 0.46 },
  phone: { x: 1710, y: FLOOR - 434 * 0.52, s: 0.52 },
}
const BOXAT = { x: 960, y: 925 }

const SIZE = {
  laptop: [LAPTOP.w, LAPTOP.h],
  tablet: [TABLET.w, TABLET.h],
  browser: [BROWSER.w, BROWSER.h],
  phone: [414, 868],
} as const
type Name = keyof typeof SIZE

/** From a device's foot to the middle of its "coming soon". */
const NOTE = 30

// The Lock button, in the laptop's CSS px, and what is shown larger: the foot of
// the rail, and the tooltip, which is wider than the rail, whole on top of it.
const LOCK = { x: hover.rects.lock.x / 2 + hover.rects.lock.w / 4, y: hover.rects.lock.y / 2 + hover.rects.lock.h / 4 }
const TIP = { x: hover.rects.tip.x / 2, y: hover.rects.tip.y / 2, w: hover.rects.tip.w / 2, h: hover.rects.tip.h / 2 }
const CROP = { x: 0, y: 726, w: 83, h: 166 }
const LENS = { x: 868, y: 250, z: 2.5 }

/** A point of the laptop's screen (CSS px) in the frame, with the laptop at `p`. */
const onLaptop = (p: Place, x: number, y: number): [number, number] => [
  p.x + (x + (LAPTOP.w - 1476) / 2 + 18 - LAPTOP.w / 2) * p.s,
  p.y + (y + 18 - LAPTOP.h / 2) * p.s,
]

const mix = (a: Place, b: Place, t: number): Place => ({ x: lerp(a.x, b.x, t), y: lerp(a.y, b.y, t), s: lerp(a.s, b.s, t) })

export const Home: React.FC<SceneProps> = ({ spec }) => {
  const { W, H } = useLayout()
  const f = useCurrentFrame()
  const { line1, box, line2, lock, line3 } = spec.marks!

  // --- the pull back: one zoom about a fixed point, from Friday's phone to all of them
  const t = prog(f, PULL[0], PULL[1] - PULL[0], glide)
  const Z = START.s / A.phone.s
  const k = Math.exp(Math.log(Z) * (1 - t))
  const off = (start: number, end: number) => ((start - Z * end) * (k - 1)) / (Z - 1)
  const camX = off(START.x, A.phone.x)
  const camY = off(START.y, A.phone.y)
  const others = interpolate(t, [0.3, 0.85], [0, 1], clamp)

  // --- the small server: the browser's window and every line go first, then the
  // three screens move and the server comes up, and only then the new lines
  const gone = prog(f, box, 14, glide)
  const unlined = prog(f, box, 12, glide)
  const r = prog(f, box + 14, 28, glide)
  const at = (n: Name): Place => {
    const p = n === 'browser' ? A.browser : mix(A[n], B[n], r)
    return { x: k * p.x + camX, y: k * p.y + camY, s: k * p.s }
  }

  // --- the lines, and each screen waking as its line reaches it
  const draw = prog(f, line1 - 56, 38, glide)
  const redraw = prog(f, box + 42, 22, glide)
  const wake = (from: number) => prog(f, from, 24, glide)
  const lit = { laptop: wake(line1 - 68), tablet: wake(line1 - 30), browser: wake(line1 - 27), phone: 1 }
  const locked = prog(f, lock + 8, 6, glide)
  const dim = prog(f, lock + 8, 22, glide)
  const off_ = (n: Name) => (n === 'phone' ? 0 : 0.86 * (1 - lit[n]))

  // round the laptop, to the other three
  const round: Curve[] = [
    [[546, 660], [485, 660], [480, 665], [424, 665]],
    [[1314, 500], [1400, 500], [1390, 400], [1471, 400]],
    [[1314, 720], [1440, 720], [1450, 800], [1576, 800]],
  ]
  // and up from the server, to under each screen and its "coming soon"
  const top = BOXAT.y - BOX.h / 2
  const fromBox = (x: number, y: number, dx: number): Curve => [
    [BOXAT.x + dx, top],
    [BOXAT.x + dx, top - 90],
    [x, y + 100],
    [x, y],
  ]
  const spokes: Curve[] = [
    fromBox(B.tablet.x, FLOOR + NOTE + 28, -70),
    fromBox(B.laptop.x, FLOOR + 10, 0),
    fromBox(B.phone.x, FLOOR + NOTE + 28, 70),
  ]

  const frame = (n: Name, child: React.ReactNode, awake: number) => {
    const p = at(n)
    const [w, h] = SIZE[n]
    return (
      <div style={{ position: 'absolute', left: p.x - (w * p.s) / 2, top: p.y - (h * p.s) / 2, width: w * p.s, height: h * p.s, opacity: n === 'phone' ? 1 : n === 'browser' ? others * (1 - gone) : others }}>
        {/* the light of a screen that is on */}
        <div style={{ position: 'absolute', inset: '-22%', background: 'radial-gradient(50% 50% at 50% 50%, rgba(120,140,255,0.16), transparent 72%)', opacity: awake * (1 - 0.5 * dim) }} />
        {child}
      </div>
    )
  }
  const screen = (n: 'laptop' | 'tablet', w: number, h: number) => (
    <Screen w={w} h={h} chat={`shots/home/${n}-chat.png`} lock={`shots/home/${n}-lock.png`} locked={locked} off={off_(n)} />
  )
  const scaled = (s: number, child: React.ReactNode) => (
    <div style={{ position: 'absolute', left: 0, top: 0, transform: `scale(${s})`, transformOrigin: '0 0' }}>{child}</div>
  )

  // --- the two "coming soon" lines, each under its device wherever that goes. The
  // phone's starts where Friday's stood, and stays clear of it on the way.
  const tab = at('tablet')
  const phone = at('phone')
  const under = (n: 'tablet' | 'phone', p: Place) => p.y + (SIZE[n][1] * p.s) / 2 + NOTE
  const settled = f > PULL[1]
  const notes = [
    { what: 'tablet' as const, x: tab.x, y: under('tablet', tab), o: interpolate(tab.x, [185, 235], [0, 1], clamp) },
    {
      what: 'phone' as const,
      x: settled ? phone.x : lerp(START.noteX, phone.x, t),
      y: settled ? under('phone', phone) : lerp(START.noteY, under('phone', A.phone), t),
      o: 1,
    },
  ]

  // --- the pointer goes to Lock, seen again larger beside it
  const go = prog(f, lock - 40, 18, rise)
  const laptop = at('laptop')
  const lockAt = onLaptop(B.laptop, LOCK.x, LOCK.y)
  const ptr = { x: lerp(940, lockAt[0], go), y: lerp(500, lockAt[1], go) - Math.sin(go * Math.PI) * 30 }
  const press = Math.max(0, 1 - Math.abs(f - lock) / 4)
  const ring = f >= lock && f <= lock + 16 ? (f - lock) / 16 : 0
  const pointer = interpolate(f, [lock - 40, lock - 34, lock - 23, lock - 18], [0, 1, 1, 0], clamp)
  // quickly there and gone: its words lie over the screen's
  const lens = interpolate(f, [lock - 23, lock - 17, lock + 4, lock + 9], [0, 1, 1, 0], clamp)
  // (in three frames: "Settings" is under the tooltip, and the two are words)
  const onButton = prog(f, lock - 14, 3, glide)
  const [bx, by] = onLaptop(laptop, LOCK.x, LOCK.y)
  const lensW = CROP.w * LENS.z
  const lensH = CROP.h * LENS.z
  const settle = prog(f, lock - 22, 10, glide)
  const inLens = {
    x: LENS.x + (LOCK.x + 12 - CROP.x + (1 - settle) * 30) * LENS.z,
    y: LENS.y + (LOCK.y - CROP.y - (1 - settle) * 30) * LENS.z,
  }
  const crop = (src: string, opacity: number) => (
    <Img src={staticFile(src)} style={{ position: 'absolute', left: -CROP.x * LENS.z, top: -CROP.y * LENS.z, width: 1440 * LENS.z, height: 900 * LENS.z, opacity }} />
  )

  // each line, and the frame it has gone by: the first as the screens start to
  // move, the second before the pointer comes
  const captions = [
    [CAPTIONS.home1, line1, box + 14],
    [CAPTIONS.home2, line2, lock - 40],
    [CAPTIONS.home3, line3, Infinity],
  ] as const

  // Friday's line, held over the crossfade so that it is read to its end
  const held = interpolate(f, [16, 28], [1, 0], clamp)

  return (
    <Backdrop>
      <svg width={W} height={H} style={{ position: 'absolute', left: 0, top: 0 }}>
        {unlined < 1 && (
          <g opacity={1 - unlined}>
            {round.map((c, i) => (
              <GoldLine key={i} curve={c} p={draw} dim={0} />
            ))}
          </g>
        )}
        {spokes.map((c, i) => (
          <GoldLine key={i} curve={c} p={redraw} dim={dim} />
        ))}
      </svg>

      {/* the server comes up under the three */}
      <div style={{ position: 'absolute', left: BOXAT.x, top: BOXAT.y + (1 - prog(f, box + 16, 26)) * 24, opacity: prog(f, box + 16, 26) }}>
        <HomeBox glow={dim} />
      </div>

      {frame('tablet', scaled(tab.s, <TabletFrame>{screen('tablet', 1194, 834)}</TabletFrame>), lit.tablet)}
      {gone < 1 &&
        frame(
          'browser',
          scaled(
            at('browser').s,
            <BrowserFrame>
              <Screen w={1280} h={800} chat="shots/home/browser-chat.png" locked={0} off={off_('browser')} />
            </BrowserFrame>,
          ),
          lit.browser,
        )}
      {frame('laptop', scaled(laptop.s, <LaptopFrame>{screen('laptop', 1440, 900)}</LaptopFrame>), lit.laptop)}
      {frame(
        'phone',
        scaled(
          phone.s,
          <PhoneFrame style={{ boxShadow: FRIDAY_SHADOW(1 - t) }}>
            <Screen w={390} h={844} chat="shots/friday-phone/sent.png" lock="shots/home/phone-lock.png" locked={locked} off={0} />
          </PhoneFrame>,
        ),
        1,
      )}

      {notes.map((n) => (
        <div key={n.what} style={{ position: 'absolute', left: n.x - 300, width: 600, top: n.y - 17, display: 'flex', justifyContent: 'center', opacity: n.o }}>
          <Soon what={n.what} at={-30} />
        </div>
      ))}

      {lens > 0 && (
        <AbsoluteFill style={{ opacity: lens }}>
          <svg width={W} height={H} style={{ position: 'absolute' }}>
            <line x1={bx} y1={by} x2={LENS.x + 6} y2={LENS.y + lensH - 12} stroke="rgba(255,255,255,0.45)" strokeWidth={1.5} />
          </svg>
          <div style={{ position: 'absolute', left: LENS.x, top: LENS.y, width: lensW, height: lensH, borderRadius: 26, overflow: 'hidden', boxShadow: '0 30px 70px rgba(0,0,0,0.65), 0 0 0 1.5px rgba(255,255,255,0.3)' }}>
            {crop('shots/home/laptop-chat.png', 1)}
            {crop('shots/home/laptop-hover.png', onButton)}
          </div>
          <div style={{ position: 'absolute', left: LENS.x + (TIP.x - CROP.x) * LENS.z, top: LENS.y + (TIP.y - CROP.y) * LENS.z, width: TIP.w * LENS.z, height: TIP.h * LENS.z, borderRadius: 10 * LENS.z, overflow: 'hidden', boxShadow: '0 14px 34px rgba(0,0,0,0.55)', opacity: onButton }}>
            <Img src={staticFile('shots/home/laptop-hover.png')} style={{ position: 'absolute', left: -TIP.x * LENS.z, top: -TIP.y * LENS.z, width: 1440 * LENS.z, height: 900 * LENS.z }} />
          </div>
          <Cursor x={inLens.x} y={inLens.y} press={press} ring={ring} scale={1.5} />
        </AbsoluteFill>
      )}
      {pointer > 0 && <Cursor x={ptr.x} y={ptr.y} press={press} ring={ring} scale={0.9} opacity={pointer} />}

      {/* one line at a time, always at the head of the frame */}
      {captions.map(([text, from, until]) => (
        <div key={from} style={{ position: 'absolute', left: 0, right: 0, top: 104, display: 'flex', justifyContent: 'center' }}>
          <Caption text={text} at={from} until={until} variant="line" stagger={0.6} inDur={13} outDur={10} />
        </div>
      ))}

      {held > 0 && (
        <div style={{ position: 'absolute', left: 130, top: 430, opacity: held }}>
          <Caption text={CAPTIONS.friday} at={-100} variant="hero" align="left" accent={['yes']} maxWidth={800} style={{ fontSize: 80 }} />
        </div>
      )}

      <Sfx name="whoosh_soft" at={PULL[0] + 8} vol={0.31} />
      <Sfx name="card_pop" at={box + 36} vol={0.34} />
      <Sfx name="lock_click" at={lock} vol={0.56} />
    </Backdrop>
  )
}

const Sfx: React.FC<{ name: string; at: number; vol: number }> = ({ name, at, vol }) => (
  <Sequence from={at} durationInFrames={45} layout="none" name={`sfx:${name}`}>
    <Audio src={staticFile(`audio/sfx/${name}.wav`)} volume={vol} />
  </Sequence>
)

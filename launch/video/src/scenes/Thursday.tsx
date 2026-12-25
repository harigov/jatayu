import React from 'react'
import { AbsoluteFill, Sequence, useCurrentFrame } from 'remotion'
import { AppWindow } from '../components/AppWindow'
import { Backdrop } from '../components/Backdrop'
import { Caption } from '../components/Caption'
import type { Seq } from '../components/Frames'
import { camAt, mapPoint, type CamKey, type Rect } from '../lib/camera'
import { glide, inOut, prog, rise } from '../lib/ease'
import { useLayout } from '../lib/layout'
import { XFADE } from '../timeline'
import card from '../../public/shots/thu-card/meeting-card.json'
import turn from '../../public/shots/thu-mail/assistant-turn/index.json'
import drafted from '../../public/shots/thu-mail/drafted.json'
import typing from '../../public/shots/thu-mail/ask-typing/index.json'
import notesBefore from '../../public/shots/thu-notes/notes-card.json'
import notesSorted from '../../public/shots/thu-notes/notes-card-sorted.json'
import decide from '../../public/shots/thu-notes/notes-decide/index.json'
import { cursorKeys, DayClock, PanelCard, Sfx, track, warpAt, warpInv, type Knot, type TrackPt } from './Thursday-parts'
import type { SceneProps } from './registry'

// THURSDAY -- three moments of one day, the clock in the day label rolling
// between them: 10:59 the meeting card lands in the corner of Sam's screen
// (the screen easing in towards it), lifts forward and pushes in on the
// Monday point ("It remembers what you wanted to raise."); 12:01 the screen
// comes back into focus with the meeting note open, the notes card lands in
// its corner, lifts, and is ticked, ticked, crossed at a human pace, "All
// sorted" left to read; 16:40, the pitch over, Ana's email, Sam's ask typed
// in the rail beside it, the assistant's turn with her email still in view,
// and the draft open under her message, seen whole and then read close. The
// social cut keeps the two cards (marks.mail = -1).
//
// Captures play at real time or at most 1.5x; where a beat is short, still
// holds are cut (notes) or the head of a capture is trimmed (typing) instead.

// Sizes, places and presses are read from the captures' sidecars (image px).

const CARD = { still: 'shots/thu-card/meeting-card.png', w: card.width, h: card.height, body: card.rects.card }
const NOTES = { w: decide.width, h: decide.height }
const DECIDE: Seq = { dir: 'shots/thu-notes/notes-decide', frames: decide.frames, ext: 'png', fps: decide.fps }
// "To raise" and the Seneca line under it, with a little air
const RAISE: Rect = { x: card.rects.toRaise.x - 30, y: card.rects.toRaise.y - 22, w: card.rects.toRaise.w + 60, h: card.rects.toRaise.h + 44 }
const RAISE_FOCUS = { x: RAISE.x + RAISE.w / 2, y: RAISE.y + RAISE.h / 2 }

// notes-decide (30 fps): the presses (22, 50, 78) from the cursor's track. The
// answer comes 6 frames after each, so the card turns "All sorted" at 84.
const CLICKS = decide.cursor.filter((c, i) => c.down && !decide.cursor[i - 1]?.down).map((c) => c.i)
const SORTED = CLICKS[CLICKS.length - 1] + 6
const DECIDE_LAST = decide.frames - 1

const DESK = 'shots/thu-card/desk.png' // Sam at work on the chapter four drawings, before 11:00
const NOTE = 'shots/thu-notes/meeting-note.png'
const TYPING = 'shots/thu-mail/ask-typing'
const TURN = 'shots/thu-mail/assistant-turn'
const DRAFTED = 'shots/thu-mail/drafted-3x.png' // drafted.json's frame, sharper

// ask-typing (one character a frame): "D" at 4 ... the whole ask ("...a link to
// the letter.", 79 characters) at 82, held to the end.
const TYPED_FIRST = typing.events.first
const TYPED_LAST = typing.events.last
// assistant-turn: thinking 0-4, the six steps 5-42, the draft card lands in
// the thread at 43, the reply streams 45-60, the steps fold at 61.
const TURN_FROM = turn.events.steps - 1
const TURN_CARD = turn.events.draft
const TURN_LAST = turn.frames - 1
const TURN_RATE = 1.5

// Mail, from the captures (image px): the reading pane beside the rail, her
// email in it, and the draft under her email from its heading to Send.
const MAIL = {
  paneX: drafted.rects.draft.x,
  top: typing.rects.rail.y - 18,
  from: typing.rects.anaMessage.y + 8,
  draftTop: drafted.rects.draftMark.y,
}

/**
 * Time map for notes-decide: the pointer's approach in real time from
 * `from`, each press `gap` film frames after the last (the rest after a
 * press is cut, 6 frames after it so "Added" lands first), the end real time.
 */
function decideKnots(start: number, gap: number, from: number): Knot[] {
  const k: Knot[] = [[start, from]]
  let t = start + (CLICKS[0] - from)
  k.push([t, CLICKS[0]])
  for (let c = 1; c < CLICKS.length; c++) {
    const span = CLICKS[c] - CLICKS[c - 1]
    const keep = 6
    k.push([t + keep, CLICKS[c - 1] + keep])
    k.push([t + keep, CLICKS[c - 1] + keep + Math.max(0, span - gap)])
    t += Math.min(gap, span)
    k.push([t, CLICKS[c]])
  }
  k.push([t + (DECIDE_LAST - CLICKS[CLICKS.length - 1]), DECIDE_LAST])
  return k
}

/**
 * The mail beat, fitted between `mailIn` and the scene's end, worked back
 * from the end: the draft is revealed under Ana's email, held wide with her
 * message above it, then pushed in on and held to read; before that the
 * turn (at 1.5x) runs until a beat after the draft card lands under her
 * email; and the typing takes what is left after her email has been read,
 * at 15 characters a second -- the ask's first words already in the box
 * when there is not room for all of it (it is read whole in the sent
 * bubble while the steps run).
 */
function mailPlan(mailIn: number, D: number) {
  const focus = mailIn + 20 // the Mail window forward and sharp
  const anaEnd = focus + 30 // her email, read close
  const widen = 26 // out to hold her email and the rail's composer together
  const reveal = 22
  const wide = 24
  const push = 30
  const read = 54
  const openAt = D - XFADE - read - push - wide - reveal
  const send = openAt - 64
  const cps = 15
  const room = send - 6 - (anaEnd + 4)
  const k0 = Math.max(TYPED_FIRST, Math.round(TYPED_LAST - (room * cps) / 30))
  const typeLen = Math.round(((TYPED_LAST - k0) * 30) / cps)
  const typeStart = send - 6 - typeLen
  const perFilm = (turn.fps * TURN_RATE) / 30
  const cardLands = send + (TURN_CARD - TURN_FROM) / perFilm
  return { focus, anaEnd, widen, openAt, reveal, wide, push, send, cps, k0, typeLen, typeStart, cardLands }
}

type Row = [number, number, number, number, number, number] // frame, scale, dx, dy, blur, brightness

export const Thursday: React.FC<SceneProps> = ({ spec }) => {
  const { tall } = useLayout()
  const f = useCurrentFrame()
  const m = spec.marks ?? {}
  const C = m.card ?? 0
  const N = m.notes ?? Math.round(spec.duration * 0.45)
  const M = m.mail ?? -1
  const hasMail = M >= 0
  const D = spec.duration

  // ---------------------------------------------------------------- timing
  // Each card is first seen landing in the corner of Sam's screen -- sharp
  // and wide, the screen easing in towards that corner while the card sits
  // there -- before it lifts forward to be read (the screen going soft
  // behind it) and the camera pushes in. Every move is ~0.6 s or more.
  // 1. the meeting card: lands, sits in the corner, lifts, pushes in on "To raise".
  const arrive = tall ? 18 : 20
  const out = tall ? 18 : 20
  const cardIn = C + (tall ? 4 : 14)
  const cardLift = [C + (tall ? 30 : 60), C + (tall ? 50 : 90)] as const
  const cardPush = [cardLift[1] + 2, cardLift[1] + (tall ? 22 : 32)] as const
  const markAt = cardPush[0] + (tall ? 6 : 12)
  const cap1 = [cardLift[0] + (tall ? 8 : 20), N - (tall ? 6 : 10)] as const
  const cardOut = N - (tall ? 21 : 25) // gone before the notes card lands
  // 2. the notes card: the screen comes back into focus at 12:01 (the
  //    meeting note open, swapped in while it was soft), the card lands in
  //    its corner, lifts, and is ticked, ticked, crossed; "All sorted" to read.
  const plateSwap = cardOut + (tall ? 4 : 6)
  const clock2 = plateSwap + 2
  const refocus = [cardOut + (tall ? 8 : 10), cardOut + (tall ? 28 : 36)] as const
  const notesIn = N - (tall ? 3 : 1)
  const notesLift = [N + (tall ? 21 : 31), N + (tall ? 39 : 55)] as const
  const seqStart = notesLift[1] - 2
  const knots = decideKnots(seqStart, tall ? 16 : 20, tall ? 14 : 10)
  const mailIn = M - 23
  const notesOut = hasMail ? mailIn - 8 : 1e6
  const cap2 = [notesLift[1] + 2, hasMail ? notesOut + 6 : D - 6] as const
  const clickAt = CLICKS.map((i) => warpInv(i, knots))
  const sortedAt = warpInv(SORTED, knots)
  // 3. the mail.
  const mp = hasMail ? mailPlan(mailIn, D) : null

  // ---------------------------------------------------------------- layout
  // The desktop window: an app window the panel cards land on. While a card
  // sits in the corner the screen eases in towards it (that corner held
  // still); while a card is lifted the screen recedes, soft and dim.
  const win = tall ? { w: 960, h: 1500, cx: 540, cy: 1010 } : { w: 1560, h: 975, cx: 960, cy: 572 }
  const base = tall ? 1 : 0.86
  const sharp = 0.92
  const soft = tall ? 10 : 9
  const near = (s: number): [number, number, number] => [s, -(win.w / 2) * (s - base), (win.h / 2) * (s - base)]
  const back: [number, number, number] = tall ? [0.95, 0, 0] : [0.8, -80, 0]
  const crept: [number, number, number] = [back[0] + 0.02, back[1], back[2]] // still coming on, slowly, behind the card
  const rows: Row[] = [
    [0, base, 0, 0, 0, sharp],
    [cardIn + 4, base, 0, 0, 0, sharp],
    [cardLift[0], ...near(base + 0.04), 0, sharp],
    [cardLift[1], ...back, soft, 0.48],
    [refocus[0], ...crept, soft, 0.48],
    [refocus[1], base, 0, 0, 0, sharp],
    [notesLift[0], ...near(base + 0.03), 0, sharp],
    [notesLift[1], ...back, soft, 0.48],
    ...(hasMail
      ? ([
          [notesOut, ...crept, soft, 0.48],
          [mailIn + 22, 0.92, 0, 0, 0, 1],
        ] as Row[])
      : []),
  ]
  const col = (i: number) => track(f, rows.map((r) => [r[0], r[i]] as [number, number]))
  const wScale = col(1)
  const wDx = col(2)
  const wDy = col(3)
  const wBlur = col(4)
  const wBright = col(5)

  // Cards: the corner they land in (which moves with the screen), the place
  // they lift to for reading, and where they push in to.
  const zk = wScale / base
  const wRight = win.cx + (win.w / 2) * wScale + wDx
  const wTop = win.cy - (win.h / 2) * wScale + wDy
  const cornerK = (tall ? 0.47 : (win.w * 0.86 * (400 / 1440)) / 1200) * zk // real proportion on a 1440 px screen
  const corner = { x: wRight - 1200 * cornerK - (tall ? 10 : 12) * zk, y: wTop + (tall ? 30 : 26) * zk }
  const readCard = put(CARD.body, tall ? { cx: 540, top: 430, k: 0.83 } : { cx: 1440, top: 80, k: 0.613 })
  // pushed in, its top line ("Meeting · in 1 min", read by now) is clear off the frame, not cut through
  const pushCard = put(CARD.body, tall ? { cx: 540, top: 408, k: 0.857 } : { cx: 1400, top: -68, k: 0.72 })
  const readNotes = put(notesBefore.rects.card, tall ? { cx: 540, top: 498, k: 0.85 } : { cx: 1425, top: 150, k: 0.66 })
  const pushNotes = put(notesBefore.rects.card, tall ? { cx: 540, top: 455, k: 0.885 } : { cx: 1412, top: 142, k: 0.687 })

  const cardPose = pose(f, corner, cornerK, readCard, pushCard, cardLift, cardPush, glide, { until: cardOut, by: 0.015, at: RAISE_FOCUS })
  const cardInP = prog(f, cardIn, arrive, rise)
  const cardOutP = prog(f, cardOut, out, inOut)
  const notesPose = pose(f, corner, cornerK, readNotes, pushNotes, notesLift, [notesLift[1], hasMail ? notesOut + 10 : D], easeOutSoft)
  const notesInP = prog(f, notesIn, arrive, rise)
  const notesOutP = prog(f, notesOut, out, inOut)

  const pick = [knots[0][1], 21, 22, 37, 49, 50, 65, 77, 78, 104]
  const keys = cursorKeys(decide.cursor as TrackPt[], pick, knots)
  const curOpacity = Math.min(prog(f, seqStart - 2, 6), 1 - prog(f, clickAt[2] + 26, 10))

  // ---------------------------------------------------------------- the window's screens + camera
  const fullTall = { zoom: 2.5, cy: 900 }
  // Window A: Sam's screen under the cards (Files before 11:00, the meeting
  // note after it, swapped while the screen is soft). Window B: Mail at
  // 16:40. A focus-pull dissolve joins them.
  const deskLayers = [
    { source: { still: DESK }, from: 0, to: plateSwap + 16 },
    { source: { still: NOTE }, from: plateSwap, fade: 16 },
  ]
  const deskCam: CamKey[] = tall
    ? [
        { at: 0, cx: 1262, ...fullTall },
        { at: plateSwap, cx: 1286, ...fullTall },
        { at: refocus[1] - 2, cx: 1500, ...fullTall },
        { at: D, cx: 1540, ...fullTall },
      ]
    : [{ at: 0, full: true }] // whole: any closer cuts the names down the left edge. The window itself moves.
  const xf = hasMail ? prog(f, mailIn, 20, glide) : 0 // A -> B
  const xfE = xf

  // Mail runs inside <Sequence from={mailIn}>: its layer and camera frames are local.
  const L = (n: number) => n - mailIn
  const mailLayers = mp
    ? [
        {
          source: { seq: { dir: TYPING, frames: typing.frames, fps: typing.fps, rate: mp.cps / typing.fps, from: mp.k0, to: TYPED_LAST, start: L(mp.typeStart) } },
          from: 0,
          to: L(mp.send) + 2,
        },
        { source: { seq: { dir: TURN, frames: turn.frames, fps: turn.fps, rate: TURN_RATE, from: TURN_FROM, to: TURN_LAST } }, from: L(mp.send), fade: 2 },
      ]
    : []
  // The reading pane and the rail fill the window's width. The camera is held
  // inside the picture, so 2880/1800 means "as far right / down as it goes".
  const beside = 2880 / (2880 - MAIL.paneX)
  const pane = (zoom: number) => ({ cx: 2880, cy: MAIL.top + 900 / zoom, zoom })
  // from her name down to the box Sam types in
  const whole = 1800 / (1800 - MAIL.from)
  // the draft alone: its left edge on the pane's, its heading at the top
  const draftAt = (zoom: number, y = 14) => ({ cx: MAIL.paneX - 4 + 1440 / zoom, cy: MAIL.draftTop - y + 900 / zoom, zoom })
  const mailCam: CamKey[] = mp
    ? (
        [
          // Ana's email, close enough to read, the rail beside it
          { at: mailIn, ...pane(beside * 0.985) },
          { at: mp.anaEnd, ...pane(beside * 1.015) },
          // out to hold her email and the rail's composer together while Sam types
          { at: mp.anaEnd + mp.widen, cx: 2880, cy: 1800, zoom: whole },
          { at: mp.send, cx: 2880, cy: 1800, zoom: whole * 1.02 },
          // up with the ask: her email beside the rail, the steps running, the draft card landing under her email
          { at: mp.send + 26, ...pane(beside * 0.985) },
          { at: mp.openAt, ...pane(beside * 1.01) },
          // the draft, open under her email, seen whole first
          { at: mp.openAt + mp.reveal + 4, cx: 2880, cy: 1800, zoom: whole },
          { at: mp.openAt + mp.reveal + mp.wide, cx: 2880, cy: 1800, zoom: whole * 1.015 },
          // then in to read it
          { at: mp.openAt + mp.reveal + mp.wide + mp.push, ...draftAt(2.285, 17) },
          { at: D, ...draftAt(2.3) },
        ] as CamKey[]
      ).map((k) => ({ ...k, at: L(k.at) }))
    : []

  // ---------------------------------------------------------------- frame
  const capStyle: React.CSSProperties = tall
    ? { position: 'absolute', left: 84, top: 214 }
    : { position: 'absolute', left: 150, top: 604 }

  const typingSfx: number[] = []
  if (mp) for (let s = 0; s < mp.typeLen; s += 80) typingSfx.push(s)

  return (
    <Backdrop>
      {/* the desktop */}
      <div
        style={{
          position: 'absolute',
          left: win.cx - win.w / 2,
          top: win.cy - win.h / 2,
          width: win.w,
          height: win.h,
          transform: `translate(${wDx}px, ${wDy}px) scale(${wScale})`,
          transformOrigin: '50% 50%',
          filter: wBlur > 0.05 || wBright < 0.995 ? `blur(${wBlur.toFixed(2)}px) brightness(${wBright.toFixed(3)})` : undefined,
        }}
      >
        {xf < 1 && (
          <AppWindow
            layers={deskLayers}
            w={win.w}
            h={win.h}
            cam={deskCam}
            style={xf > 0 ? { opacity: 1 - xfE, filter: `blur(${(xfE * 12).toFixed(2)}px)`, transform: `scale(${1 + 0.03 * xfE})` } : undefined}
          />
        )}
        {mp && xf > 0 && (
          <Sequence from={mailIn} layout="none" name="mail">
            <Mail layers={mailLayers} cam={mailCam} w={win.w} h={win.h} xf={xfE} openAt={L(mp.openAt)} openDur={mp.reveal} />
          </Sequence>
        )}
      </div>

      {/* 10:59 -- the meeting card */}
      <PanelCard
        still={CARD.still}
        imgW={CARD.w}
        imgH={CARD.h}
        x={cardPose.x + (1 - cardInP) * 70 + cardOutP * 90}
        y={cardPose.y - cardOutP * 24}
        k={cardPose.k * (0.96 + 0.04 * cardInP)}
        opacity={cardInP * (1 - cardOutP)}
        blur={(1 - cardInP) * 8 + cardOutP * 8}
        lift={cardPose.lift}
        body={CARD.body}
        mark={{ rect: RAISE, t: prog(f, markAt, 22) * (1 - cardOutP) }}
      />

      {/* 12:01 -- the notes card, decided with the pointer */}
      <PanelCard
        seq={DECIDE}
        frame={warpAt(f, knots)}
        imgW={NOTES.w}
        imgH={NOTES.h}
        x={notesPose.x + (1 - notesInP) * 70 + notesOutP * 90}
        y={notesPose.y - notesOutP * 24}
        k={notesPose.k * (0.96 + 0.04 * notesInP)}
        opacity={notesInP * (1 - notesOutP)}
        blur={(1 - notesInP) * 8 + notesOutP * 8}
        lift={notesPose.lift}
        body={f < sortedAt ? notesBefore.rects.card : notesSorted.rects.card}
        cursor={keys}
        cursorOpacity={curOpacity}
        cursorScale={tall ? 1.15 : 1}
      />

      <AbsoluteFill>
        <DayClock
          day="Thursday"
          at={C + 4}
          times={[
            { at: -999, t: '10:59' },
            { at: clock2, t: '12:01' },
            ...(hasMail ? [{ at: mailIn, t: '16:40' }] : []),
          ]}
          style={{ position: 'absolute', left: tall ? 84 - 66 : 150 - 66, top: tall ? 150 : 72 }}
        />
        <div style={capStyle}>
          <Caption text={'It remembers what\nyou wanted to raise.'} at={cap1[0]} until={cap1[1]} variant="line" align="left" accent={['raise']} maxWidth={tall ? 900 : 820} />
        </div>
        <div style={capStyle}>
          <Caption text={'Notes, written.\nYou decide what’s next.'} at={cap2[0]} until={cap2[1]} variant="line" align="left" maxWidth={tall ? 900 : 820} />
        </div>
      </AbsoluteFill>

      {/* sound */}
      <Sfx id="notification" at={cardIn - 1} volume={0.38} />
      <Sfx id="card_pop" at={cardIn + 2} volume={0.3} dur={10} />
      <Sfx id="whoosh_soft" at={cardLift[0] - 2} volume={0.16} dur={22} />
      <Sfx id="whoosh_soft" at={cardOut - 2} volume={0.14} dur={22} />
      <Sfx id="notification" at={notesIn - 1} volume={0.32} />
      <Sfx id="card_pop" at={notesIn + 2} volume={0.26} dur={10} />
      <Sfx id="whoosh_soft" at={notesLift[0] - 2} volume={0.12} dur={22} />
      {clickAt.map((a, i) => (
        // ui_click.wav carries 0.22 s of silence before the click: start it early so the click lands on the press
        <Sfx key={i} id="ui_click" at={a - 6.6} volume={0.42} dur={16} />
      ))}
      <Sfx id="ui_tap" at={sortedAt} volume={0.2} dur={8} />
      {mp && (
        <>
          <Sfx id="whoosh_soft" at={notesOut} volume={0.14} dur={22} />
          {typingSfx.map((s) => (
            <Sfx key={s} id="key_typing" at={mp.typeStart + s} volume={0.3} dur={Math.min(84, mp.typeLen - s + 2)} fadeOut={6} />
          ))}
          <Sfx id="ui_tap" at={mp.send - 1} volume={0.3} dur={8} />
          {mp.cardLands < mp.openAt && <Sfx id="card_pop" at={mp.cardLands} volume={0.2} dur={10} />}
          <Sfx id="whoosh_soft" at={mp.openAt} volume={0.12} dur={22} />
        </>
      )}
    </Backdrop>
  )
}

/** Where to draw a capture (its x, y) so the card in it is centred on `cx` with its top at `top`, at scale `k`. */
const put = (body: Rect, { cx, top, k }: { cx: number; top: number; k: number }) => ({ x: cx - (body.x + body.w / 2) * k, y: top - body.y * k, k })

/** Ease-out that starts moving (for a slow push straight after a lift). */
const easeOutSoft = (u: number) => u * (2 - u) * 0.85 + u * 0.15

/**
 * Where a card is: landing in the corner, lifting to the reading place,
 * pushing in over `push` (eased), then -- if `drift` -- creeping closer
 * around a focal point (card image px) until `drift.until`.
 */
function pose(
  f: number,
  corner: { x: number; y: number },
  cornerK: number,
  read: { x: number; y: number; k: number },
  to: { x: number; y: number; k: number },
  lift: readonly [number, number],
  push: readonly [number, number],
  ease: (u: number) => number,
  drift?: { until: number; by: number; at: { x: number; y: number } },
) {
  const e = prog(f, lift[0], lift[1] - lift[0], glide)
  // k in log space so the growth feels even
  const k0 = Math.exp(Math.log(cornerK) + (Math.log(read.k) - Math.log(cornerK)) * e)
  let x = corner.x + (read.x - corner.x) * e
  let y = corner.y + (read.y - corner.y) * e
  let k = k0
  if (f > lift[1]) {
    const p = track(f, [[push[0], 0], [push[1], 1]], ease)
    x = read.x + (to.x - read.x) * p
    y = read.y + (to.y - read.y) * p
    k = read.k + (to.k - read.k) * p
  }
  if (drift && f > push[1]) {
    const d = 1 + drift.by * track(f, [[push[1], 0], [drift.until, 1]], (u) => u)
    x -= drift.at.x * k * (d - 1)
    y -= drift.at.y * k * (d - 1)
    k *= d
  }
  return { x, y, k, lift: e }
}

/**
 * The Mail window, fading and focusing in over the desk. At `openAt` the
 * draft opens under Ana's email by a focus pull: the window goes soft, the
 * finished turn gives way to the drafted capture only while both are out of
 * focus (no ghosted text over text), then it sharpens on the open draft.
 *
 * Where the camera is out far enough to hold her email and the box Sam types
 * in, a sliver of the list of messages comes in at the left. It is covered in
 * the pane's own dark, rather than end in lines cut through.
 */
const Mail: React.FC<{
  layers: Array<{ source: { still: string } | { seq: Seq }; from?: number; to?: number; fade?: number }>
  cam: CamKey[]
  w: number
  h: number
  xf: number
  openAt: number
  openDur: number
}> = ({ layers, cam, w, h, xf, openAt, openDur }) => {
  const f = useCurrentFrame()
  const half = Math.round(openDur * 0.45)
  const soft = f < openAt + half ? prog(f, openAt, half, glide) : 1 - prog(f, openAt + half, openDur - half, glide)
  const cross = prog(f, openAt + half - 1, 3, (u) => u)
  const blur = (1 - xf) * 10 + soft * 12
  const strip = mapPoint({ x: MAIL.paneX, y: 0 }, camAt(f, cam, 2880, 1800, w, h), 2880, w, h).x
  const shade = strip > 1 && (
    <div style={{ position: 'absolute', left: -2, top: 0, width: strip, height: '100%', background: 'rgb(24,25,51)' }} />
  )
  return (
    <div
      style={{
        position: 'absolute',
        inset: 0,
        opacity: xf,
        filter: blur > 0.05 ? `blur(${blur.toFixed(2)}px)` : undefined,
        transform: xf < 1 ? `scale(${0.975 + 0.025 * xf})` : undefined,
      }}
    >
      {cross < 1 && (
        <AppWindow layers={layers} w={w} h={h} cam={cam}>
          {shade}
        </AppWindow>
      )}
      {cross > 0 && (
        <AppWindow
          layers={[{ source: { still: DRAFTED } }]}
          w={w}
          h={h}
          cam={cam}
          chrome={cross >= 1}
          style={{ position: 'absolute', left: 0, top: 0, opacity: cross }}
        >
          {shade}
        </AppWindow>
      )}
    </div>
  )
}

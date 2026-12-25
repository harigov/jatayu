import type { CamKey } from '../lib/camera'
import { cornerOn, filmAt, rectOf, seqLayer, still, type Clock, type SeqMeta, type Shot, type StillMeta } from './Roll-kit'
import { PHONE, touchFrames, type Life, type PhoneShot, type TouchPt } from './Roll-phone'
import mailOpen from '../../public/shots/roll-mail/open/index.json'
import calDrag from '../../public/shots/roll-calendar/drag/index.json'
import notesFill from '../../public/shots/roll-notes/fill/index.json'
import notesTop from '../../public/shots/roll-notes/summary.json'
import filesSearch from '../../public/shots/roll-files/search/index.json'
import filesSearchTall from '../../public/shots/roll-files/search-tall/index.json'
import podPhone from '../../public/shots/mobile/podcast-playing/index.json'
import bookScroll from '../../public/shots/roll-read/book-scroll/index.json'
import letterOpen from '../../public/shots/roll-read/letter-open/index.json'
import money from '../../public/shots/roll-life/money.json'
import screentime from '../../public/shots/roll-life/screentime.json'

// The seven beats of the roll call. Each beat is a function of its context,
// all in frames local to the beat's Sequence:
//   H    the cut (the slot is halfway through its push in; settled at H + P/2)
//   P    the push's length (the carousel moves over [cut - P/2, cut + P/2])
//   out  when the slot starts to leave (the next push, or the scene's crossfade)
//   w,h  the slot's size (px), for the phone and life beats
// Paced to be followed (Dec 5 review): every app is first seen wide, whole
// enough to recognise, for about half a second before the camera moves in;
// actions play at real speed (never above 1.1x on the film, 1.4x on the
// social cut); and each ends on a legible state held ~0.5 s (film) / ~0.3 s
// (social) before `out`.
//
// What a camera moves in on is a rect the capture measured on the page (its
// sidecar), with a zoom and a margin chosen here; only the wide openings are
// typed.
//
// On the 16:10 captures, zoom 1 shows the whole width (the 1500x820 film
// slot crops the bottom); on the tall cut the narrowest view (zoom ~1.9)
// shows about half the app, so its beats frame the action from the start.

export type Ctx = { H: number; P: number; L: number; out: number; tall: boolean; w: number; h: number }
export type Sfx = {
  at: number
  file: string
  vol: number
  /** frames of it to play (20 unless told), the last `fade` of them fading */
  dur?: number
  fade?: number
}
export type Beat = {
  caption: string
  /** later phrases of the caption: word index -> frames after the cut */
  phrases?: Array<{ from: number; at: number }>
  /** a desktop window (BeatWindow) of these shots, unless `phone` or `life` is given */
  shots: Shot[]
  phone?: PhoneShot
  life?: Life
  sfx: Sfx[]
}

const M = (j: unknown) => j as SeqMeta
const S = (j: unknown) => j as StillMeta
const W = (j: { width: number; height: number }) => ({ imgW: j.width, imgH: j.height })

const CLICK = 'audio/sfx/ui_click.wav' // peak 6 frames in
const TAP = 'audio/sfx/ui_tap.wav' // peak at 0
const POP = 'audio/sfx/card_pop.wav' // peak at 1
const KEYS = 'audio/sfx/key_typing.wav' // the first key 2 frames in

/** ui_click so its peak lands on frame `at`. */
const click = (at: number, vol = 0.45): Sfx => ({ at: at - 6, file: CLICK, vol })

/**
 * A view with its left edge on `left` and its top on `top` (image px), as
 * wide as it can be without passing `right`; `in` moves it that much closer
 * from the same corner. How a camera holds between two of the app's columns,
 * so that no line of the next one is cut in half by the window's edge.
 */
const between = (left: number, right: number, top: number, imgW: number, vw: number, vh: number, closer = 1) => {
  const zoom = (imgW / (right - left)) * closer
  return { cx: left + imgW / zoom / 2, cy: top + (imgW / zoom) * (vh / vw) / 2, zoom }
}

// ------------------------------------------------------------------ 1. mail
function mail({ H, out, tall, w, h }: Ctx): Beat {
  const m = M(mailOpen)
  // film: the whole inbox from under the opening's crossfade, finishing its
  // scroll (captured 8-37); the pointer goes to Marta's thread and clicks
  // (56) at 1x; the thread opens and the camera glides onto it and holds.
  // tall: the list and the start of the reading pane; click, pan, hold.
  const press = tall ? H + 4 : H + 24
  const k: Clock = { c0: 56, at: press, rate: 1 }
  const open = press + 1
  const list = rectOf(m, 'list')
  const subject = rectOf(m, 'subject')
  const pane = rectOf(m, 'pane')
  // film: the list and the open thread, whole, from the list's own left edge
  // tall: the thread from its subject down, the pane's right edge on the frame's
  const both = (closer = 1) => between(list.x - 6, m.width, subject.y - 62, m.width, w, h, closer)
  const on = (z: number, py: number) => ({ ...cornerOn(subject, z, m.width, w, h, 0, py), cx: pane.x + pane.w - m.width / z / 2 })
  const cam: CamKey[] = tall
    ? [
        { at: 0, ...cornerOn(list, 1.95, m.width, w, h, 60, 220) },
        { at: open, ...cornerOn(list, 1.97, m.width, w, h, 54, 220) },
        { at: open + 13, ...on(2.05, 156) },
        { at: out + 10, ...on(2.07, 154) },
      ]
    : [
        { at: 0, cx: 1440, cy: 787, zoom: 1.0 },
        { at: press - 2, cx: 1400, cy: 760, zoom: 1.06 },
        { at: open + 18, ...both() },
        { at: out + 14, ...both(1.012) },
      ]
  return {
    caption: 'Read and write your mail.',
    shots: [
      {
        layers: [seqLayer('shots/roll-mail/open', m, k)],
        ...W(m),
        cam,
        pointer: { track: m.cursor!, clock: k, show: tall ? [0, open + 9] : [H + 2, open + 12] },
      },
    ],
    sfx: [click(press)],
  }
}

// -------------------------------------------------------------- 2. calendar
function calendar({ H, out, tall, w, h }: Ctx): Beat {
  const m = M(calDrag)
  // film: the whole week first; the pointer reaches the block (captured
  // 6-17), presses (18) and drags it to Wednesday morning at 1.1x while the
  // camera moves in on the week and the side panel's new time; release (51),
  // then a good half second to read it.
  // tall: the block is already lifting as the slot arrives; the rest of the
  // drag at 1.4x.
  const k: Clock = tall ? { c0: 26, at: H, rate: 1.4 } : { c0: 18, at: H + 12, rate: 1.1 }
  const press = k.at + (18 - k.c0) / k.rate
  const release = k.at + (51 - k.c0) / k.rate
  const grid = rectOf(m, 'grid')
  // the week and the pane beside it that says the new time, whole: only the
  // bar of apps down the side is left out
  const week = (closer = 1) => between(grid.x - 8, m.width, 40, m.width, w, h, closer)
  // tall: Monday to Thursday, whole; Wednesday is the block's own column
  const wed = rectOf(m, 'block')
  const days = (closer = 1) => between(grid.x, wed.x + 2 * wed.w + 2, grid.y + 120, m.width, w, h, closer)
  const cam: CamKey[] = tall
    ? [
        { at: 0, ...days(0.97) },
        { at: release + 2, ...days() },
        { at: out + 10, ...days(1.007) },
      ]
    : [
        { at: 0, cx: 1440, cy: 787, zoom: 1.0 },
        { at: press, cx: 1430, cy: 787, zoom: 1.02 },
        { at: release + 4, ...week() },
        { at: out + 14, ...week(1.007) },
      ]
  return {
    caption: 'Plan your days on a real calendar.',
    shots: [
      {
        layers: [seqLayer('shots/roll-calendar/drag', m, k)],
        ...W(m),
        cam,
        pointer: { track: m.cursor!, clock: k, show: [tall ? H - 5 : press - 12, release + (tall ? 6 : 10)], cut: 55 },
      },
    ],
    // (the tall press happens under the push: only the drop is heard)
    sfx: [...(tall ? [] : [click(press, 0.4)]), { at: Math.round(release), file: TAP, vol: 0.3 }],
  }
}

// ----------------------------------------------------------------- 3. notes
function notes({ H, out, tall, w, h }: Ctx): Beat {
  const m = M(notesFill)
  // The meeting note's draft ("Writing the summary…") is seen whole; the
  // summary lands in one write (captured 18; a short dissolve is honest);
  // then the camera moves in on it and it holds to be read (the capture's
  // later scroll is left out: a still page reads better in 2.4 s).
  const swap = tall ? H + 8 : H + 12
  const d = 4
  const pre: Clock = { c0: 17, at: swap, rate: 1 }
  const post: Clock = { c0: 18, at: swap, rate: 1 } // captured 18-27 are one still frame
  // (measured at the top of the note, where the sequence starts: by its end
  // it has scrolled)
  const title = rectOf(S(notesTop), 'title')
  const cam: CamKey[] = tall
    ? [
        { at: 0, ...cornerOn(title, 2.0, m.width, w, h, 130, 200) },
        { at: out + 10, ...cornerOn(title, 2.06, m.width, w, h, 115, 196) },
      ]
    : [
        { at: 0, cx: 1440, cy: 787, zoom: 1.0 },
        { at: swap + 2, cx: 1460, cy: 787, zoom: 1.03 },
        { at: swap + 22, ...cornerOn(title, 1.55, m.width, w, h, 250, 60) },
        { at: out + 14, ...cornerOn(title, 1.6, m.width, w, h, 236, 50) },
      ]
  return {
    caption: 'Notes from your meetings, written for you.',
    shots: [
      {
        layers: [
          seqLayer('shots/roll-notes/fill', m, pre, { to: swap + d, last: 17 }),
          seqLayer('shots/roll-notes/fill', m, post, { from: swap, fade: d, first: 18, last: 27 }),
        ],
        ...W(m),
        cam,
      },
    ],
    sfx: [{ at: swap - 1, file: POP, vol: 0.22 }],
  }
}

// ----------------------------------------------------------------- 4. files
function files({ H, out, tall, w, h }: Ctx): Beat {
  // Sam's folder; a word is typed into the search at 1x (captured 4-16, a
  // letter every three frames), Enter (20), and the manuscript comes up with
  // the line the word is in (27), a third of a second after the last letter,
  // as long as the app waits before it looks. The camera goes in on the field
  // and the line together; then the film underlines the word on the page.
  // film: the folder whole as it arrives, and the typing seen from there.
  // tall: a narrower window (its own capture), close from the start, the word
  // written by the cut.
  // Both windows are smaller than the other beats' (1240 and 720 wide), or the
  // field and the line would stand too far apart to be read together, and shot
  // at 3x, because the camera ends nearer than anywhere else in the scene.
  const m = M(tall ? filesSearchTall : filesSearch)
  const k: Clock = tall ? { c0: 16, at: H - 3, rate: 1.4 } : { c0: 4, at: H + 7, rate: 1.1 }
  const typed = filmAt(k, 4)
  const found = Math.ceil(filmAt(k, 27))
  const pane = rectOf(m, 'pane')
  const bar = rectOf(m, 'bar')
  // From the page's own edge to a little past the search field's end, short of
  // the clock and the buttons, which stay out of it whole. Always from the top
  // of the window: aimed above it, a camera stops there, so the field keeps its
  // head on the way in.
  const px = m.width / (tall ? 720 : 1240)
  const right = bar.x + bar.w + (tall ? 6 : 40) * px
  const whole = { cx: m.width / 2, cy: 0, zoom: 1 }
  const answer = (closer = 1) => ({ ...between(pane.x - 2 * px, right, 0, m.width, w, h, closer), cy: 0 })
  const cam: CamKey[] = tall
    ? [
        { at: 0, ...answer() },
        { at: out + 10, ...answer(1.005) },
      ]
    : [
        { at: 0, ...whole },
        { at: H + 11, ...whole },
        { at: found + 3, ...answer() },
        { at: out + 14, ...answer(1.005) },
      ]
  return {
    caption: tall ? 'Keep your files, and search\ninside your documents.' : 'Keep your files, and search inside your documents.',
    shots: [
      {
        layers: [seqLayer(tall ? 'shots/roll-files/search-tall' : 'shots/roll-files/search', m, k)],
        ...W(m),
        cam,
        underline: { rect: rectOf(m, 'word'), at: found + (tall ? 2 : 5), dur: tall ? 6 : 9 },
      },
    ],
    // the keys, to the Enter
    sfx: [
      { at: Math.round(typed) - 2, file: KEYS, vol: tall ? 0.2 : 0.28, dur: Math.round(18 / k.rate), fade: 4 },
      { at: found - 1, file: POP, vol: 0.2 },
    ],
  }
}

// --------------------------------------------------------------- 5. podcast
function podcast({ H, out, tall, w, h }: Ctx): Beat {
  const m = M(podPhone) as SeqMeta & { touch: TouchPt[] }
  // On the phone: Lantern plays on the player page; a fingertip presses the
  // scrubber's thumb (captured 14), drags it from 12:40 to 18:40 and lifts
  // (40); it plays on. Film: the whole phone first, then it glides closer
  // before the finger lands (1.1x), its top staying under the caption and its
  // foot leaving the frame. Tall: the phone is large from the start (1.4x),
  // low enough for "Phone app coming soon" between the caption and its top.
  const rate = tall ? 1.4 : 1.1
  const k: Clock = { c0: 14, at: tall ? H + 2 : H + 26, rate }
  const touch = { track: m.touch, clock: k }
  const { press } = touchFrames(touch)
  // placed by its top edge, `y` px down the slot, clear of the caption
  const cx = w / 2
  const top = (y: number, s: number) => ({ s, x: cx, y: y + (PHONE.h * s) / 2 })
  const place = tall
    ? [
        { at: 0, ...top(84, 1.35) },
        { at: out + 10, ...top(84, 1.38) },
      ]
    : [
        { at: 0, s: 0.9, x: cx, y: h / 2 },
        { at: H + 12, s: 0.92, x: cx, y: h / 2 },
        { at: H + 28, ...top(-10, 1.2) },
        { at: out + 14, ...top(-10, 1.23) },
      ]
  return {
    caption: 'Listen to podcasts.',
    shots: [],
    phone: {
      screen: { seq: { dir: 'shots/mobile/podcast-playing', frames: m.frames, ext: m.ext }, clock: k },
      place,
      touch,
    },
    sfx: [{ at: Math.round(press), file: TAP, vol: 0.22 }],
  }
}

// ------------------------------------------------------------------ 6. read
function read({ H, out, tall, w, h }: Ctx): Beat {
  const b = M(bookScroll)
  const l = M(letterOpen)
  // The novel in the reader, whole and mid-scroll as the slot arrives (1.2x
  // film, 1.5x tall): the scroll, which slows to its end by captured 45, comes
  // to rest as the window does (H + P/2), and the page stands still for half a
  // second (tall: seven frames). Then a dissolve to Feed's newsletters, where...
  const cutAt = tall ? H + 15 : H + 27
  const book: Clock = tall ? { c0: 10, at: H - 15, rate: 1.5 } : { c0: 8, at: H - 17, rate: 1.2 }
  const end = out + 16
  const column = rectOf(b, 'column')
  const page = column.x + column.w / 2
  const story = rectOf(l, 'story')
  if (tall) {
    // ...the issue is already open, its drawing on top (captured 22-38 are one frame)
    const lk: Clock = { c0: 24, at: cutAt, rate: 1 }
    return {
      caption: 'Read books and newsletters.',
      shots: [
        {
          layers: [seqLayer('shots/roll-read/book-scroll', b, book)],
          ...W(b),
          cam: [
            { at: 0, cx: page, cy: 840, zoom: 2.0 },
            { at: cutAt + 4, cx: page, cy: 840, zoom: 2.06 },
          ],
          range: [-Infinity, cutAt],
        },
        {
          layers: [seqLayer('shots/roll-read/letter-open', l, lk, { last: 38 })],
          ...W(l),
          cam: [
            { at: cutAt, ...cornerOn(story, 2.04, l.width, w, h, 4, 12) },
            { at: end, ...cornerOn(story, 2.07, l.width, w, h, -7, 8) },
          ],
          range: [cutAt, Infinity],
          dissolve: 4,
        },
      ],
      sfx: [],
    }
  }
  // ...film: the list of letters, whole; the pointer goes to one and opens it
  // at 1x (press 21); the camera glides onto the issue and its drawing and
  // holds (before the issue's own scroll at captured 39).
  const press = cutAt + 14
  // the open book, its pane edge to edge under the app's own bar: the camera is
  // there as the page comes to rest, on whole lines
  const reader = rectOf(b, 'reader')
  const open = (closer = 1) => between(reader.x - 2, reader.x + reader.w, 80, b.width, w, h, closer)
  // the letters and the open issue, whole, from under the pane's row of buttons
  const issue = (closer = 1) => between(rectOf(l, 'list').x - 6, l.width, story.y - 4, l.width, w, h, closer)
  const lk: Clock = { c0: 21, at: press, rate: 1 }
  return {
    caption: 'Read books and newsletters.',
    shots: [
      {
        layers: [seqLayer('shots/roll-read/book-scroll', b, book)],
        ...W(b),
        cam: [
          { at: 0, cx: 1440, cy: 787, zoom: 1.0 },
          { at: H + 16, ...open() },
          { at: cutAt + 6, ...open(1.006) },
        ],
        range: [-Infinity, cutAt],
      },
      {
        layers: [seqLayer('shots/roll-read/letter-open', l, lk, { last: 38 })],
        ...W(l),
        cam: [
          { at: cutAt, cx: 1440, cy: 787, zoom: 1.0 },
          { at: press + 1, cx: 1420, cy: 800, zoom: 1.04 },
          { at: press + 17, ...issue() },
          { at: end, ...issue(1.012) },
        ],
        pointer: { track: l.cursor!, clock: lk, show: [cutAt + 3, press + 10], cut: 31 },
        range: [cutAt, Infinity],
        dissolve: 6,
      },
    ],
    sfx: [click(press)],
  }
}

// ------------------------------------------------------------------ 7. life
function life({ H, out, tall, w, h }: Ctx): Beat {
  // tall: one line per glance
  const caption = tall ? 'Track your health,\nyour money,\nyour screen time.' : 'Track your health, your money, your screen time.'
  // words: Track(0) your(1) health,(2) your(3) money,(4) your(5) screen(6) time.(7)
  // Health arrives on the phone with the push; then Money and Screen time,
  // desktop windows, slide out from behind it one after the other, each
  // named as it comes; all three hold into the crossfade.
  const end = out + 16
  // Each window leads with its painted card: the card's top left corner just
  // inside the part of the window the phone leaves in view (`tuck` is what of
  // its width the phone covers on the left).
  const card = (path: string, meta: StillMeta, rect: string, zoom: number, cw: number, ch: number, tuck = 0): Shot => {
    const key = (z: number) => cornerOn(rectOf(meta, rect), z, meta.width, cw, ch, 34 + (tuck / cw) * (meta.width / z), 34)
    return {
      layers: [still(path)],
      ...W(meta),
      cam: [
        { at: 0, ...key(zoom) },
        { at: end, ...key(zoom * 1.03) },
      ],
    }
  }
  const health = { still: 'shots/mobile/health.png' }
  if (tall) {
    // the phone arrives centred, then moves left as the windows fan out to
    // its right, stacked (their left edges tucked behind it)
    const s = 1.1
    const pw = (PHONE.w * s) / 2
    const left = pw - 28 // phone: 32 px from the frame's edge (the slot starts 60 px in)
    const cw = 711
    const ch = 444
    const tuck = 150 // the phone stands over this much of each card's left
    const gx = left + pw - tuck + cw / 2
    const py = h / 2 + 80
    const money0 = H + 5
    const screen0 = H + 13
    return {
      caption,
      phrases: [
        { from: 3, at: money0 - H - 1 },
        { from: 5, at: screen0 - H - 1 },
      ],
      shots: [],
      life: {
        phone: {
          screen: health,
          place: [
            { at: 0, s, x: w / 2, y: py },
            { at: H + 4, s, x: w / 2, y: py },
            { at: H + 18, s, x: left, y: py },
            { at: end, s: s * 1.01, x: left, y: py },
          ],
        },
        cards: [
          { shot: card('shots/roll-life/money.png', S(money), 'worth', 1.6, cw, ch, tuck), w: cw, h: ch, at: money0, dur: 16, from: { x: w / 2, y: py, s: 0.85 }, to: { x: gx, y: py - ch / 2 - 18 } },
          { shot: card('shots/roll-life/screentime.png', S(screentime), 'glance', 1.6, cw, ch, tuck), w: cw, h: ch, at: screen0, dur: 16, from: { x: w / 2, y: py, s: 0.85 }, to: { x: gx, y: py + ch / 2 + 18 } },
        ],
        end,
        grow: 1.02,
      },
      sfx: [
        { at: money0, file: TAP, vol: 0.16 },
        { at: screen0, file: TAP, vol: 0.16 },
      ],
    }
  }
  // film: the phone centred in front, Money behind it to the left and Screen
  // time to the right, each tucked 90 px behind the phone
  const s = 0.88
  const pw = (PHONE.w * s) / 2
  const cw = 800
  const ch = 500
  const tuck = 90
  const dx = pw + cw / 2 - tuck
  const money0 = H + 16
  const screen0 = H + 32
  return {
    caption,
    phrases: [
      { from: 3, at: money0 - H - 2 },
      { from: 5, at: screen0 - H - 2 },
    ],
    shots: [],
    life: {
      phone: {
        screen: health,
        place: [
          { at: 0, s, x: w / 2, y: h / 2 },
          { at: end, s: s * 1.02, x: w / 2, y: h / 2 - 4 },
        ],
      },
      cards: [
        { shot: card('shots/roll-life/money.png', S(money), 'worth', 1.6, cw, ch), w: cw, h: ch, at: money0, dur: 20, from: { x: w / 2, y: h / 2, s: 0.86 }, to: { x: w / 2 - dx, y: h / 2 } },
        { shot: card('shots/roll-life/screentime.png', S(screentime), 'glance', 1.35, cw, ch, tuck), w: cw, h: ch, at: screen0, dur: 20, from: { x: w / 2, y: h / 2, s: 0.86 }, to: { x: w / 2 + dx, y: h / 2 } },
      ],
      end,
      grow: 1.03,
    },
    sfx: [
      { at: money0, file: TAP, vol: 0.16 },
      { at: screen0, file: TAP, vol: 0.16 },
    ],
  }
}

export const BEATS = [mail, calendar, notes, files, podcast, read, life]

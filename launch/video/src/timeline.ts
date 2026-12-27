// The film's timeline: scene lengths and the frames (relative to each scene's
// start) where voice lines begin, for the 16:9 film and the 9:16 social cut.
// Single source of truth for the scenes, the music ducking and subtitles.
//
// Scenes are joined with TransitionSeries crossfades of XFADE frames, so the
// absolute start of scene n is sum(durations before n) - n * XFADE.

import manifest from '../public/audio/manifest.json'
import { FPS } from './theme'

export const XFADE = 24

type VoId = keyof typeof manifest.vo
/**
 * `trim`: play only the first N frames of the clip (fade the last 4).
 * `over`: burn its subtitle in above the picture, where what it is about sits
 * at the foot of the frame.
 */
export type VoCue = { id: VoId; at: number; phone?: boolean; speaker?: boolean; trim?: number; over?: boolean }

export const voFrames = (id: VoId, phone = false, speaker = false) => {
  const v = manifest.vo[id] as { duration: number }
  const p = manifest.podcast as { speaker_duration: number }
  const d = speaker && id === 'p01_podcast' ? p.speaker_duration : v.duration
  void phone
  return Math.ceil(d * FPS)
}
export const voFile = (id: VoId, phone = false, speaker = false) => {
  const v = manifest.vo[id] as { file: string; phone_file?: string }
  if (speaker && id === 'p01_podcast') return `audio/${(manifest.podcast as { speaker_file: string }).speaker_file}`
  return `audio/${phone && v.phone_file ? v.phone_file : v.file}`
}

export type SceneId =
  | 'open'
  | 'roll'
  | 'turn'
  | 'sunday'
  | 'monday'
  | 'browser'
  | 'tablet'
  | 'health'
  | 'keyboard'
  | 'thursday'
  | 'friday'
  | 'home'
  | 'close'

export type SceneSpec = { id: SceneId; duration: number; vo: VoCue[]; marks?: Record<string, number> }

// ---------------------------------------------------------------- film (16:9)
// Storyboard v4 (Dec 26): one week, on every screen. Slower than v3 all
// through (the review of v3: "slightly faster, which makes it odd"): longer
// crossfades, longer camera moves, and a rest between one move and the next.
// How long a move, a caption and a hold are is in `pace.ts` and `DESIGN.md`.
export const FILM: SceneSpec[] = [
  // Opens on "Introducing Jatayu" (introIn..introOut), then the morning brief.
  { id: 'open', duration: 395, vo: [{ id: 'j01_morning', at: 158 }], marks: { introIn: 10, introOut: 136, homeIn: 124, titleIn: -1 } },
  // Three beats: mail, the week, and what is tracked, which is held longest.
  { id: 'roll', duration: 382, vo: [], marks: { lead: 14, first: 121, beat: 103 } },
  { id: 'turn', duration: 296, vo: [], marks: { line1: 48, line2: 176 } },
  {
    id: 'sunday',
    duration: 484,
    vo: [
      { id: 'j02_weekly', at: 24 },
      { id: 's01_keepfree', at: 312 },
    ],
    marks: { blockLands: 386 },
  },
  {
    // On the phone. "...and people love to say the Stoics were all about
    // control" (cut after 'control'), and Sam asks.
    id: 'monday',
    duration: 740,
    vo: [
      { id: 'p01_podcast', at: 14, speaker: true, trim: 102 },
      { id: 's02_stoics', at: 160 },
      { id: 'j03_seneca', at: 262 },
      { id: 's03_bringup', at: 518 },
      { id: 'j04_added', at: 616 },
    ],
    marks: { caption: 18, voiceStart: 126, push: 164, journalFlashIn: 396, journalFlashOut: 604, cardAdded: 614 },
  },
  // In a web browser, Jatayu's side panel beside a swimming pool's page.
  { id: 'browser', duration: 388, vo: [], marks: { caption: 18, look: 56, typeStart: 112, send: 192, replyStart: 218, replied: 264 } },
  // On the iPad, beside The Hound of the Baskervilles.
  { id: 'tablet', duration: 384, vo: [], marks: { caption: 18, typeStart: 80, send: 158, push: 173, replyStart: 224, replied: 254 } },
  // Wednesday morning: the last set of a workout, done on the phone, and Health
  // on the computer beside it, where what was trained lights up on the body.
  { id: 'health', duration: 390, vo: [], marks: { caption: 18, done: 84, effort: 118, finish: 148, logged: 163, lit: 222, line2: 252 } },
  // Jatayu's own keyboard, in a messaging app on the phone.
  {
    id: 'keyboard',
    duration: 384,
    vo: [{ id: 's05_friday', at: 136 }],
    marks: { caption: 18, ask: 72, stop: 194, answer: 208, insert: 266, send: 304 },
  },
  // On the computer, over a drawing program. `mail: -1`: no email beat.
  { id: 'thursday', duration: 476, vo: [], marks: { card: 0, cardLands: 50, line1: 128, record: 246, notes: 262, line2: 300, mail: -1 } },
  {
    id: 'friday',
    duration: 1040,
    vo: [
      { id: 'j05_call', at: 340, phone: true },
      { id: 's04_yes', at: 634 },
      { id: 'j06_approve', at: 692, phone: true },
    ],
    // `send`: the request is sent, the camera goes in to it, and the answer is
    // held until `walk`. The call is answered into Jatayu's phone app. `near`:
    // the phone comes close, and is still before `card`, when the approval
    // lands as Jatayu says "You'll need to approve that on screen."; `sent`:
    // the card has become its one line; `back`: the phone returns to stand
    // whole, where the next scene begins.
    marks: { send: 42, walk: 244, accept: 328, near: 632, card: 726, tap: 866, sent: 881, back: 904, caption: 936 },
  },
  // One computer at home, every screen open on it, and one lock for them all.
  { id: 'home', duration: 640, vo: [], marks: { away: 30, line1: 176, box: 278, line2: 326, lock: 466, line3: 490 } },
  // The end card: three pillars (an encrypted vault, free and open source,
  // fully local if you want it) and the platforms as icons. The music's last
  // chord lands on `cardIn` and rings to the end (scripts/music-fit.mjs).
  { id: 'close', duration: 410, vo: [], marks: { tagIn: 14, cardIn: 156 } },
]

// ------------------------------------------------------- social cut (9:16)
// Still v3's lengths: this cut is made again once the film itself is agreed.
export const SOCIAL: SceneSpec[] = [
  { id: 'open', duration: 315, vo: [{ id: 'j01_morning', at: 107 }], marks: { introIn: 4, introOut: 99, homeIn: 93, titleIn: -1 } },
  { id: 'roll', duration: 270, vo: [], marks: { lead: 6, beat: 36 } },
  { id: 'turn', duration: 120, vo: [], marks: { line1: 12, line2: 50 } },
  {
    id: 'monday',
    duration: 484,
    vo: [
      // "...and people love to say the Stoics were all about control—" (cut after 'control', 3.3 s)
      { id: 'p01_podcast', at: 4, speaker: true, trim: 102 },
      { id: 's02_stoics', at: 122 },
      { id: 'j03_seneca', at: 212 },
    ],
    marks: { voiceStart: 110, journalFlashIn: 338, journalFlashOut: 430 },
  },
  { id: 'tablet', duration: 195, vo: [], marks: { typeStart: 16, send: 60, replyStart: 74, replied: 130 } },
  { id: 'thursday', duration: 235, vo: [], marks: { card: 0, notes: 125, mail: -1 } },
  {
    id: 'friday',
    duration: 614,
    vo: [
      { id: 'j05_call', at: 60, phone: true },
      { id: 's04_yes', at: 354 },
      { id: 'j06_approve', at: 412, phone: true, over: true },
    ],
    marks: { walk: -1, ring: 0, accept: 48, card: 446, aside: 448, tap: 549, sent: 564, caption: 544 },
  },
  { id: 'close', duration: 320, vo: [], marks: { tagIn: 10, cardIn: 118 } },
]

export const total = (specs: SceneSpec[]) => specs.reduce((a, s) => a + s.duration, 0) - (specs.length - 1) * XFADE

/** Absolute start frame of each scene. */
export const starts = (specs: SceneSpec[]) => {
  const out: Record<string, number> = {}
  let t = 0
  for (const s of specs) {
    out[s.id] = t
    t += s.duration - XFADE
  }
  return out
}

/** All voice cues in absolute frames (for ducking and subtitles). */
export const absoluteVo = (specs: SceneSpec[]) => {
  const st = starts(specs)
  return specs.flatMap((s) =>
    s.vo.map((c) => ({ ...c, scene: s.id, start: st[s.id] + c.at, end: st[s.id] + c.at + (c.trim ?? voFrames(c.id, c.phone, c.speaker)) })),
  )
}

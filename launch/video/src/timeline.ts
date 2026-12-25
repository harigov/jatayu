// The film's timeline: scene lengths and the frames (relative to each scene's
// start) where voice lines begin, for the 16:9 film and the 9:16 social cut.
// Single source of truth for the scenes, the music ducking and subtitles.
//
// Scenes are joined with TransitionSeries crossfades of XFADE frames, so the
// absolute start of scene n is sum(durations before n) - n * XFADE.

import manifest from '../public/audio/manifest.json'
import { FPS } from './theme'

export const XFADE = 16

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
  | 'tuesday'
  | 'thursday'
  | 'friday'
  | 'private'
  | 'close'

export type SceneSpec = { id: SceneId; duration: number; vo: VoCue[]; marks?: Record<string, number> }

// ---------------------------------------------------------------- film (16:9)
// Paced for reading (Dec 5 review: "moves too fast"): voice lines keep their
// natural speed, the breaths between them, the holds on finished states and
// the roll call's beats are about a fifth longer than the first cut.
export const FILM: SceneSpec[] = [
  // Opens on "Introducing Jatayu" (introIn..introOut), then the morning brief.
  { id: 'open', duration: 390, vo: [{ id: 'j01_morning', at: 150 }], marks: { introIn: 8, introOut: 128, homeIn: 120, titleIn: -1 } },
  // 7 apps x 72 frames (2.4 s), 12 lead, 18 tail. Beat i starts at 12 + i*72.
  { id: 'roll', duration: 534, vo: [], marks: { lead: 12, beat: 72 } },
  { id: 'turn', duration: 215, vo: [], marks: { line1: 26, line2: 92 } },
  {
    id: 'sunday',
    duration: 560,
    vo: [
      { id: 'j02_weekly', at: 20 },
      { id: 's01_keepfree', at: 400 },
    ],
    marks: { blockLands: 478 },
  },
  {
    id: 'monday',
    duration: 874,
    vo: [
      { id: 'p01_podcast', at: 10, speaker: true },
      { id: 's02_stoics', at: 300 },
      { id: 'j03_seneca', at: 392 },
      { id: 's03_bringup', at: 646 },
      { id: 'j04_added', at: 744 },
    ],
    // voice mode starts (episode pauses) just after the podcast's cut
    marks: { voiceStart: 263, journalFlashIn: 534, journalFlashOut: 630, cardAdded: 746 },
  },
  { id: 'tuesday', duration: 270, vo: [], marks: { typeStart: 40, replyStart: 120 } },
  { id: 'thursday', duration: 674, vo: [], marks: { card: 0, notes: 189, mail: 359 } },
  {
    id: 'friday',
    duration: 925,
    vo: [
      { id: 'j05_call', at: 303, phone: true },
      { id: 's04_yes', at: 597 },
      { id: 'j06_approve', at: 655, phone: true },
    ],
    // `send`: the request is sent, and the camera goes in to it: it and its
    // answer are held, big enough to read, until `walk`.
    // The call is answered into Jatayu's phone app. `card`: the approval lands
    // in the chat as Jatayu says "You'll need to approve that on screen.";
    // `aside`: the phone moves over and closer, so the draft is read before
    // the tap; `sent`: the card has become its one line.
    marks: { send: 42, walk: 205, ring: 230, accept: 290, card: 689, aside: 715, tap: 820, sent: 840, caption: 835 },
  },
  { id: 'private', duration: 310, vo: [], marks: { lockClick: 28, line1: 48, line2: 128, line3: 190 } },
  // The end card: three pillars (an encrypted vault, free and open source,
  // fully local if you want it) and the platforms as icons. The music's last
  // chord lands on `cardIn` and rings to the end (scripts/music-fit.mjs).
  { id: 'close', duration: 350, vo: [], marks: { tagIn: 16, cardIn: 130 } },
]

// ------------------------------------------------------- social cut (9:16)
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
  { id: 'tuesday', duration: 195, vo: [], marks: { typeStart: 16, replyStart: 74 } },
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

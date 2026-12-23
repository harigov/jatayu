// The browser mock's answers about how the owner spoke in one meeting, and how
// the check of the eloquence scores is going. Answers what
// `domains/speaking.rs` and `domains/eloquence.rs` do, over the mock's
// meetings and some older ones it makes up for the check to have something to
// score.

import { mockRaiseChange } from './mock-jobs'
import {
  mockAddPastMeeting,
  mockGetTranscript,
  mockMeetingSettings,
  mockTrustEloquence,
} from './mock-meetings'
import { MOCK_TALK_NOTE } from './mock-growth'
import { VaultError } from '../types'
import type {
  Eloquence,
  EloquenceCheckView,
  EloquenceReport,
  MeetingSpeaking,
  Observation,
} from '../types'

export const MOCK_SPEAKING_COMMANDS: ReadonlySet<string> = new Set([
  'meeting_speaking',
  'leave_meeting_out',
  'transcript_note',
  'score_eloquence',
  'eloquence_check',
  'start_eloquence_check',
  'rate_eloquence',
  'trust_eloquence',
])

/** How long the mock takes over one meeting of the check. */
const SCORING_MS = 150

const RUBRIC = 1

const PAST_TITLES = [
  'Planning with Petra',
  'Weekly sync',
  '1:1 with Sam',
  'Hiring loop debrief',
  'Roadmap review',
  'Customer call',
  'Design critique',
  'Budget check-in',
  'Incident review',
  'Offsite planning',
  'Partner catch-up',
  'Launch readiness',
  'Retro',
]

/** What the model makes of each, the same every time: the made-up meetings
 *  differ enough for the check to pass when rated in this order. */
export const OVERALL = [6.5, 4.5, 7, 5.5, 6, 3.5, 7.5, 5, 6.5, 4, 8, 5.5, 6, 4.5]

const day = 86_400_000

function startedAt(i: number): string {
  return new Date(Date.now() - (i + 1) * 3 * day).toISOString()
}

/** The meetings of the check, newest first: the mock's own, then the older. */
function checkMeetings() {
  return [
    { noteId: MOCK_TALK_NOTE, title: 'Design sync', startedAt: new Date().toISOString() },
    ...PAST_TITLES.map((title, i) => {
      const meeting = { noteId: `n-past-${i + 1}`, title, startedAt: startedAt(i) }
      mockAddPastMeeting(meeting.noteId, title, meeting.startedAt)
      return meeting
    }),
  ]
}

const known = (noteId: string) => noteId === MOCK_TALK_NOTE || /^n-past-\d+$/.test(noteId)
const indexOf = (noteId: string) =>
  noteId === MOCK_TALK_NOTE ? 0 : Number(noteId.slice('n-past-'.length))

const leftOut = new Set<string>()
/** Scores by meeting, each under the model that gave it. */
const scores = new Map<string, Eloquence>()
/** Scored twice for the check, as "method|note". */
const checked = new Set<string>()
const ratings = new Map<string, number>()
let running = false

function model(): string {
  return mockMeetingSettings().settings.eloquence.model?.model || 'gpt-5.1'
}

const method = () => `${model()}/rubric.${RUBRIC}`

function judge(noteId: string): Eloquence {
  const overall = OVERALL[indexOf(noteId) % OVERALL.length]!
  const area = (offset: number, quote: string, why: string) => ({
    score: Math.min(10, Math.max(1, overall + offset)),
    quote,
    why,
  })
  return {
    clarity: area(
      0.5,
      'The main thing I want to get to is the empty state.',
      'You named it first.',
    ),
    concision: area(
      -0.5,
      'So what I mean is, sort of, that we could maybe look at it.',
      'Three openings before the point.',
    ),
    structure: area(
      0,
      'Two things: what we ship, and who writes it.',
      'A listener could follow the two parts.',
    ),
    wording: area(0, 'It is a bit bare for a first screen.', 'Plain words that say what you saw.'),
    suggestion: 'Say what you want decided before you give the background.',
    model: model(),
    rubric: RUBRIC,
    judgedFrom: noteId,
    judgedAt: new Date().toISOString(),
  }
}

const trusted = () => mockMeetingSettings().settings.eloquence.trusted === method()

/** A score is kept back until its meeting is rated, or the scores are trusted. */
const rateFirst = (noteId: string) => scores.has(noteId) && !ratings.has(noteId) && !trusted()

function observation(noteId: string): Observation {
  const i = indexOf(noteId)
  const t = mockGetTranscript(noteId)!
  const value = (v: number, m: string) => ({ value: v, method: m })
  return {
    origin: { kind: 'transcript', id: t.id },
    at: t.createdAt,
    tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
    localDate: t.createdAt.slice(0, 10),
    values: {
      'meetings.pace': value(142 + ((i * 7) % 31) - (i ? 12 : 0), 'voiced.1'),
      'meetings.pauses': value(14 + (i % 5), 'voiced.1'),
      'meetings.loudness': value(-23 - (i % 4), 'speech.1'),
      'meetings.loudness_range': value(9 + (i % 3), 'speech.1'),
      'meetings.minutes': value(i ? 6 + (i % 9) : 12.4, 'voiced.1'),
      'meetings.share': value(i ? 30 + ((i * 11) % 45) : 64, 'words.1'),
    },
    context: { mic: { type: 'text', value: 'Headset microphone' } },
    projector: 1,
    originUpdatedAt: t.updatedAt,
  }
}

function speaking(noteId: string): MeetingSpeaking | null {
  const t = mockGetTranscript(noteId)
  if (!t) return null
  const scoring = mockMeetingSettings().settings.eloquence.enabled
  const out = leftOut.has(noteId)
  const held = rateFirst(noteId)
  const answer: MeetingSpeaking = {
    leftOut: out,
    eloquence: held ? null : (scores.get(noteId) ?? null),
    rateFirst: held,
    scoring,
  }
  if (out) return { ...answer, whyNone: 'You left this meeting out.' }
  if (!known(noteId)) {
    const words = t.segments
      .filter((s) => s.speaker === 0)
      .reduce((n, s) => n + s.text.split(/\s+/).filter(Boolean).length, 0)
    return { ...answer, whyNone: `You said ${words} words: 150 are needed.` }
  }
  return { ...answer, observation: observation(noteId) }
}

/** How far apart the middle pair of values are. */
function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b)
  const mid = Math.floor(sorted.length / 2)
  return sorted.length % 2 ? sorted[mid]! : (sorted[mid - 1]! + sorted[mid]!) / 2
}

/** The agreement of two orders, -1 to 1: ties share their rank. */
function agreement(a: number[], b: number[]): number | null {
  const ranks = (xs: number[]) =>
    xs.map((x) => xs.filter((y) => y < x).length + (xs.filter((y) => y === x).length - 1) / 2)
  const [ra, rb] = [ranks(a), ranks(b)]
  const mean = (a.length - 1) / 2
  let top = 0
  let va = 0
  let vb = 0
  ra.forEach((x, i) => {
    top += (x - mean) * (rb[i]! - mean)
    va += (x - mean) ** 2
    vb += (rb[i]! - mean) ** 2
  })
  return va && vb ? top / Math.sqrt(va * vb) : null
}

function report(noteIds: string[]): EloquenceReport | null {
  const scored = noteIds.filter((id) => checked.has(`${method()}|${id}`))
  const rated = scored.filter((id) => ratings.has(id))
  if (scored.length < 12 || rated.length < 12) return null
  const overall = (id: string) => OVERALL[indexOf(id) % OVERALL.length]!
  const all = scored.map(overall)
  const spread = median(all.flatMap((x, i) => all.slice(i + 1).map((y) => Math.abs(x - y))))
  const repeat = 0.5
  const agrees = agreement(
    rated.map(overall),
    rated.map((id) => ratings.get(id)!),
  )
  const shortOn: string[] = []
  if (spread < 2 * repeat) shortOn.push('Your meetings score too much alike.')
  if ((agrees ?? 0) < 0.4) shortOn.push('The order of the scores does not agree with yours.')
  return {
    meetings: scored.length,
    rated: rated.length,
    spread,
    repeat,
    agreement: agrees,
    allOneNumber: 0,
    passed: shortOn.length === 0,
    shortOn,
  }
}

/** A rating given once the score could be read is no longer blind, so it stands. */
const locked = (noteId: string) => ratings.has(noteId) && scores.has(noteId)

function view(): EloquenceCheckView {
  const meetings = checkMeetings()
  return {
    method: method(),
    meetings: meetings.map((m) => ({
      ...m,
      scored: checked.has(`${method()}|${m.noteId}`),
      own: ratings.get(m.noteId) ?? null,
      locked: locked(m.noteId),
    })),
    running,
    report: report(meetings.map((m) => m.noteId)),
    trusted: trusted(),
  }
}

function changed(noteId: string) {
  mockRaiseChange({ kind: 'transcript', op: 'updated', id: noteId, origin: 'mock-speaking' })
}

/** Score the next meeting of the check, and go on until there is none. */
function scoreNext() {
  const next = checkMeetings().find((m) => !checked.has(`${method()}|${m.noteId}`))
  if (!next) {
    running = false
    return
  }
  scores.set(next.noteId, judge(next.noteId))
  checked.add(`${method()}|${next.noteId}`)
  changed(next.noteId)
  setTimeout(scoreNext, SCORING_MS)
}

export function mockSpeaking(cmd: string, args: Record<string, unknown>): unknown {
  const noteId = typeof args.noteId === 'string' ? args.noteId : ''
  switch (cmd) {
    case 'meeting_speaking':
      return speaking(noteId)
    case 'transcript_note':
      return (
        checkMeetings().find((m) => mockGetTranscript(m.noteId)?.id === args.id)?.noteId ?? null
      )
    case 'leave_meeting_out': {
      const t = mockGetTranscript(noteId)
      if (!t) return null
      if (args.out) leftOut.add(noteId)
      else leftOut.delete(noteId)
      t.leftOut = leftOut.has(noteId)
      changed(noteId)
      return speaking(noteId)
    }
    case 'score_eloquence': {
      if (!mockGetTranscript(noteId) || !known(noteId)) {
        throw new VaultError('unusable', 'Too few of your words to score: 400 are needed.')
      }
      scores.set(noteId, judge(noteId))
      changed(noteId)
      return speaking(noteId)
    }
    case 'eloquence_check':
      return view()
    case 'start_eloquence_check':
      if (!running) {
        running = true
        setTimeout(scoreNext, SCORING_MS)
      }
      return view()
    case 'rate_eloquence': {
      const rating = args.rating as number | null
      if (
        !ratings.has(noteId) &&
        !scores.has(noteId) &&
        !checkMeetings().some((m) => m.noteId === noteId)
      ) {
        throw new VaultError('invalid', 'That meeting has no score to set a rating against.')
      }
      if (locked(noteId) && rating !== ratings.get(noteId)) {
        throw new VaultError('invalid', 'Its score has been seen, so the rating stands.')
      }
      if (rating == null) ratings.delete(noteId)
      else if (Number.isInteger(rating) && rating >= 1 && rating <= 10) ratings.set(noteId, rating)
      else throw new VaultError('invalid', 'A rating is a whole number from 1 to 10.')
      changed(noteId)
      return view()
    }
    case 'trust_eloquence': {
      const found = view()
      if (args.trusted && !found.report?.passed) {
        const why = found.report?.shortOn.join(' ') || 'Rate at least 12 meetings first.'
        throw new VaultError('unusable', why)
      }
      mockTrustEloquence(args.trusted ? method() : null)
      return view()
    }
    default:
      throw new Error(`mock-speaking does not answer ${cmd}`)
  }
}

// Words for how somebody spoke: pace, a meeting's figures, the scores for how
// well they put it, and how the check of those scores is going. Pure, so they
// can be checked without a window.

import type {
  Eloquence,
  EloquenceCheckView,
  EloquenceReport,
  EloquenceSettings,
  LLMConfig,
  Observation,
} from '../types'

/** What "wpm" stands for, for a tooltip beside it. */
export const PACE_TITLE = 'Words a minute while speaking'

/** How a meeting with no outline of its sound had its pace worked out. */
const BY_LINES = 'lines.1'

/** "142 wpm", or nothing at all when there is no pace to tell. */
export function paceLabel(pace: number | null | undefined): string | null {
  if (pace == null || !Number.isFinite(pace) || pace <= 0) return null
  return `${Math.round(pace)} wpm`
}

/** A number that may be negative, rounded, with a true minus sign. */
function signed(n: number): string {
  const r = Math.round(n)
  return r < 0 ? `−${-r}` : `${r}`
}

export interface SpeakingFigure {
  id: string
  label: string
  value: string
  /** What the value is set against, or how it was had. */
  detail?: string
  title: string
}

/** How far from the usual level still counts as the usual one, in dB. */
const AS_USUAL_DB = 2

/**
 * One meeting's figures in the order they are shown, leaving out any there is
 * nothing to say about. `usualDb` is the owner's usual level on the same
 * microphone, when that is known.
 */
export function speakingFigures(
  observation: Observation,
  usualDb?: number | null,
): SpeakingFigure[] {
  const figures: SpeakingFigure[] = []
  const add = (
    id: string,
    label: string,
    title: string,
    say: (value: number) => string,
    detail?: (value: number, method: string) => string | undefined,
  ) => {
    const had = observation.values[`meetings.${id}`]
    if (!had || !Number.isFinite(had.value)) return
    figures.push({
      id,
      label,
      value: say(had.value),
      detail: detail?.(had.value, had.method),
      title,
    })
  }
  add(
    'pace',
    'Pace',
    PACE_TITLE,
    (v) => `${Math.round(v)} wpm`,
    (_, method) => (method === BY_LINES ? 'judged by the length of your lines' : undefined),
  )
  add('pauses', 'Pauses', 'Quiet inside your own turns', (v) => `${Math.round(v)}%`)
  add(
    'loudness',
    'Loudness',
    '0 dB is the loudest a recording can hold',
    (v) => `${signed(v)} dB`,
    (v) => {
      if (usualDb == null) return undefined
      const more = Math.round(v - usualDb)
      if (Math.abs(more) <= AS_USUAL_DB) return 'as loud as usual on this microphone'
      const way = more > 0 ? 'louder' : 'quieter'
      return `${Math.abs(more)} dB ${way} than usual on this microphone`
    },
  )
  add(
    'loudness_range',
    'Range',
    'From your quiet lines to your loud ones',
    (v) => `${Math.round(v)} dB`,
  )
  add('minutes', 'Speaking', 'Time you were speaking', (v) =>
    v < 1 ? 'under a minute' : `${Math.round(v)} min`,
  )
  add('share', 'Share', 'Your share of the words', (v) =>
    Math.round(v) === 0 ? '<1%' : `${Math.round(v)}%`,
  )
  return figures
}

/** A score to one decimal at most: "7", "6.5", "6.8". */
export function scoreLabel(score: number): string {
  return String(Math.round(score * 10) / 10)
}

const AREAS = [
  ['clarity', 'Clarity'],
  ['concision', 'Concision'],
  ['structure', 'Structure'],
  ['wording', 'Word choice'],
] as const

/** The four areas of a score, in the order they are shown. */
export function scoreAreas(e: Eloquence) {
  return AREAS.map(([key, label]) => ({ key, label, ...e[key] }))
}

/** The mean of the four areas. */
export function overallScore(e: Eloquence): number {
  return (e.clarity.score + e.concision.score + e.structure.score + e.wording.score) / 4
}

/** The name scores are kept under: a model and the rubric it was given. */
export function scoreMethod(e: Pick<Eloquence, 'model' | 'rubric'>): string {
  return `${e.model}/rubric.${e.rubric}`
}

/** What the scores are, said under them; `checked` once they are trusted. */
export function opinionLine(checked: boolean): string {
  const opinion = 'These are an AI’s opinion of your words.'
  return checked ? opinion : `${opinion} They haven’t been checked against your own ratings.`
}

/** Whether two chosen models are one and the same. `null` is the assistant's. */
export function sameModel(a: LLMConfig | null | undefined, b: LLMConfig | null | undefined) {
  return (a?.model ?? '') === (b?.model ?? '') && (a?.baseUrl ?? '') === (b?.baseUrl ?? '')
}

/** What starting the check will ask of the model: two calls a meeting. */
export function checkCost(view: EloquenceCheckView): string {
  const calls = view.meetings.filter((m) => !m.scored).length * 2
  if (calls === 0) return 'Every meeting here is scored.'
  return `About ${calls} requests to your AI model, two per meeting.`
}

/** "12 of 30 scored · 5 rated". */
export function checkProgress(view: EloquenceCheckView): string {
  const scored = view.meetings.filter((m) => m.scored).length
  const rated = view.meetings.filter((m) => m.own != null).length
  return `${scored} of ${view.meetings.length} scored · ${rated} rated`
}

/** How well the order of the scores agrees with the owner's, in words. */
function agreementWords(agreement: number | null | undefined): string {
  if (agreement == null) return 'Too little to compare with your own ratings yet.'
  if (agreement >= 0.7) return 'The scores put meetings in much the order you did.'
  if (agreement >= 0.4) return 'The scores broadly agree with your order.'
  if (agreement > 0.1) return 'The scores only loosely agree with your order.'
  return 'The scores don’t agree with your order.'
}

/**
 * The report of the check, a sentence to a line. One that did not pass says
 * what it fell short on, which the vault words with the figures that matter.
 */
export function reportLines(report: EloquenceReport): string[] {
  const headline =
    `${report.passed ? 'Passed' : 'Not passed'}, on ${report.meetings} meetings, ` +
    `${report.rated} of them rated by you.`
  if (!report.passed && report.shortOn.length > 0) return [headline, ...report.shortOn]
  const lines = [
    headline,
    `One meeting differs from another by ${scoreLabel(report.spread)} points; ` +
      `the same meeting scored twice, by ${scoreLabel(report.repeat)}.`,
    agreementWords(report.agreement),
  ]
  if (report.allOneNumber > 0) {
    const percent = Math.round(report.allOneNumber * 100)
    lines.push(`In ${percent}% of meetings all four areas got the same number.`)
  }
  return lines
}

/** Why the scores cannot be put in charts yet; `null` when they can. */
export function trustBlocked(view: EloquenceCheckView): string | null {
  if (view.trusted) return null
  if (!view.method) return 'Set up an AI model in Settings → Models first.'
  if (!view.report) return 'Run the check and rate at least 12 of its meetings first.'
  return view.report.passed ? null : 'The check hasn’t passed.'
}

/** Why these settings cannot be saved, or null. A vault served by an older
 *  version has none, which stops nothing. */
export function eloquenceProblem(settings: EloquenceSettings | undefined): string | null {
  const model = settings?.model
  return model && !model.model.trim() ? 'Choose a model for scores, or use Jatayu’s.' : null
}

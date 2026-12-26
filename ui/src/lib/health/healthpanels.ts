// The rules behind Health's cards, apart from the page that draws them, so a
// card on the Health dashboard and the same card on the Overview agree about
// what it shows -- and about when it has nothing to show and stays hidden --
// and so `scripts/healthpanels.test.mjs` can check them without a page.
//
// Pure: the day and the dashboard come in as arguments, and anything that
// would need the Health store (which group a metric is in) comes in as a
// function.

import { minutesBetween, todayIso } from '../time'
import type {
  ActivityDay,
  HealthDashboard,
  HealthDay,
  Latest,
  SleepNight,
  SleepStage,
} from '../types'

/** Health's cards: the `WIDGETS` entries whose `panelHost` is 'health'. */
export type HealthPanelType =
  | 'healthGlance'
  | 'healthBody'
  | 'healthTrends'
  | 'healthInsights'
  | 'healthDoses'
  | 'healthActivity'
  | 'healthSleep'
  | 'healthVitals'
  | 'healthFood'
  | 'healthGlucose'
  | 'healthTiming'
  | 'healthLabs'
  | 'healthWorkouts'

/** The groups of metric that are readings of the body; activity and food have
 *  their own cards. */
export const READING_GROUPS: ReadonlySet<string> = new Set([
  'heart',
  'respiratory',
  'body',
  'vitals',
  'metabolic',
])

/** The most readings the card shows; "All readings" has the rest. */
export const MOST_READINGS = 8

/** A share of a goal, 0 where there is no goal to measure against. */
export function ratio(value: number, goal: number | null | undefined): number {
  return goal && goal > 0 ? value / goal : 0
}

/** Whether the day moved at all: a card of empty meters says nothing. */
export function hasActivity(act: ActivityDay | null | undefined): boolean {
  return !!act && (act.activeKcal > 0 || act.exerciseMin > 0 || act.standHours > 0 || act.steps > 0)
}

/** The night's stages in order, as the strip's proportions. */
export function sleepStrip(
  night: SleepNight | null | undefined,
): { stage: SleepStage; min: number }[] {
  return (night?.segments ?? [])
    .filter((s) => s.stage !== 'inBed')
    .map((s) => ({ stage: s.stage, min: minutesBetween(s.start, s.end) }))
    .filter((s) => s.min > 0)
}

/** Minutes in each stage, the stages that happened only: a key that lists
 *  "Asleep 0 min" lists something that did not happen. */
export function stageTotals(night: SleepNight | null | undefined): [SleepStage, number][] {
  if (!night) return []
  const plain = Math.max(0, night.asleepMin - night.coreMin - night.deepMin - night.remMin)
  const all: [SleepStage, number][] = [
    ['deep', night.deepMin],
    ['core', night.coreMin],
    ['rem', night.remMin],
    ['asleep', plain],
    ['awake', night.awakeMin],
  ]
  return all.filter(([, min]) => Math.round(min) > 0)
}

/** The latest readings that are of the body, one per tile: a blood pressure's
 *  diastolic is the second half of the systolic's tile, not a tile of its own. */
export function readingLatest(
  latest: Latest[],
  groupOf: (metric: Latest['metric']) => string | undefined,
): Latest[] {
  return latest.filter((l) => {
    const group = groupOf(l.metric)
    return !!group && READING_GROUPS.has(group) && l.metric !== 'blood_pressure_diastolic'
  })
}

/** The day's meals that have no foods yet, so no total includes them. */
export function uncounted(day: HealthDay | null | undefined): number {
  // Absent from a computer on an older version.
  return day?.nutrition.unfilled ?? 0
}

/** What is said beside a day's totals when a meal is missing from them. */
export function uncountedLine(meals: number): string {
  return meals === 1 ? '1 meal isn’t counted yet' : `${meals} meals aren’t counted yet`
}

/** Whether the totals have anything in them: a meal with its foods, or
 *  calories imported. A meal still waiting for its foods adds nothing. */
export function ateAnything(day: HealthDay | null | undefined, kcal: number): boolean {
  return !!day && (day.nutrition.meals - uncounted(day) > 0 || kcal > 0)
}

/** Whether food was written down at all, counted yet or not: what makes a day
 *  not an empty one. */
export function hasFood(day: HealthDay | null | undefined, kcal: number): boolean {
  return ateAnything(day, kcal) || uncounted(day) > 0
}

/** Whether the day has a glucose report worth a card. */
export function hasGlucose(day: HealthDay | null | undefined): boolean {
  return !!day?.glucose && day.glucose.readings > 0
}

/**
 * Whether a Health card has anything to show, so the dashboard keeps a card
 * with nothing hidden, as it always has, rather than a grid of empty boxes.
 * The ones that are always something -- the strip, the body, the trends and
 * the insights (which say why they are empty) -- are shown while the day is
 * there at all. Food is there on today too, eaten or not: its card is where
 * the first meal is logged from.
 *
 * `eatenKcal` is what the day's food adds up to (logged and imported), and
 * `groupOf` says which group a metric belongs to.
 */
export function healthPanelHasContent(
  type: HealthPanelType,
  day: HealthDay | null | undefined,
  dashboard: HealthDashboard | null | undefined,
  eatenKcal: number,
  groupOf: (metric: Latest['metric']) => string | undefined,
  today: string = todayIso(),
): boolean {
  if (!day) return false
  switch (type) {
    case 'healthGlance':
    case 'healthBody':
      return true
    case 'healthTrends':
    case 'healthInsights':
      return !!dashboard
    case 'healthDoses':
      return day.dosesDue.length > 0
    case 'healthActivity':
      return hasActivity(day.activity)
    case 'healthSleep':
      return !!day.sleep
    case 'healthVitals':
      return readingLatest(day.latest, groupOf).length > 0
    case 'healthFood':
      return day.date === today || hasFood(day, eatenKcal)
    case 'healthGlucose':
      return hasGlucose(day)
    case 'healthTiming':
      return day.alerts.length > 0
    case 'healthLabs':
      return day.labsDue.length > 0
    case 'healthWorkouts':
      return day.workouts.length > 0
  }
}

/** The cards that say something about the day itself, as against the ones
 *  that are always there: when none of these has content, the page says the
 *  day is empty. */
export const DAY_PANELS: readonly HealthPanelType[] = [
  'healthDoses',
  'healthActivity',
  'healthSleep',
  'healthVitals',
  'healthFood',
  'healthGlucose',
  'healthTiming',
  'healthLabs',
  'healthWorkouts',
]

/** Which day a card is showing, when it is not today's and the card is on a
 *  page where nobody chose the day (the Overview): "Showing 12 Nov", or null. */
export function otherDay(date: string | null | undefined, today: string): string | null {
  return date && date !== today ? date : null
}

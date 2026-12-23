// Which component draws each of the Overview store's cards.

import type { Component } from 'svelte'
import type { Widget, WidgetType } from '../../lib/boards/dashboard'
import ActivityCards from './ActivityCards.svelte'
import AreaCards from './AreaCards.svelte'
import BriefCard from './BriefCard.svelte'
import GoalProgressCard from './GoalProgressCard.svelte'
import GoingOnCard from './GoingOnCard.svelte'
import GrowthCard from './GrowthCard.svelte'
import HabitCards from './HabitCards.svelte'
import KarmaCard from './KarmaCard.svelte'
import MailCards from './MailCards.svelte'
import PeopleDueCard from './PeopleDueCard.svelte'
import PlanTomorrowCard from './PlanTomorrowCard.svelte'
import PrioritiesCard from './PrioritiesCard.svelte'
import ReadingCard from './ReadingCard.svelte'
import TallyCards from './TallyCards.svelte'
import TaskCards from './TaskCards.svelte'
import TodayEventsCard from './TodayEventsCard.svelte'
import TrackerCards from './TrackerCards.svelte'
import WeatherCard from './WeatherCard.svelte'
import WeekInWordsCard from './WeekInWordsCard.svelte'

/** A card takes the `widget`, or nothing where it reads nothing of it. */
type CardComponent = Component<{ widget: Widget }> | Component<Record<string, never>>

export const OVERVIEW_CARDS: Partial<Record<WidgetType, CardComponent>> = {
  brief: BriefCard,
  karma: KarmaCard,
  priorities: PrioritiesCard,
  growth: GrowthCard,
  todayEvents: TodayEventsCard,
  todayTasks: TaskCards,
  whatsGoingOn: GoingOnCard,
  onNow: TallyCards,
  dueToday: TallyCards,
  recordedToday: TallyCards,
  habitsToday: HabitCards,
  planTomorrow: PlanTomorrowCard,
  weather: WeatherCard,
  areaBalance: AreaCards,
  weekInWords: WeekInWordsCard,
  areaShare: AreaCards,
  neglected: AreaCards,
  goalProgress: GoalProgressCard,
  goalTally: TallyCards,
  habitStreaks: HabitCards,
  habitHeatmap: TrackerCards,
  trackerChart: TrackerCards,
  weekTasks: TaskCards,
  taskTally: TallyCards,
  topEvents: ActivityCards,
  meetingLoad: ActivityCards,
  speaking: TrackerCards,
  importantMail: MailCards,
  mailFollowUps: MailCards,
  snoozedMail: MailCards,
  topSenders: ActivityCards,
  mailVolume: ActivityCards,
  mailKinds: ActivityCards,
  inTouch: ActivityCards,
  peopleDue: PeopleDueCard,
  meetWith: ActivityCards,
  writeTo: ActivityCards,
  reading: ReadingCard,
  shelves: TallyCards,
}

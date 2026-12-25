// Which component draws each card of the Overview store: a catalogue entry
// (`lib/boards/dashboard.ts`) that no app's panel draws. The table has to
// name every one of them, so a card added to the catalogue without a
// component here does not compile. Catalogue order.
//
// A card is a component of its own, or one of a small family where the cards
// read the same things, and takes only the `widget`. What two families need
// is in `lib/cards/`.

import type { Component } from 'svelte'
import type { OverviewCardType, Widget } from '../../lib/boards/dashboard'
import ActivityCards from './ActivityCards.svelte'
import AreaCards from './AreaCards.svelte'
import BriefCard from './BriefCard.svelte'
import CustomCard from './CustomCard.svelte'
import GoalProgressCard from './GoalProgressCard.svelte'
import GoingOnCard from './GoingOnCard.svelte'
import GrowthCard from './GrowthCard.svelte'
import HabitCards from './HabitCards.svelte'
import HealthTodayCard from './HealthTodayCard.svelte'
import KarmaCard from './KarmaCard.svelte'
import MailCards from './MailCards.svelte'
import MoneyMonthCard from './MoneyMonthCard.svelte'
import PeopleDueCard from './PeopleDueCard.svelte'
import PlanTomorrowCard from './PlanTomorrowCard.svelte'
import PracticeCard from './PracticeCard.svelte'
import PrioritiesCard from './PrioritiesCard.svelte'
import ReadingCard from './ReadingCard.svelte'
import RecentNotesCard from './RecentNotesCard.svelte'
import ScreenTodayCard from './ScreenTodayCard.svelte'
import ShelfCards from './ShelfCards.svelte'
import TallyCards from './TallyCards.svelte'
import TaskCards from './TaskCards.svelte'
import TodayEventsCard from './TodayEventsCard.svelte'
import TrackerCards from './TrackerCards.svelte'
import WeatherCard from './WeatherCard.svelte'
import WeekInWordsCard from './WeekInWordsCard.svelte'
import WritingCard from './WritingCard.svelte'

/** A card takes the `widget`, or nothing where it reads nothing of it. */
type CardComponent = Component<{ widget: Widget }> | Component<Record<string, never>>

export const OVERVIEW_CARDS = {
  custom: CustomCard,
  brief: BriefCard,
  karma: KarmaCard,
  practice: PracticeCard,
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
  healthToday: HealthTodayCard,
  screenToday: ScreenTodayCard,
  reading: ReadingCard,
  moneyMonth: MoneyMonthCard,
  readingNow: ShelfCards,
  watchingNow: ShelfCards,
  playingNow: ShelfCards,
  shelves: TallyCards,
  writing: WritingCard,
  recentNotes: RecentNotesCard,
} satisfies Record<OverviewCardType, CardComponent>

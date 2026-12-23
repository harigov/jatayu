// Which component draws each of the Overview store's cards.

import type { Component } from 'svelte'
import type { Widget, WidgetType } from '../../lib/boards/dashboard'
import ActivityCards from './ActivityCards.svelte'
import BriefCard from './BriefCard.svelte'
import GoingOnCard from './GoingOnCard.svelte'
import GrowthCard from './GrowthCard.svelte'
import KarmaCard from './KarmaCard.svelte'
import MailCards from './MailCards.svelte'
import PeopleDueCard from './PeopleDueCard.svelte'
import PlanTomorrowCard from './PlanTomorrowCard.svelte'
import PrioritiesCard from './PrioritiesCard.svelte'
import ReadingCard from './ReadingCard.svelte'
import TodayEventsCard from './TodayEventsCard.svelte'
import WeatherCard from './WeatherCard.svelte'

/** A card takes the `widget`, or nothing where it reads nothing of it. */
type CardComponent = Component<{ widget: Widget }> | Component<Record<string, never>>

export const OVERVIEW_CARDS: Partial<Record<WidgetType, CardComponent>> = {
  brief: BriefCard,
  karma: KarmaCard,
  priorities: PrioritiesCard,
  growth: GrowthCard,
  todayEvents: TodayEventsCard,
  whatsGoingOn: GoingOnCard,
  planTomorrow: PlanTomorrowCard,
  weather: WeatherCard,
  topEvents: ActivityCards,
  meetingLoad: ActivityCards,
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
}

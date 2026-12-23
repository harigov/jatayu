// Which component draws each of the Overview store's cards.

import type { Component } from 'svelte'
import type { Widget, WidgetType } from '../../lib/boards/dashboard'
import ActivityCards from './ActivityCards.svelte'
import MailCards from './MailCards.svelte'
import PeopleDueCard from './PeopleDueCard.svelte'
import ReadingCard from './ReadingCard.svelte'
import TodayEventsCard from './TodayEventsCard.svelte'

export const OVERVIEW_CARDS: Partial<Record<WidgetType, Component<{ widget: Widget }>>> = {
  todayEvents: TodayEventsCard,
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

// Which component draws each of the Overview store's cards.

import type { Component } from 'svelte'
import type { Widget, WidgetType } from '../../lib/boards/dashboard'
import MailCards from './MailCards.svelte'

export const OVERVIEW_CARDS: Partial<Record<WidgetType, Component<{ widget: Widget }>>> = {
  importantMail: MailCards,
  mailFollowUps: MailCards,
  snoozedMail: MailCards,
}

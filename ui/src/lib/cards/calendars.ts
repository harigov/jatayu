// The calendar a row on a card is from.

import { overview } from '../overview/overview.svelte'

export function calendarOf(id: string) {
  return overview.calendars.find((c) => c.id === id) ?? null
}

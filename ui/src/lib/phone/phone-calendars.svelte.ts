// The calendars already on this phone, as the person chooses among them.
//
// Only an iPhone's app has any (`phone_calendars`, answered by the phone's
// shell); everywhere else `available` stays false and nothing is offered. The
// shell reads the chosen ones and sends them to the vault on every sync, so
// this is only the choosing: what is on the phone, what is checked, and the
// system's question before either. Used by setup and by Add a calendar.
// See docs/plans/iphone-calendars.md.

import { api, mobileShell } from '../api'
import { calendar } from '../calendar/calendar.svelte'
import { errorMessage } from '../errors'
import { onboarding } from '../onboarding/onboarding.svelte'
import type { CalendarInfo, PhoneCalendarChoice, PhoneCalendars } from '../types'
import { notify } from '../ui/notify.svelte'

/**
 * What is checked before the person has said anything: everything they see in
 * the phone's own calendar, except birthdays -- those are the contacts' -- and
 * a calendar that is already here another way, which would show each event
 * twice.
 */
export function firstChoice(
  offered: readonly PhoneCalendarChoice[],
  here: readonly Pick<CalendarInfo, 'name' | 'origin'>[],
): string[] {
  const named = new Set(
    here.filter((c) => c.origin.type !== 'device').map((c) => c.name.trim().toLowerCase()),
  )
  return offered
    .filter((c) => c.kind !== 'birthdays' && !named.has(c.name.trim().toLowerCase()))
    .map((c) => c.id)
}

/** The phone's calendars under the account each is from, in the phone's order. */
export function byAccount(
  offered: readonly PhoneCalendarChoice[],
): { account: string; calendars: PhoneCalendarChoice[] }[] {
  const groups = new Map<string, PhoneCalendarChoice[]>()
  for (const c of offered) groups.set(c.account, [...(groups.get(c.account) ?? []), c])
  return [...groups].map(([account, calendars]) => ({ account, calendars }))
}

export class PhoneCalendarPicker {
  status = $state<PhoneCalendars | null>(null)
  /** The ids checked now; saved by `save`. */
  checked = $state<string[]>([])
  busy = $state(false)
  error = $state<string | null>(null)
  /** Calendar was off, and choosing calendars turned it on: the row says so. */
  turnedOnCalendar = $state(false)

  /** This phone has calendars to offer. */
  get available(): boolean {
    return this.status?.available ?? false
  }
  /** How many the vault is sent already. */
  get chosen(): number {
    return this.status?.calendars.filter((c) => c.chosen).length ?? 0
  }

  /** See what is there, asking the person nothing. */
  async load(): Promise<void> {
    if (!mobileShell) return
    await this.run(() => api.phoneCalendars())
  }

  /** Show the system's question, if it was not answered yet. */
  allow(): Promise<boolean> {
    return this.run(() => api.phoneCalendarsAllow())
  }

  toggle(id: string): void {
    this.checked = this.checked.includes(id)
      ? this.checked.filter((c) => c !== id)
      : [...this.checked, id]
  }

  /** Read the checked ones from now on, and no others. True once that is
   *  kept: a calendar that could not be sent yet is tried again by every sync,
   *  and is said without holding anybody up. */
  async save(): Promise<boolean> {
    const saved = await this.run(() => api.phoneCalendarsChoose($state.snapshot(this.checked)))
    if (saved && this.chosen > 0 && onboarding.isAppOff('calendar')) {
      // Kept already: an app that stays off is not a choice that was lost.
      await onboarding.setAppOff('calendar', false).then(
        () => (this.turnedOnCalendar = true),
        () => {},
      )
    }
    if (saved) await calendar.refresh()
    if (saved && this.status?.lastError)
      notify.warn('Not every calendar was sent', { body: this.status.lastError })
    return saved
  }

  private async run(call: () => Promise<PhoneCalendars>): Promise<boolean> {
    if (this.busy) return false
    this.busy = true
    this.error = null
    try {
      this.status = await call()
      this.checked =
        this.chosen > 0
          ? this.status.calendars.filter((c) => c.chosen).map((c) => c.id)
          : firstChoice(this.status.calendars, calendar.calendars)
      return true
    } catch (e) {
      this.error = errorMessage(e)
      return false
    } finally {
      this.busy = false
    }
  }
}

// The contacts already on this phone, and whether they are added to Contacts.
//
// Only the phone app has any (`phone_contacts`, answered by the phone's
// shell); everywhere else `status` stays null and nothing is offered. The
// shell reads them and sends them to the vault on every sync, so this is only
// the switch and the system's question before it. See
// docs/plans/phone-contacts.md.

import { api, mobileShell } from '../api'
import { errorMessage } from '../errors'
import { library } from '../library/library.svelte'
import type { PhoneContactsStatus } from '../types'

export class PhoneContacts {
  status = $state<PhoneContactsStatus | null>(null)
  busy = $state(false)
  error = $state<string | null>(null)

  /** This phone has contacts to offer. */
  get available(): boolean {
    return this.status?.available ?? false
  }

  /** See where things stand, asking the person nothing. */
  async load(): Promise<void> {
    if (!mobileShell) return
    await this.run(() => api.phoneContacts())
  }

  /** Add them from now on, showing the system's question first if it was not
   *  answered yet. False when the phone would not share them. */
  async turnOn(): Promise<boolean> {
    if (!this.status) return false
    if (this.status.access === 'ask') {
      if (!(await this.run(() => api.phoneContactsAllow()))) return false
    }
    const access = this.status.access
    if (access !== 'granted' && access !== 'limited') return false
    return this.keep(true, false)
  }

  /** Stop adding them. The cards stay, unless `remove` takes out the ones
   *  nobody has touched. */
  turnOff(remove: boolean): Promise<boolean> {
    return this.keep(false, remove)
  }

  private async keep(on: boolean, remove: boolean): Promise<boolean> {
    const kept = await this.run(() => api.phoneContactsKeep(on, remove))
    if (kept) await library.changedElsewhere()
    return kept
  }

  private async run(call: () => Promise<PhoneContactsStatus>): Promise<boolean> {
    if (this.busy) return false
    this.busy = true
    this.error = null
    try {
      this.status = await call()
      return true
    } catch (e) {
      this.error = errorMessage(e)
      return false
    } finally {
      this.busy = false
    }
  }
}

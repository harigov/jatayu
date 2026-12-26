// The contacts already on this phone, and whether they are added to Contacts.
//
// Only the phone app has any (`phone_contacts`, answered by the phone's
// shell); everywhere else `status` stays null and nothing is offered. The
// shell reads them and sends them to the vault on every sync, so this is only
// the switch, the system's question before it, and somewhere for the people to
// go. One store, `phoneContacts`, for every place that offers them. See
// docs/plans/phone-contacts.md.

import { api, mobileShell } from '../api'
import { errorMessage } from '../errors'
import { CONTACT_SLUG, isContactShelf } from '../library/keepintouch'
import { library } from '../library/library.svelte'
import { onboarding } from '../onboarding/onboarding.svelte'
import type { FieldDef, FieldType, PhoneContactsStatus } from '../types'

const field = (
  key: string,
  label: string,
  fieldType: FieldType,
  placeholder = '',
  suggestions: string[] = [],
): FieldDef => ({ key, label, fieldType, placeholder, suggestions })

/** A vault whose Contacts shelf was deleted: the phone's sync will not make it
 *  again, so asking for the contacts does. The shelf as `library.rs` seeds it
 *  (`contacts_kind`). */
async function ensureShelf(): Promise<void> {
  const kinds = await api.kinds()
  if (kinds.some(isContactShelf)) return
  // The slug comes from the singular, so this one is `contact`.
  const kind = await api.newKind('Contacts', 'Contact')
  await api.saveKind({
    ...kind,
    slug: CONTACT_SLUG,
    sortOrder: kinds.length,
    icon: '\u{1f464}',
    color: '#be185d',
    source: 'none',
    verbs: { wishlist: 'To meet', active: 'In touch', done: 'Met', log: 'met' },
    fields: [
      field('relationship', 'How you know them', 'text', 'Friend, colleague, neighbor…', [
        'Family',
        'Friend',
        'Colleague',
        'Neighbor',
        'Client',
      ]),
      field('circle', 'Circle', 'text', 'Sets how often to keep in touch', [
        'Inner circle',
        'Close',
        'Occasional',
      ]),
      field('every_days', 'Or every (days)', 'number', 'Their circle’s; 0 for never'),
      field('email', 'Email', 'text'),
      field('phone', 'Telephone', 'text'),
      field('birthday', 'Birthday', 'date'),
      field('company', 'Works at', 'text'),
      field('address', 'Address', 'multiline'),
      field('url', 'Website', 'url'),
      field('aliases', 'Also known as', 'list', 'Amma\nMom'),
      field('celebrates', 'Celebrates', 'list', 'Diwali\nChristmas'),
      field('key_dates', 'Dates to remember', 'list', 'Anniversary: 2015-06-21'),
    ],
  })
}

export class PhoneContacts {
  status = $state<PhoneContactsStatus | null>(null)
  busy = $state(false)
  /** The person asked for them, and the phone is still at it. */
  adding = $state(false)
  error = $state<string | null>(null)
  /** Library was off, and asking for contacts turned it on: the row says so. */
  turnedOnLibrary = $state(false)

  /** What failed last, to be tried again. */
  #again: (() => Promise<boolean>) | null = null
  #listening = false

  /** This phone has contacts to offer. */
  get available(): boolean {
    return this.status?.available ?? false
  }

  /** See where things stand, asking the person nothing. */
  async load(): Promise<void> {
    if (!mobileShell) return
    this.listen()
    await this.run(() => api.phoneContacts())
  }

  /** Add them from now on, showing the system's question first if it was not
   *  answered yet, and turning Library on, where Contacts is. False when the
   *  phone would not share them. */
  async turnOn(): Promise<boolean> {
    if (!this.status || this.busy) return false
    // Busy from the question to the last step, so that the return from the
    // system's dialog cannot slip a second call in between.
    this.busy = true
    this.adding = true
    this.error = null
    try {
      if (this.status.access === 'ask') this.status = await api.phoneContactsAllow()
      const access = this.status.access
      if (access !== 'granted' && access !== 'limited') return false
      // Before the switch, which sends the people.
      await ensureShelf()
      this.status = await api.phoneContactsKeep(true, false)
      if (onboarding.isAppOff('library')) {
        await onboarding.setAppOff('library', false)
        this.turnedOnLibrary = true
      }
      await library.changedElsewhere()
      this.#again = null
      return true
    } catch (e) {
      this.error = errorMessage(e)
      this.#again = () => this.turnOn()
      return false
    } finally {
      this.busy = false
      this.adding = false
    }
  }

  /** Stop adding them. The cards stay, unless `remove` takes out the ones
   *  nobody has touched. */
  async turnOff(remove: boolean): Promise<boolean> {
    const kept = await this.run(() => api.phoneContactsKeep(false, remove))
    if (!kept) return false
    this.turnedOnLibrary = false
    await library.changedElsewhere()
    return true
  }

  /** "Try again": the call that failed, or, for a sync that did, another. */
  async retry(): Promise<void> {
    if (this.#again) await this.#again()
    else if (this.status?.on) await this.turnOn()
    else await this.load()
  }

  /** Back from the phone's settings, where access may have changed. */
  private listen(): void {
    if (this.#listening) return
    this.#listening = true
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible' && this.status) void this.load()
    })
  }

  private async run(call: () => Promise<PhoneContactsStatus>): Promise<boolean> {
    if (this.busy) return false
    this.busy = true
    this.error = null
    try {
      this.status = await call()
      this.#again = null
      return true
    } catch (e) {
      this.error = errorMessage(e)
      this.#again = () => this.run(call)
      return false
    } finally {
      this.busy = false
    }
  }
}

export const phoneContacts = new PhoneContacts()

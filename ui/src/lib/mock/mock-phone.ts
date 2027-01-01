// The phone shell's own half, as the mock plays it: `phone_*`.
//
// Only a phone has these (`?mobile` in the mock); a desktop's interface never
// sends them. The mock plays an Android phone, or an iPhone with `?ios`, that
// has been allowed nothing yet: turning a feature on asks for what it needs,
// which the mock then grants at once, as a person tapping "Allow" would. With
// `?phonedenied` the person comes back from each of those questions having
// allowed nothing, so what is still missing stays on the settings page, each
// with its button -- and a press of one of those buttons is allowed, as a
// person sent to the right page would. See docs/plans/phone.md.
//
// The guard counts the limits it would keep from the screen-time mock's own
// (`mockLimits`): on Android those that name an app, on an iPhone those with
// apps chosen there. On Android it lists battery among what it lacks until
// that is allowed too, as the phone does -- a suggestion the guard runs
// without, never asked for when the guard is turned on.
//
// Contacts are the same on both: turning them on asks, then puts a handful of
// made-up people in the library mock (which says how with `mockPhoneContacts`).
// `?contactslimited` is an iPhone where only some people were chosen.
//
// The phone's Health source is the computer's, which the health mock holds
// (`mock-health.ts`, which tells this file how to reach it with
// `mockPhoneComputer`, so neither imports the other's state): turning Health
// off pauses it there, turning it on resumes it, and a sync finds it paused
// and sends nothing, as the shell does. With `?nohealth` the phone has no
// health store to read, and says so in Health's own note.
//
// An iPhone records in Apple Health the session with exercise on its lock
// screen, or else the workout in Health's logger, as it goes on.

import { mockLimits } from './mock-screentime'
import type {
  KeyboardStatus,
  LoggedWorkout,
  PhoneFeature,
  PhoneFeatureName,
  PhoneCalendarChoice,
  PhoneCalendars,
  PhoneContact,
  PhoneContactsStatus,
  PhonePermission,
  PhoneStatus,
  PhoneRecording,
  Sitting,
  SiteLimit,
} from '../types'
import { VaultError } from '../types'

/** The shell's `phone_*` commands: this phone's, answered locked or not. */
export const MOCK_PHONE_SHELL_COMMANDS: ReadonlySet<string> = new Set([
  'phone_status',
  'phone_enable',
  'phone_permission',
  'phone_sync',
  'phone_health_reset',
  'phone_pick_apps',
  'phone_set_device',
  'phone_calendars',
  'phone_calendars_allow',
  'phone_calendars_choose',
  'phone_contacts',
  'phone_contacts_allow',
  'phone_contacts_keep',
  'phone_scan_code',
  'phone_set_appearance',
  'phone_microphone',
  'phone_mobile_downloads',
  'set_phone_mobile_downloads',
  'keyboard_status',
  'keyboard_setup',
  'keyboard_clear',
  'keyboard_open_settings',
  'open_app_settings',
  'phone_show_sitting',
  'phone_sitting_presses',
  'phone_workout_status',
  'set_phone_workouts',
  'phone_follow_workout',
])

/** Now, by the page's clock -- which the phone check stops at one moment, so
 *  "last synced" reads the same on every run. */
function now(): string {
  return new Date().toISOString()
}

function flag(name: string): boolean {
  return typeof location !== 'undefined' && new URLSearchParams(location.search).has(name)
}

function ios(): boolean {
  return flag('ios')
}

/** The person says no to every question the system asks. */
function denies(): boolean {
  return flag('phonedenied')
}

/** Apple Health has been connected to read, and saving workouts not asked. */
function saveUnasked(): boolean {
  return flag('saveunasked') && !saveAsked
}

/** No health store on this phone: Health Connect missing, or an iPad. */
function noHealth(): boolean {
  return flag('nohealth')
}

/** What the phone says about its health store, when it cannot be read --
 *  Health's own note, as Health Connect puts it (`Health.note`). An iPad
 *  says nothing. */
function healthNote(): string | undefined {
  return noHealth() && !ios() ? 'Health Connect is not available on this phone' : undefined
}

/** The shell's sentence for a sync that found the source paused on the
 *  computer (`phone/sync.rs`). */
const HEALTH_PAUSED = 'Paused on the computer: resume it in Health → Sources to send again'

/** The computer's half of this phone's Health source: whether it is paused
 *  there, and pausing or resuming it, as the shell asks the vault. */
export interface PhoneComputer {
  paused(sourceId: string): boolean
  setPaused(sourceId: string, paused: boolean): void
}

/** Until the health mock says how, no source is ever paused. */
let computer: PhoneComputer = { paused: () => false, setPaused: () => {} }

/** The health mock's way to the source it holds for this phone. */
export function mockPhoneComputer(hooks: PhoneComputer): void {
  computer = hooks
}

// ── The calendars on a phone ───────────────────────────────────────────

/** The vault's half: which of the phone's calendars it holds, and holding
 *  these and no others from now on. */
export interface PhoneCalendarVault {
  held(): string[]
  choose(chosen: PhoneCalendarChoice[]): void
}
let calendarVault: PhoneCalendarVault = { held: () => [], choose: () => {} }

/** The calendar mock's way to say what it holds. */
export function mockPhoneCalendars(vault: PhoneCalendarVault): void {
  calendarVault = vault
}

const PHONE_CALENDARS: Omit<PhoneCalendarChoice, 'chosen'>[] = [
  { id: 'ek-home', name: 'Family', color: '#34c759', account: 'iCloud', kind: 'own' },
  { id: 'ek-gmail', name: 'Climbing', color: '#1a73e8', account: 'Gmail', kind: 'own' },
  { id: 'ek-work', name: 'Calendar', color: '#0f6cbd', account: 'Exchange', kind: 'own' },
  {
    id: 'ek-hol',
    name: 'US Holidays',
    color: '#ff9500',
    account: 'Subscribed',
    kind: 'subscribed',
  },
  { id: 'ek-bday', name: 'Birthdays', color: '#8e8e93', account: 'Other', kind: 'birthdays' },
]
let calendarAccess: PhoneCalendars['access'] = 'ask'

function calendarsNow(): PhoneCalendars {
  const held = calendarVault.held()
  return {
    access: calendarAccess,
    calendars:
      calendarAccess === 'granted'
        ? PHONE_CALENDARS.map((c) => ({ ...c, chosen: held.includes(c.id) }))
        : [],
    ...(held.length > 0 ? { lastAt: now() } : {}),
  }
}

// ── The contacts on a phone ────────────────────────────────────────────

/** The vault's half: taking what the phone sends, saying how many cards came
 *  from it, and removing the ones nobody has touched. */
export interface PhoneContactsVault {
  record(contacts: PhoneContact[]): void
  count(): number
  remove(): void
}
let contactsVault: PhoneContactsVault = { record: () => {}, count: () => 0, remove: () => {} }

/** The library mock's way to hold them. */
export function mockPhoneContacts(vault: PhoneContactsVault): void {
  contactsVault = vault
}

function someone(id: string, name: string, more: Partial<PhoneContact> = {}): PhoneContact {
  return {
    id,
    name,
    nicknames: [],
    emails: [],
    phones: [],
    company: '',
    address: '',
    url: '',
    birthday: null,
    dates: [],
    ...more,
  }
}

const ON_THE_PHONE: PhoneContact[] = [
  someone('pc-1', 'Meera Nair', { phones: ['+91 98450 12345'], birthday: '03-09' }),
  someone('pc-2', 'Jonah Whitfield', { emails: ['jonah@example.org'], company: 'Fern & Co' }),
  someone('pc-3', 'Amma', { phones: ['+91 80 2555 0100'] }),
  someone('pc-4', 'Dr. Sofia Marques', { company: 'Riverside Dental' }),
  someone('pc-5', 'Theo Okafor', { emails: ['theo@example.com'], birthday: '1988-11-02' }),
]

let contactsAccess: PhoneContactsStatus['access'] = 'ask'
let contactsOn = false
let mobileDownloads = false
let contactsAt: string | undefined

function contactsNow(): PhoneContactsStatus {
  const count = contactsOn ? contactsVault.count() : 0
  return {
    available: true,
    access: contactsAccess,
    on: contactsOn,
    count,
    ...(contactsOn && contactsAt ? { lastAt: contactsAt } : {}),
  }
}

const granted = new Set<PhonePermission>()
let device = ''
const enabled = { usage: false, guard: false, health: false }
const last: Record<PhoneFeatureName, string | undefined> = {
  usage: undefined,
  guard: undefined,
  health: undefined,
}
const errors: Record<PhoneFeatureName, string | undefined> = {
  usage: undefined,
  guard: undefined,
  health: undefined,
}
const picked: Record<string, string> = {}
let healthSource: string | undefined
let unmatchedDoses = 0
const keyboard: KeyboardStatus = {
  enabled: false,
  connected: false,
  microphone: 'ask',
  computer: true,
}

/** What the guard needs on this kind of phone. */
function guardNeeds(): PhonePermission[] {
  return ios() ? ['familyControls'] : ['usageAccess', 'overlay', 'notifications']
}

/** What the guard lists as missing: what it needs, and on Android battery
 *  saving still on for it, which it runs without. */
function guardMissing(): PhonePermission[] {
  const wanted: PhonePermission[] = ios() ? guardNeeds() : [...guardNeeds(), 'battery']
  return wanted.filter((p) => !granted.has(p))
}

function usageNeeds(): PhonePermission[] {
  return ios() ? ['familyControls'] : ['usageAccess']
}

function needsOf(which: PhoneFeatureName): PhonePermission[] {
  if (which === 'health') return ['health']
  return which === 'guard' ? guardNeeds() : usageNeeds()
}

function permitted(which: PhoneFeatureName): boolean {
  return needsOf(which).every((p) => granted.has(p))
}

/** What a sync of one feature leaves behind: when it worked, or why not --
 *  as the shell keeps it in `last` for the settings page. */
function synced(which: PhoneFeatureName): void {
  if (!enabled[which]) return
  if (which === 'health' && healthSource && computer.paused(healthSource)) {
    // Asked before reading anything: a paused source would refuse it.
    errors.health = HEALTH_PAUSED
    return
  }
  if (which === 'guard' || permitted(which)) {
    // The guard is handed its limits whatever it still lacks; it only
    // starts once it has everything (`running`).
    last[which] = now()
    errors[which] = undefined
  } else if (which === 'usage') {
    errors.usage = ios()
      ? 'Screen Time has not allowed Jatayu to read your app usage.'
      : 'Usage access is off for Jatayu.'
  } else {
    errors.health = 'Jatayu has not been allowed to read health data.'
  }
}

function feature(which: PhoneFeatureName): PhoneFeature {
  return {
    enabled: enabled[which],
    available: which !== 'health' || !noHealth(),
    permitted: permitted(which),
    ...(last[which] ? { lastAt: last[which] } : {}),
    ...(errors[which] ? { lastError: errors[which] } : {}),
  }
}

/** Whether the guard keeps `limit` on this phone: on Android one that
 *  names an app, on an iPhone one with apps chosen there. */
function keeps(limit: SiteLimit): boolean {
  if (!limit.enabled) return false
  return ios() ? picked[limit.id] !== undefined : (limit.apps?.length ?? 0) > 0
}

/** How many limits the guard keeps on this phone; none while it is off. */
function guardLimits(): number {
  return enabled.guard ? mockLimits().filter(keeps).length : 0
}

function status(): PhoneStatus {
  const note = healthNote()
  return {
    platform: ios() ? 'ios' : 'android',
    device: device || (ios() ? 'An iPhone' : 'Google Pixel 7'),
    usage: feature('usage'),
    guard: {
      ...feature('guard'),
      missing: guardMissing(),
      running: enabled.guard && permitted('guard'),
      limits: guardLimits(),
      picked: { ...picked },
    },
    health: {
      ...feature('health'),
      ...(healthSource ? { sourceId: healthSource } : {}),
      medicationsAvailable: ios(),
      medicationsPermitted: granted.has('healthMedications'),
      unmatchedDoses,
      ...(note ? { note } : {}),
    },
  }
}

// ── Workouts in Apple Health ───────────────────────────────────────────

let workoutsOn = true
/** The iPhone's question about saving was answered. */
let saveAsked = false
let shown: Sitting | null = null
let logged: LoggedWorkout | null = null
let workoutHeard: (status: PhoneRecording) => void = () => {}

/** The shell's `phone-workout`. */
export function mockOnPhoneWorkout(handler: (status: PhoneRecording) => void): void {
  workoutHeard = handler
}

function workoutNow(): PhoneRecording {
  const answer = saveUnasked() ? 'ask' : denies() ? 'denied' : 'allowed'
  const access = !ios() || noHealth() ? 'unavailable' : answer
  let key: string | null = null
  if (workoutsOn && (access === 'allowed' || access === 'ask')) {
    if (shown?.activity && !shown.endedAt) key = `sitting:${shown.id}`
    else if (logged && !logged.done && !logged.imported) key = `workout:${logged.id}`
  }
  const state = access === 'ask' ? 'later' : 'live'
  return { on: workoutsOn, access, state: key ? state : null, key }
}

function str(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

export function mockPhone(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'phone_status':
      return status()
    case 'phone_enable': {
      const which = str(args.feature)
      if (which !== 'usage' && which !== 'guard' && which !== 'health') {
        throw new VaultError('invalid', `There is no "${which}" on a phone.`)
      }
      const on = args.on === true
      if (on && which === 'health' && noHealth()) {
        const why = healthNote() ?? 'Health data is not available on this device'
        throw new VaultError('unsupported', why)
      }
      enabled[which] = on
      if (on) {
        if (!denies()) for (const p of needsOf(which)) granted.add(p)
        if (which === 'health') {
          // Connecting finds the source this phone had, and resumes it.
          healthSource ??= ios() ? 'hsrc-phone-ios' : 'hsrc-phone-android'
          computer.setPaused(healthSource, false)
        }
        synced(which)
      } else if (which === 'health') {
        // Stopped here: paused on the computer too, so it is not reported
        // as gone quiet, and what the last sync said is no longer news.
        if (healthSource) computer.setPaused(healthSource, true)
        errors.health = undefined
      }
      return status()
    }
    case 'phone_permission':
      granted.add(str(args.kind) as PhonePermission)
      return status()
    case 'phone_sync':
      for (const k of ['usage', 'guard', 'health'] as const) synced(k)
      return status()
    case 'phone_health_reset':
      if (str(args.kind) === 'medications') unmatchedDoses = 0
      return status()
    case 'phone_pick_apps': {
      if (!ios()) throw new VaultError('unsupported', 'On Android a limit names its apps itself.')
      const id = str(args.limitId)
      if (id) picked[id] = '3 apps, 1 category'
      return status()
    }
    case 'phone_set_device':
      device = str(args.device).trim().slice(0, 100)
      return status()
    case 'phone_calendars':
      return calendarsNow()
    case 'phone_calendars_allow':
      if (calendarAccess === 'ask') calendarAccess = denies() ? 'denied' : 'granted'
      return calendarsNow()
    case 'phone_calendars_choose': {
      if (calendarAccess !== 'granted')
        throw new VaultError('forbidden', 'Jatayu isn’t allowed to read this phone’s calendars.')
      const ids = (args.ids ?? []) as string[]
      calendarVault.choose(
        PHONE_CALENDARS.filter((c) => ids.includes(c.id)).map((c) => ({ ...c, chosen: true })),
      )
      return calendarsNow()
    }
    case 'phone_contacts':
      return contactsNow()
    case 'phone_contacts_allow':
      if (contactsAccess === 'ask') {
        const some = ios() && flag('contactslimited')
        contactsAccess = denies() ? 'denied' : some ? 'limited' : 'granted'
      }
      return contactsNow()
    case 'phone_contacts_keep': {
      const on = args.on === true
      if (on) {
        if (contactsAccess !== 'granted' && contactsAccess !== 'limited')
          throw new VaultError('forbidden', 'Jatayu isn’t allowed to read this phone’s contacts.')
        // Where only some were chosen, only those come.
        contactsVault.record(contactsAccess === 'limited' ? ON_THE_PHONE.slice(0, 2) : ON_THE_PHONE)
        contactsAt = now()
      } else if (args.remove === true) {
        contactsVault.remove()
      }
      contactsOn = on
      return contactsNow()
    }
    case 'phone_show_sitting':
      shown = (args.sitting ?? null) as Sitting | null
      workoutHeard(workoutNow())
      return undefined
    case 'phone_sitting_presses':
      return []
    case 'phone_workout_status':
      return workoutNow()
    case 'set_phone_workouts':
      workoutsOn = args.on === true
      saveAsked ||= workoutsOn
      return workoutNow()
    case 'phone_follow_workout':
      logged = args.workout as LoggedWorkout
      workoutHeard(workoutNow())
      return undefined
    case 'phone_set_appearance':
      return {}
    case 'phone_microphone':
      return true
    case 'phone_mobile_downloads':
      return mobileDownloads
    case 'set_phone_mobile_downloads':
      mobileDownloads = args.on as boolean
      return undefined
    case 'phone_scan_code':
      // What the camera would read off the computer's Share pane.
      return 'jatayu://pair?host=computer%3A7397&fp=mock&code=MOCK2345&name=Vault'
    case 'keyboard_status':
      return { ...keyboard }
    case 'keyboard_setup':
      keyboard.connected = true
      keyboard.microphone = denies() ? 'denied' : 'granted'
      return { ...keyboard }
    case 'keyboard_clear':
      keyboard.connected = false
      return {}
    case 'keyboard_open_settings':
      keyboard.enabled = true
      return {}
    case 'open_app_settings':
      // Sent to the right page, the person allows what was refused.
      if (contactsAccess === 'denied') contactsAccess = 'granted'
      if (calendarAccess === 'denied') calendarAccess = 'granted'
      return {}
  }
  throw new VaultError('unsupported', `The mock phone has no ${cmd}.`)
}

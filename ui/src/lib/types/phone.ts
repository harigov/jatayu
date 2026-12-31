import type { Activity, Code, RoutePoint } from './health'

// ── Health records read on the phone ─────────────────────────────────────

/** What the phone app sends to `record_phone_health`: Health Connect's or
 *  HealthKit's records as read on the phone, mapped to metrics on the
 *  computer (`jatayu_core::health::connect::phone`). Only the phone shell
 *  sends it; the interface never builds one. */
export interface PhoneHealthBatch {
  platform: 'ios' | 'android'
  records: PhoneRecord[]
  workouts: PhoneWorkout[]
  /** Dose events read on the phone (Apple Health medications). */
  doses?: PhoneDose[]
  /** Readings the phone sent before and takes back, each exactly as it was
   *  sent, because the record they came from changed there. Only Android
   *  sends any; a HealthKit sample never changes once written. */
  retract?: PhoneRecord[]
  /** Who the phone's health store says this is; an iPhone's first read has it. */
  profile?: PhoneProfile
}

/** What fills an empty Health profile from the phone's own health store. */
export interface PhoneProfile {
  sex?: string
  /** `YYYY-MM-DD`. */
  birthDate?: string
  heightCm?: number
}

/** One reading: an iOS HealthKit type identifier or an Android record kind. */
export interface PhoneRecord {
  kind: string
  /** RFC 3339. */
  start: string
  /** RFC 3339; the same as `start` for an instant. */
  end: string
  value: number
  /** Empty: the metric's own unit. */
  unit: string
  /** The app or device that wrote it. */
  source: string
  /** The UTC offset at `start`, in minutes. */
  offsetMin: number
  /** iOS insulin: 1 basal, 2 bolus. */
  meta?: number | null
}

/** One workout: an iOS activity type's raw value, or an Android activity name. */
export interface PhoneWorkout {
  activity: string
  name: string
  start: string
  end: string
  offsetMin: number
  activeEnergyKcal?: number | null
  totalEnergyKcal?: number | null
  distanceM?: number | null
  elevationUpM?: number | null
  route?: RoutePoint[]
  avgHr?: number | null
  maxHr?: number | null
  indoor?: boolean | null
  source: string
  externalId: string
}

/** One dose event the phone read; `status` is a plain word validated on the
 *  computer (`taken`/`skipped`), so an unknown one never fails the batch. */
export interface PhoneDose {
  name: string
  nickname?: string
  codes?: Code[]
  at: string
  offsetMin?: number | null
  scheduledAt?: string | null
  status: string
  amount?: number | null
  unit?: string
  source?: string
}

// ── The phone's own half ─────────────────────────────────────────────
//
// What only the phone app can do: send its app usage to Screen time, enforce
// Screen time's limits on the phone, and send Health Connect's or HealthKit's
// data to Health, and read the calendars already on the phone. Answered by the
// phone shell itself (`phone_*`), never by the computer. See docs/plans/phone.md.

/** Something the phone's system has to be asked for, or a page of its
 *  settings the person has to be sent to. */
export type PhonePermission =
  | 'usageAccess'
  | 'overlay'
  | 'notifications'
  | 'battery'
  | 'familyControls'
  | 'health'
  | 'healthMedications'

/** How the phone's own keyboard stands, as the shell answers
 *  `keyboard_status` and `keyboard_setup` alike. */
export interface KeyboardStatus {
  /** Turned on in the phone's settings. */
  enabled: boolean
  /** Has its token for the computer this app is looking at. */
  connected: boolean
  /** The app's microphone permission, which the keyboard borrows. */
  microphone: 'granted' | 'denied' | 'ask'
  /** There is a computer to listen and write: false on a phone that keeps
   *  its own vault. */
  computer: boolean
}

/** What the phone asks with to open the app: its own face, finger or
 *  passcode. `biometrics` is Android, which does not say which. */
export type AppLockMethod = 'faceId' | 'touchId' | 'opticId' | 'biometrics' | 'passcode'

/** The phone's app lock as the shell answers it, to every `app_lock_*`
 *  command alike (`docs/plans/app-lock.md`). */
export interface AppLockView {
  /** Which of two views is the newer: they may arrive in either order. */
  seq: number
  /** Turned on in Settings. */
  on: boolean
  /** How long the app may be away before it asks again; 0 is every time. */
  afterSeconds: number
  /** Covered, and waiting for the person. */
  locked: boolean
  /** What it asks with; null when this phone cannot ask at all. */
  method: AppLockMethod | null
  /** Why it cannot, in a sentence for a person. */
  reason: string | null
}

/** One of the calendars already on this phone. */
export interface PhoneCalendarChoice {
  id: string
  name: string
  /** `#rrggbb`, as the phone draws it; empty when it did not say. */
  color: string
  /** Where the phone has it from: "iCloud", "Gmail", "On My iPhone". */
  account: string
  kind: 'own' | 'subscribed' | 'birthdays'
  /** Read and sent to the vault. */
  chosen: boolean
}

/** What the phone shell answers to every `phone_calendars*` command. */
export interface PhoneCalendars {
  access: 'granted' | 'ask' | 'denied'
  /** Empty unless access is granted. */
  calendars: PhoneCalendarChoice[]
  /** When they were last sent, RFC 3339. */
  lastAt?: string
  /** Why the last sync of them failed, in a sentence. */
  lastError?: string
}

/** What the phone shell answers to every `phone_contacts*` command. See
 *  docs/plans/phone-contacts.md. */
export interface PhoneContactsStatus {
  /** This phone's contacts can be read at all. */
  available: boolean
  /** `limited`: an iPhone where the person chose only some people. */
  access: 'granted' | 'limited' | 'ask' | 'denied'
  /** They are added to Contacts, and sent again when they change. */
  on: boolean
  count: number
  /** When they were last sent, RFC 3339. */
  lastAt?: string
  /** Why the last sync of them failed, in a sentence. */
  lastError?: string
}

export type PhoneFeatureName = 'usage' | 'guard' | 'health'

export interface PhoneFeature {
  /** The person turned it on here. */
  enabled: boolean
  /** This phone can do it at all. */
  available: boolean
  /** ...and the system allows it. */
  permitted: boolean
  /** The last sync that did this, RFC 3339. */
  lastAt?: string
  /** Why the last attempt failed, in a sentence; absent when it worked. */
  lastError?: string
}

export interface PhoneStatus {
  platform: 'android' | 'ios'
  /** The name this phone's app usage is filed under in Screen time. */
  device: string
  usage: PhoneFeature
  guard: PhoneFeature & {
    /** What the guard still needs, each a button to the system's page. */
    missing: PhonePermission[]
    /** On and enforcing. */
    running: boolean
    /** How many limits it is enforcing on this phone. */
    limits: number
    /** iPhone: what was chosen there for each limit id ("3 apps, 1 category"). */
    picked: Record<string, string>
  }
  health: PhoneFeature & {
    /** The Health source this phone sends to, once connected. */
    sourceId?: string
    /** iPhone 26+: Apple Health medications can be chosen (per-object). */
    medicationsAvailable: boolean
    /** The person has been asked to share Apple Health medications. */
    medicationsPermitted: boolean
    /** Dose events the computer could not match in the last sync. */
    unmatchedDoses: number
    /** What the phone said about its health store alone: Health Connect
     *  missing or needing an update, Apple Health with new kinds of data to
     *  choose from. Shown with Health's sources, never in Screen time. */
    note?: string
  }
  /** Something the phone said about itself that is not about Health (a
   *  guard plan it could not keep), or why it could not be asked. */
  note?: string
}

/** Workouts written to Apple Health from this iPhone, as its shell says
 *  (`phone_workout_status`, and the `phone-workout` event). */
export interface PhoneRecording {
  /** The setting: on unless turned off. */
  on: boolean
  /** `ask`: the person has not been asked whether workouts may be saved, only
   *  whether they may be read, if that. */
  access: 'ask' | 'allowed' | 'denied' | 'unavailable'
  /** `live`: being recorded as it goes on; `later`: saved when it ends. */
  state: 'live' | 'later' | null
  /** What that is said of: `sitting:<id>` or `workout:<id>`. */
  key: string | null
}

/** The workout open in Health's logger, as the page tells the shell of it. */
export interface LoggedWorkout {
  id: string
  activity: Activity
  name: string
  start: string
  end: string
  /** It was finished. */
  done: boolean
  /** It came from a source, a watch say, which Apple Health has it from. */
  imported: boolean
}

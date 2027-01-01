import { invoke } from './transport'
import type {
  AppLockView,
  KeyboardStatus,
  LoggedWorkout,
  PhoneCall,
  PhoneCalendars,
  PhoneContactsStatus,
  PhoneFeatureName,
  PhoneNotify,
  PhonePermission,
  PhoneStatus,
  PhoneRecording,
  PushPreview,
  Sitting,
  StampedAct,
} from '../types'

export const phoneApi = {
  // ── The phone's own half ───────────────────────────────────────────
  //
  // Only on the phone app (`mobileShell`): its app usage sent to Screen time,
  // Screen time's limits enforced on it, its health data sent to Health. The
  // phone shell answers these itself; each answers the status afterwards.
  // See docs/plans/phone.md.
  phoneStatus: () => invoke<PhoneStatus>('phone_status'),
  /** Turn one of the three on or off. Turning health on connects a Health
   *  source for this phone on the computer. */
  phoneEnable: (feature: PhoneFeatureName, on: boolean) =>
    invoke<PhoneStatus>('phone_enable', { feature, on }),
  /** Ask the system for something (its dialog or its settings page);
   *  answers once the person is back in the app. */
  phonePermission: (kind: PhonePermission) => invoke<PhoneStatus>('phone_permission', { kind }),
  /** Send what is new now, and hand the guard the latest limits. */
  phoneSync: () => invoke<PhoneStatus>('phone_sync'),
  /** Send one kind of Health data again without forgetting permissions. */
  phoneHealthReset: (kind: 'medications' | 'routes') =>
    invoke<PhoneStatus>('phone_health_reset', { kind }),
  /** iPhone: choose which apps, categories and sites a limit covers there. */
  phonePickApps: (limitId: string, name: string) =>
    invoke<PhoneStatus>('phone_pick_apps', { limitId, name }),
  /** The name this phone's app usage is filed under in Screen time. */
  phoneSetDevice: (device: string) => invoke<PhoneStatus>('phone_set_device', { device }),
  /** iPhone: the calendars already on it, and which are read. Asks the person
   *  nothing. */
  phoneCalendars: () => invoke<PhoneCalendars>('phone_calendars'),
  /** iPhone: show the system's question about calendars, once. */
  phoneCalendarsAllow: () => invoke<PhoneCalendars>('phone_calendars_allow'),
  /** iPhone: read these calendars from now on, and no others. */
  phoneCalendarsChoose: (ids: string[]) =>
    invoke<PhoneCalendars>('phone_calendars_choose', { ids }),
  /** The contacts already on this phone: whether they are added to Contacts.
   *  Asks the person nothing. */
  phoneContacts: () => invoke<PhoneContactsStatus>('phone_contacts'),
  /** Show the system's question about contacts. */
  phoneContactsAllow: () => invoke<PhoneContactsStatus>('phone_contacts_allow'),
  /** Add them from now on, or stop; `remove` also takes out the cards nobody
   *  has touched. */
  phoneContactsKeep: (on: boolean, remove: boolean) =>
    invoke<PhoneContactsStatus>('phone_contacts_keep', { on, remove }),
  /** Read the QR code another computer shows -- its pairing or invitation
   *  link -- with the camera. Null when the person backed out. */
  phoneScanCode: () => invoke<string | null>('phone_scan_code'),
  /** Draw the status bar `light` or `dark`, or as the system is set (`null`).
   *  An iPhone and an iPad; on an Android phone it does nothing. */
  phoneSetAppearance: (scheme: 'light' | 'dark' | null) =>
    invoke<void>('phone_set_appearance', { scheme }),

  /** Whether the page may record: an iPhone asks the person if it has not
   *  yet. True elsewhere, where the webview asks for itself. */
  phoneMicrophone: () => invoke<boolean>('phone_microphone'),
  /** Whether new episodes download over mobile data too, for a phone that
   *  keeps its own vault. Off unless turned on. */
  phoneMobileDownloads: () => invoke<boolean>('phone_mobile_downloads'),
  setPhoneMobileDownloads: (on: boolean) => invoke<void>('set_phone_mobile_downloads', { on }),

  // ── The custom keyboard ─────────────────────────────────────────────
  //
  // Only on the phone app (`mobileShell`). `keyboardSetup` asks the paired
  // computer for a keyboard-only child token and stores the connection where
  // the keyboard process reads it, then asks for the microphone; the token
  // never reaches the page. The app does the first part by itself for a
  // keyboard it finds turned on.
  keyboardStatus: () => invoke<KeyboardStatus>('keyboard_status'),
  keyboardSetup: () => invoke<KeyboardStatus>('keyboard_setup'),
  keyboardClear: () => invoke<void>('keyboard_clear'),
  keyboardOpenSettings: () => invoke<void>('keyboard_open_settings'),

  /** This app's own page in the phone's settings, where a permission that was
   *  refused is allowed. Only on the phone app. */
  openAppSettings: () => invoke<void>('open_app_settings'),

  // ── This phone's notifications ─────────────────────────────────────
  //
  // Only on the phone app (`mobileShell`). Each answers the whole state.
  phoneNotify: () => invoke<PhoneNotify>('phone_notify'),
  /** On asks the system for permission, registers with Apple and tells the
   *  computer; off takes the phone off the computer's list. */
  setPhoneNotify: (on: boolean) => invoke<PhoneNotify>('set_phone_notify', { on }),
  /** How much of a notification this phone shows. */
  setPhonePreview: (preview: PushPreview) => invoke<PhoneNotify>('set_phone_preview', { preview }),
  /** Whether the phone shows reminders and events by itself. */
  setPhoneReminders: (on: boolean) => invoke<PhoneNotify>('set_phone_reminders', { on }),
  /** Tell the computer this phone's address again, asking nothing. */
  syncPhoneNotify: () => invoke<PhoneNotify>('sync_phone_notify'),
  /** The address of the notification last tapped, once; null when none. */
  takeOpenedNotification: () => invoke<string | null>('take_opened_notification'),
  /** The last `phone-call` event the page may have missed, once; null when none. */
  phoneTakeCall: () => invoke<PhoneCall | null>('phone_take_call'),
  /** Take these notifications off the phone's list, by their keys. */
  clearNotifications: (keys: string[]) => invoke<void>('clear_notifications', { keys }),

  // ── A session on the lock screen ───────────────────────────────────
  //
  // Only on the phone app (`mobileShell`). The shell keeps it there and
  // applies what is pressed on it, hearing `phone-sitting` for that.
  phoneShowSitting: (sitting: Sitting | null, pounds: boolean, sound = true) =>
    invoke<void>('phone_show_sitting', { sitting, pounds, sound }),
  /** What was pressed there and has not reached the vault yet. */
  phoneSittingPresses: () => invoke<StampedAct[]>('phone_sitting_presses'),

  // ── Workouts in Apple Health ───────────────────────────────────────
  //
  // Only on the phone app (`mobileShell`), and only an iPhone has Apple
  // Health. The shell records a session by itself; a workout in Health's
  // logger it hears of from the page. `phone-workout` says when it changes.
  phoneWorkoutStatus: () => invoke<PhoneRecording>('phone_workout_status'),
  setPhoneWorkouts: (on: boolean) => invoke<PhoneRecording>('set_phone_workouts', { on }),
  phoneFollowWorkout: (workout: LoggedWorkout) => invoke<void>('phone_follow_workout', { workout }),

  // ── The app lock ───────────────────────────────────────────────────
  //
  // Only on the phone app (`mobileShell`). The shell decides whether the app
  // is locked, not the page; each command answers the whole view. See
  // docs/plans/app-lock.md.
  appLockStatus: () => invoke<AppLockView>('app_lock_status'),
  /** Ask the person. Cancelled, the view still says `locked`. */
  appLockUnlock: () => invoke<AppLockView>('app_lock_unlock'),
  /** The page is back on screen: the shell locks it if it was away too long. */
  appLockReturned: () => invoke<AppLockView>('app_lock_returned'),
  /** Lock now, if it is on. */
  appLockNow: () => invoke<AppLockView>('app_lock_now'),
  /** Save. Asks the person first when `on` changes. */
  appLockSet: (on: boolean, afterSeconds: number) =>
    invoke<AppLockView>('app_lock_set', { on, afterSeconds }),
}

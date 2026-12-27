// Notifications to a phone, as the mock plays them: the computer's list of
// phones and its Apple push key (`jatayu_service::domains::phones`), and the
// phone app's own half (`phone_notify` and the commands beside it,
// `crates/jatayu-app/src/phone/notify.rs`).
//
// Nothing is ever sent: there is no push service in a browser tab. What the
// mock does is hold the states a screen has to be looked at in, chosen the
// way the phone mock's other states are, by what is in the address (with
// `?mobile`, the phone app):
//
//   (nothing)      allowed, an Apple key saved, the app reachable
//   ?nokey         allowed, but no key: the app waits for one
//   ?notifyask     the system has not been asked yet: the card offers it
//   ?notifydenied  the system was told no
//   ?relay         reached through the relay, with no key asked for
//   ?notifyproblem the shell has something to say about why it is not working
//
// Turning the switch on from the page asks as the system does -- allowed at
// once unless `?notifydenied` -- and registers this phone in the list; off
// takes it out. `?ios` makes the phone an iPhone, as in `mock-phone.ts`.

import type {
  ApplePushKey,
  NotifyPermission,
  PhoneNotify,
  PushPhone,
  PushPhones,
  PushPreview,
} from '../types'
import { VaultError } from '../types'

/** Commands that want the vault open: the computer's. */
export const MOCK_PUSH_COMMANDS: ReadonlySet<string> = new Set([
  'list_push_phones',
  'add_push_phone',
  'add_app_phone',
  'remove_push_phone',
  'test_push',
  'set_push_preview',
  'phone_reminders',
  'hold_phone_reminders',
  'apple_push_key',
  'save_apple_push_key',
  'clear_apple_push_key',
  'hold_call',
])

/** The shell's own: this phone's, answered locked or not. */
export const MOCK_PUSH_SHELL_COMMANDS: ReadonlySet<string> = new Set([
  'phone_notify',
  'set_phone_notify',
  'set_phone_preview',
  'set_phone_reminders',
  'sync_phone_notify',
  'take_opened_notification',
  'phone_take_call',
  'clear_notifications',
  'post_notification',
])

function flag(name: string): boolean {
  return typeof location !== 'undefined' && new URLSearchParams(location.search).has(name)
}

function str(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function phoneApp(): boolean {
  return flag('mobile')
}

function ios(): boolean {
  return flag('ios')
}

let key: ApplePushKey | null | undefined
let permission: NotifyPermission | undefined
let on = true
let registered = true
let preview: PushPreview = 'careful'
let reminders = true
/** Phones added through the commands, apart from the app's own. */
const others: PushPhone[] = []

function appKey(): ApplePushKey | null {
  if (key === undefined)
    key = flag('nokey') || flag('relay') ? null : { keyId: 'ABCDE12345', teamId: 'XYZ1234567' }
  return key
}

function allowed(): NotifyPermission {
  if (permission === undefined) {
    permission = flag('notifydenied') ? 'denied' : flag('notifyask') ? 'ask' : 'granted'
  }
  return permission
}

/** This phone's entry: there while it is switched on, allowed and known. */
function thisPhone(): PushPhone | null {
  if (!phoneApp() || !on || !registered || allowed() !== 'granted') return null
  return {
    id: 'phone-app',
    label: ios() ? 'iPhone' : 'Phone',
    added: new Date(Date.now() - 3_600_000).toISOString(),
    lastOk:
      !ios() || appKey() || flag('relay') ? new Date(Date.now() - 600_000).toISOString() : null,
    kind: ios() ? 'app' : 'android',
    reachable: !ios() || appKey() !== null || flag('relay'),
    relayed: flag('relay'),
    newPass: false,
    preview,
  }
}

function phones(): PushPhone[] {
  const own = thisPhone()
  return own ? [own, ...others] : [...others]
}

function status(): PhoneNotify {
  return {
    supported: true,
    push: ios(),
    permission: allowed(),
    on,
    registered: registered && thisPhone() !== null,
    phone: thisPhone()?.id ?? null,
    preview,
    relayed: ios() && flag('relay'),
    reminders,
    own: false,
    problem: flag('notifyproblem') ? 'Apple did not give this phone an address.' : null,
  }
}

function notFound(): VaultError {
  return new VaultError('not_found', 'That call has ended.')
}

export function mockPush(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_push_phones':
      return { phones: phones(), this: null } satisfies PushPhones
    case 'add_push_phone':
    case 'add_app_phone':
      throw new VaultError('unsupported', 'Notifications to a phone work against a real computer.')
    case 'remove_push_phone': {
      const id = str(args.id)
      if (id === 'phone-app') {
        registered = false
        return true
      }
      const at = others.findIndex((p) => p.id === id)
      if (at >= 0) others.splice(at, 1)
      return at >= 0
    }
    case 'test_push': {
      const reached = phones().filter((p) => p.reachable).length
      if (reached === 0) {
        throw new VaultError('unavailable', 'No phone can be reached yet.')
      }
      return reached
    }
    case 'set_push_preview': {
      const phone = others.find((p) => p.id === str(args.id))
      if (!phone) throw new VaultError('not_found', 'That phone is not listed.')
      phone.preview = args.preview as PushPreview
      return undefined
    }
    case 'apple_push_key':
      return appKey()
    case 'save_apple_push_key': {
      const keyId = str(args.keyId).trim().toUpperCase()
      const teamId = str(args.teamId).trim().toUpperCase()
      if (!/^[A-Z0-9]{10}$/.test(keyId) || !/^[A-Z0-9]{10}$/.test(teamId)) {
        throw new VaultError('invalid', 'A Key ID and a Team ID are ten letters or digits.')
      }
      if (str(args.key).trim().length < 100) {
        throw new VaultError('invalid', 'That is not an Apple push key.')
      }
      key = { keyId, teamId }
      return key
    }
    case 'clear_apple_push_key':
      key = null
      return undefined
    case 'hold_call':
      throw notFound()

    case 'phone_notify':
      return status()
    case 'set_phone_notify': {
      on = args.on === true
      if (on) {
        if (allowed() === 'ask') permission = 'granted'
        registered = true
      }
      return status()
    }
    case 'set_phone_preview':
      preview = args.preview as PushPreview
      return status()
    case 'set_phone_reminders':
      reminders = args.on === true
      return status()
    case 'phone_reminders':
      return []
    case 'hold_phone_reminders':
      return true
    case 'sync_phone_notify':
      if (on && allowed() === 'granted') registered = true
      return status()
    case 'take_opened_notification':
    case 'phone_take_call':
      return null
    case 'clear_notifications':
    case 'post_notification':
      return undefined
  }
  throw new VaultError('unsupported', `The mock has no ${cmd}.`)
}

// The words and small rules of the phone's notification settings, apart from
// the store (`phone-notify.svelte.ts`) so a test can load them: the one line
// that says how this phone's notifications stand, why a phone in the list is
// not reached, and what to take from an Apple key file.

import type { NotifyPermission, PhoneNotify, PushPhone, PushPreview } from '../types'

/** Where to turn notifications back on once the system has been told no. */
export function settingsPath(ios: boolean): string {
  return ios
    ? 'iOS Settings → Notifications → Jatayu'
    : 'Android Settings → Apps → Jatayu → Notifications'
}

/**
 * How this phone's notifications stand, in one plain line.
 *
 * `hasKey` is whether the computer holds an Apple push key, `null` while that
 * is not known yet. Only an iPhone needs one, so it only matters where
 * `status.push` says a closed app can be reached.
 */
export function stateLine(status: PhoneNotify, ios: boolean, hasKey: boolean | null): string {
  if (!status.supported) return 'This phone can’t show notifications.'
  if (status.permission === 'denied') return `Turn them on in ${settingsPath(ios)}.`
  if (status.problem) return status.problem
  if (!status.on) return 'Off.'
  if (status.permission !== 'granted') return 'Not allowed yet.'
  // A phone with its own vault reminds itself: no computer has to know it.
  if (status.own) return 'Allowed.'
  if (status.push && !status.relayed && hasKey === false)
    return 'Allowed. Waiting for your Apple push key, below.'
  if (status.push && !status.registered)
    return 'Allowed. Your computer doesn’t know this phone yet.'
  return status.push ? 'Allowed.' : 'Allowed while the app is open.'
}

/** Whether the switch shows as on: the person wants them and the system allows them. */
export function switchedOn(status: PhoneNotify): boolean {
  return status.on && status.permission === 'granted'
}

/** Whether a phone in the list is Jatayu's own app, rather than a browser. */
export function isApp(phone: Pick<PushPhone, 'kind'>): boolean {
  return phone.kind !== 'web'
}

/** What a phone in the list is. */
export function kindLabel(phone: Pick<PushPhone, 'kind'>): string {
  return isApp(phone) ? 'The app' : 'Browser'
}

/**
 * Why a phone in the list is not reached, or null when it is. Only an app
 * can be unreachable: with no pass for the relay and no Apple key saved
 * nothing can be sent to it, and otherwise it has refused what was sent.
 */
export function notReachedWhy(phone: PushPhone, hasKey: boolean | null): string | null {
  if (!isApp(phone) || phone.reachable) return null
  if (phone.newPass) return 'Open Jatayu on that phone'
  if (phone.relayed) return 'Not answering'
  // Only an iPhone is reached with an Apple key.
  return phone.kind === 'app' && hasKey === false ? 'Needs your Apple push key' : 'Not answering'
}

/**
 * What can be chosen for "What notifications show", the same on an iPhone, an
 * Android phone and a browser: each can leave out only the private ones'
 * words, which would otherwise be read on its lock screen.
 */
export function previewChoices(): { value: PushPreview; label: string }[] {
  return [
    { value: 'full', label: 'The message' },
    { value: 'careful', label: 'Only the title for private ones' },
    { value: 'hidden', label: 'Only “You have a new notification”' },
  ]
}

/** The choice shown as made; an older computer says nothing of it. */
export function previewShown(preview: PushPreview | undefined): PushPreview {
  return preview ?? 'careful'
}

/**
 * Whether to ask for an Apple key: where one is saved, to change it; else
 * where an iPhone app has no other way to be reached.
 */
export function wantsKey(
  phones: readonly Pick<PushPhone, 'kind' | 'relayed' | 'id'>[],
  status: Pick<PhoneNotify, 'push' | 'relayed' | 'phone'> | null,
  saved: boolean,
): boolean {
  if (saved) return true
  if (status?.push && !status.relayed) return true
  return phones.some(
    (p) => p.kind === 'app' && !p.relayed && !(status?.relayed && p.id === status.phone),
  )
}

/** Whether the system's question should still be put to the person. */
export function mayOffer(permission: NotifyPermission, supported: boolean): boolean {
  return supported && permission === 'ask'
}

/**
 * What the card offering them promises. `push`: a closed app can be reached
 * (an iPhone); `needsKey`: the computer holds no Apple push key, without
 * which it cannot be.
 */
export function offerLine(push: boolean, needsKey: boolean): string {
  const what = 'Questions, results and reminders reach you here'
  if (!push) return `${what} while Jatayu is running.`
  if (needsKey) return `${what} while Jatayu is open.`
  return `${what}, even when the app is closed.`
}

/** A Key ID or a Team ID as Apple writes it: ten letters or digits, upper case. */
export function cleanAppleId(raw: string): string {
  return raw.trim().toUpperCase()
}

/** Whether `raw` is a Key ID or a Team ID. */
export function isAppleId(raw: string): boolean {
  return /^[A-Z0-9]{10}$/.test(cleanAppleId(raw))
}

/** The Key ID in a key file's name, `AuthKey_ABCDE12345.p8`, or an empty string. */
export function keyIdFromFileName(name: string): string {
  const found = /^AuthKey_([A-Za-z0-9]{10})(?: \(\d+\))?\.p8$/.exec(name.trim())
  return found ? found[1]!.toUpperCase() : ''
}

/** What a saved key is called in a line: "Key ABCDE12345, team XYZ…". */
export function keyLine(key: { keyId: string; teamId: string }): string {
  return `Key ${key.keyId}, team ${key.teamId}`
}

/** Whether the text of a chosen or pasted file can be an Apple key at all. */
export function looksLikeKey(text: string): boolean {
  const body = text.replace(/-----[A-Z ]+-----/g, '').replace(/\s+/g, '')
  return body.length >= 100 && /^[A-Za-z0-9+/_=-]+$/.test(body)
}

/**
 * What a routine's or a brief's "Where it goes" needs to know of the phones:
 * whether to offer "Your phone" (a phone or a browser gets notifications, or
 * it is already chosen) and whether one can be reached right now.
 */
export function phoneDelivery(
  phones: readonly Pick<PushPhone, 'reachable'>[],
  chosen: boolean,
): { offer: boolean; reached: boolean } {
  return { offer: chosen || phones.length > 0, reached: phones.some((p) => p.reachable) }
}

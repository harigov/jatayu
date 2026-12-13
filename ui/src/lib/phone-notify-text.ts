// The words and small rules of the phone's notification settings, apart from
// the store (`phone-notify.svelte.ts`) so a test can load them: the one line
// that says how this phone's notifications stand, why a phone in the list is
// not reached, and what to take from an Apple key file.

import type { NotifyPermission, PhoneNotify, PushPhone, PushPreview } from './types'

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
  if (!status.supported) return 'This phone cannot show notifications.'
  if (status.permission === 'denied') return `Turn them on in ${settingsPath(ios)}.`
  if (status.problem) return status.problem
  if (!status.on) return 'Off.'
  if (status.permission !== 'granted') return 'Not allowed yet.'
  if (status.push && !status.relayed && hasKey === false)
    return 'Allowed. Waiting for your Apple push key, below.'
  if (status.push && !status.registered)
    return 'Allowed. Your computer does not know this phone yet.'
  return status.push ? 'Allowed.' : 'Allowed while the app is open.'
}

/** Whether the switch shows as on: the person wants them and the system allows them. */
export function switchedOn(status: PhoneNotify): boolean {
  return status.on && status.permission === 'granted'
}

/** What a phone in the list is. */
export function kindLabel(phone: Pick<PushPhone, 'kind'>): string {
  return phone.kind === 'app' ? 'The app' : 'Browser'
}

/**
 * Why a phone in the list is not reached, or null when it is. Only an app
 * can be unreachable: with no pass for the relay and no Apple key saved
 * nothing can be sent to it, and otherwise it has refused what was sent.
 */
export function notReachedWhy(phone: PushPhone, hasKey: boolean | null): string | null {
  if (phone.kind !== 'app' || phone.reachable) return null
  if (phone.newPass) return 'Open Jatayu on that phone'
  if (phone.relayed) return 'Not answering'
  return hasKey === false ? 'Needs your Apple push key' : 'Not answering'
}

/**
 * What can be chosen for "What notifications show". A phone that is pushed to
 * (an iPhone, a browser) can also leave out only the private ones' words,
 * since those cross somebody else's service or its lock screen; an Android
 * phone posts its own, so there it is the words or none.
 */
export function previewChoices(pushed: boolean): { value: PushPreview; label: string }[] {
  const full = { value: 'full' as const, label: 'The message' }
  const hidden = { value: 'hidden' as const, label: 'Only “You have a new notification”' }
  if (!pushed) return [full, hidden]
  return [full, { value: 'careful', label: 'Only the title for private ones' }, hidden]
}

/** The choice `previewChoices(pushed)` shows as made. */
export function previewShown(preview: PushPreview | undefined, pushed: boolean): PushPreview {
  const chosen = preview ?? 'careful'
  return !pushed && chosen === 'careful' ? 'full' : chosen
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
  if (needsKey)
    return `${what}. To get them with the app closed too, add your Apple push key in Settings → Notices.`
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
 * whether to offer "Your phone" (an app is registered, or it is already
 * chosen) and whether a result sent to the chat goes to the phone first (an
 * app can be reached).
 */
export function phoneDelivery(
  phones: readonly Pick<PushPhone, 'kind' | 'reachable'>[],
  chosen: boolean,
): { offer: boolean; reached: boolean } {
  const apps = phones.filter((p) => p.kind === 'app')
  return { offer: chosen || apps.length > 0, reached: apps.some((p) => p.reachable) }
}

/** The line under the chat choice when the phone is reached first. */
export const CHAT_VIA_PHONE =
  'While your phone can be reached it goes there instead; your chat gets it when it can’t.'

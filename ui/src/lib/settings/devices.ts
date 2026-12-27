// What the lists of connected devices say: the computer that serves the vault
// draws one (`SharePanel`), and each device connected to it another
// (`MyDevices`).

import { friendlyDate } from '../format'
import { isoDate } from '../time'
import type { DeviceInfo } from '../types'

/**
 * What a paired device's row says under its name.
 *
 * `lastSeen` is an instant and `friendlyDate` wants a day: given the instant
 * it drew an invalid date and threw, which took the whole panel -- the
 * switch and "Add a phone or computer" with it -- off the page of anybody who had
 * paired anything.
 */
export function lastUsed(device: Pick<DeviceInfo, 'expired' | 'lastSeen'>): string {
  return device.expired
    ? 'Not used for a month. Connect it again.'
    : `Last used ${friendlyDate(isoDate(new Date(device.lastSeen)))}`
}

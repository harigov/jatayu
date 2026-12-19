// Pure logic for the Screener: the words a waiting sender's card uses, the
// order the cards are drawn in, and how a typed public domain is cleaned.
// Nothing here touches the network, the vault or a component.

import type { FadedStats, ScreenerWaitReason, ScreenerWaiting } from './types'

/** Is this sender one the weekly look stopped reading? */
export function isFadedReason(
  reason: ScreenerWaitReason,
): reason is { faded: FadedStats } {
  return typeof reason === 'object' && reason !== null && 'faded' in reason
}

/** A waiting sender's name, or the address when they gave none. */
export function screenerSenderName(sender: Pick<ScreenerWaiting, 'name' | 'email'>): string {
  const name = sender.name?.trim()
  return name || sender.email
}

/** Why a faded sender is waiting, in plain words. */
export function fadedReason(stats: FadedStats): string {
  if (stats.spike) {
    return `Sending much more than before: ${stats.received} in the last ${stats.days} days`
  }
  if (stats.received >= 10 && stats.opened * 10 <= stats.received) {
    return `You opened ${stats.opened} of ${stats.received} in the last ${stats.days} days`
  }
  if (stats.unopenedIssues > 0) return `You haven't opened their last ${stats.unopenedIssues}`
  return `You opened ${stats.opened} of ${stats.received} in the last ${stats.days} days`
}

/** A waiting sender's reason, as their card says it. */
export function screenerReason(reason: ScreenerWaitReason): string {
  if (isFadedReason(reason)) return fadedReason(reason.faded)
  return 'New sender'
}

/** The cards in the order the Screener draws them: newest waiting first, a
 *  tie broken by address then account so the list never reshuffles itself. */
export function sortScreenerWaiting(
  waiting: readonly ScreenerWaiting[],
): ScreenerWaiting[] {
  return [...waiting].sort((a, b) => {
    const at = Date.parse(a.since)
    const bt = Date.parse(b.since)
    if (Number.isFinite(at) && Number.isFinite(bt) && at !== bt) return bt - at
    return a.email.localeCompare(b.email) || a.account.localeCompare(b.account)
  })
}

/** A domain typed into the settings pane, cleaned as `set_screener` cleans
 *  it: lower-case, trimmed, no trailing dot, an address narrowed to its host.
 *  `null` for something that is not a domain. */
export function cleanPublicDomain(raw: string): string | null {
  let domain = raw.trim().toLowerCase()
  if (domain.includes('@')) domain = domain.slice(domain.lastIndexOf('@') + 1)
  domain = domain.replace(/[<>]/g, '').replace(/\.+$/, '')
  if (!domain || /\s/.test(domain) || !domain.includes('.')) return null
  return domain
}

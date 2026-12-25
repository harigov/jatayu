// The links and videos `show_links` puts in a conversation: which is which,
// and what a card says under its title. Drawn by `LinkCards.svelte`; a video's
// player is `components/video/VideoCard.svelte`.

import { locale } from '../time'
import type { LinkCard, LinkPrice } from '../types'
import { playerUrl } from '../video/player-page'

/** `$29.95`, in this window's way of writing one. */
export function priceText(price: LinkPrice | null | undefined): string {
  const amount = Number(price?.amount)
  if (!price || !Number.isFinite(amount) || amount <= 0) return ''
  try {
    const whole = Number.isInteger(amount) ? { minimumFractionDigits: 0 } : {}
    const written = { style: 'currency', currency: price.currency, ...whole } as const
    return new Intl.NumberFormat(locale(), written).format(amount)
  } catch {
    // A code this runtime has no currency for.
    return `${price.amount} ${price.currency}`
  }
}

/** The line under a card's title: who made it or what it costs, and where it
 *  goes, which is always said. */
export function linkFacts(link: LinkCard): string {
  return [link.by, priceText(link.price), link.site].filter(Boolean).join(' · ')
}

/** The videos and the pages apart, each in the order they were shown: a
 *  video is a picture to press and a page is a line to read. */
export function sortLinks(links: LinkCard[]): { videos: LinkCard[]; pages: LinkCard[] } {
  const plays = (link: LinkCard) => playerUrl(link.video) !== null
  return { videos: links.filter(plays), pages: links.filter((link) => !plays(link)) }
}

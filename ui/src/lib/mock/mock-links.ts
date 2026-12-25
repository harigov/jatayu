// What `show_links` shows in the mock: enough of each kind of card to look
// at -- a video alone, several, a page with a price, one with no picture --
// without a model, a search or a shop. The videos are real, so Play plays.

import type { LinkCard } from '../types'

const picture = (letter: string) => letter.repeat(64)

const video = (
  id: string,
  title: string,
  by: string,
  seconds: number,
  blob: string,
  note = '',
): LinkCard => ({
  url: `https://www.youtube.com/watch?v=${id}`,
  title,
  site: 'YouTube',
  by,
  note,
  picture: picture(blob),
  video: { provider: 'youtube', id, seconds },
})

const KNOT = video(
  'Q9NqGd7464U',
  'How to Tie the Most Useful Knot in the World (Bowline)',
  'NightHawkInLight',
  78,
  'a',
  'Slow, and filmed from where you would stand',
)

export const mockVideo: LinkCard[] = [KNOT]

export const mockVideos: LinkCard[] = [
  { ...KNOT, note: '' },
  video('RhS9hFLQnu8', 'How to Tie The Bowline Knot', 'Boating with BoatUS', 220, 'b'),
  video('eQYVnOWlIZI', 'Knots: how to tie a bowline', 'Howcast', 64, 'c'),
]

export const mockProducts: LinkCard[] = [
  {
    url: 'https://www.amazon.com/dp/B00006JSUA',
    title: 'Lodge 10.25-inch cast iron skillet',
    site: 'amazon.com',
    note: 'The one to start with: heavy, cheap, lasts for good',
    price: { amount: '24.90', currency: 'USD' },
    picture: picture('b'),
  },
  {
    url: 'https://fieldcompany.com/products/field-cast-iron-skillet-no-8',
    title: 'Field No. 8 cast iron skillet',
    site: 'fieldcompany.com',
    note: 'Half the weight, if your wrists mind',
    price: { amount: '165', currency: 'USD' },
    picture: picture('c'),
  },
  {
    url: 'https://www.seriouseats.com/how-to-season-cast-iron-pans-skillets-cookware',
    title: 'How to season cast iron',
    site: 'seriouseats.com',
  },
]

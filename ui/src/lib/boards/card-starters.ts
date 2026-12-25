// What a new custom card starts from in the editor: enough to be worth keeping
// as it is, and short enough to read and change. The words come before the
// `<style>`, since they are what most people change. See
// docs/plans/custom-cards.md.

import type { CustomCard, FileId } from '../types'

export type Starter = 'quote' | 'picture' | 'blank'

export const STARTERS: ReadonlyArray<{ value: Starter; label: string }> = [
  { value: 'quote', label: 'Quote' },
  { value: 'picture', label: 'Picture' },
  { value: 'blank', label: 'Blank' },
]

type Content = Pick<CustomCard, 'name' | 'html'>

/** A picture in Files, and what it is of. */
export interface Picture {
  id: FileId
  alt: string
}

const QUOTE: Content = {
  name: 'Quote of the day',
  // The first is Walden, the second Dickinson's poem, the third Seneca's
  // first letter in Gummere's translation: all out of copyright.
  html: `<div data-show="daily">
  <blockquote>
    <p>I went to the woods because I wished to live deliberately.</p>
    <cite>Henry David Thoreau</cite>
  </blockquote>
  <blockquote>
    <p>Forever is composed of nows.</p>
    <cite>Emily Dickinson</cite>
  </blockquote>
  <blockquote>
    <p>While we are postponing, life speeds by.</p>
    <cite>Seneca</cite>
  </blockquote>
</div>

<style>
  html {
    height: 100%;
  }
  body {
    display: grid;
    min-height: 100%;
    place-items: center;
    padding: 28px 32px;
    text-align: center;
  }
  blockquote {
    margin: 0;
  }
  p {
    margin: 0;
    max-width: 28ch;
    font: 400 clamp(20px, 4vw, 30px) / 1.35 var(--font-read);
    text-wrap: balance;
  }
  cite {
    display: block;
    margin-top: 14px;
    color: var(--fg-subtle);
    font-size: 13px;
    font-style: normal;
  }
</style>
`,
}

const BLANK: Content = {
  name: '',
  html: `

<style>
  body {
    padding: 24px;
  }
</style>
`,
}

/** What `starter` fills the editor with; `file` is the picture chosen for it. */
export function startFrom(starter: Starter, file: Picture | null): Content {
  if (starter === 'quote') return QUOTE
  if (starter === 'blank') return BLANK
  return {
    name: file?.alt || 'Picture',
    html: `${file ? `${pictureTag(file)}\n` : ''}
<style>
  html, body {
    height: 100%;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    min-height: 260px;
    object-fit: cover;
  }
</style>
`,
  }
}

/** A file's name as words: `IMG-hills_at dusk.jpg` is "IMG hills at dusk". */
export function altOf(fileName: string): string {
  return fileName
    .replace(/\.[^.]+$/, '')
    .replace(/[-_\s]+/g, ' ')
    .trim()
}

export function pictureTag(file: Picture): string {
  const alt = file.alt.replaceAll('&', '&amp;').replaceAll('"', '&quot;')
  return `<img src="files:${file.id}" alt="${alt}">`
}

/** A picture as it is written at a place in a card: an address among its CSS, a
 *  tag anywhere else. */
export function pictureAt(html: string, at: number, file: Picture): string {
  const before = html.slice(0, at).toLowerCase()
  const inStyle = before.lastIndexOf('<style') > before.lastIndexOf('</style')
  return inStyle ? `url(files:${file.id})` : pictureTag(file)
}

// The document a custom card is drawn in: what the service cleaned
// (`jatayu_mail::custom_card`), with this device's addresses for its pictures
// and a head that gives it the theme. See docs/plans/custom-cards.md.
//
// Strings in and strings out, so it is tested without a window
// (`custom-card.test.mjs`). `CustomFrame.svelte` puts it in the frame.
//
// The frame is `sandbox="allow-same-origin"` and nothing more. That flag lets
// this window measure the content and hand it the theme; it is safe only while
// `allow-scripts`, `allow-popups` and their like are never beside it. The
// policy written here is the second lock: nothing loads but this vault's files
// and the app's own typefaces.

/** The theme's names, and the token of the app's each takes its value from. */
export const THEME_TOKENS: Readonly<Record<string, string>> = {
  '--fg': '--fg',
  '--fg-muted': '--fg-muted',
  '--fg-subtle': '--fg-subtle',
  '--fg-faint': '--fg-faint',
  '--bg': '--bg',
  // What a card on the page is filled with. The app's own `--card` is an
  // opaque stand-in for it, for documents that are not see-through.
  '--card': '--bg-raised',
  '--bg-sunken': '--bg-sunken',
  '--border': '--border',
  '--accent': '--accent',
  '--danger': '--danger',
  '--success': '--success',
  '--warning': '--warning',
  '--info': '--info',
  '--font-ui': '--font-ui',
  '--font-read': '--font-read',
  '--font-mono': '--font-mono',
}

/** The shortest a card is drawn, and the tallest: past it the rest is cut off. */
export const LEAST_HEIGHT = 140
export const MOST_HEIGHT = 1200

/** A picture's id in `files:<id>`: hex and dashes, so nothing else comes along. */
const FILE = String.raw`files:([0-9a-f-]{32,36})`

/** The start tags of cleaned HTML, whose attributes are all `name="value"`. */
const START_TAG = /<[a-z][^\s>]*(?:\s+[^\s=>]+="[^"]*")+\s*\/?>/gi
const PICTURE = new RegExp(String.raw`(\s(?:src|href|xlink:href)=")\s*${FILE}\s*"`, 'gi')
const STYLE_ATTRIBUTE = /(\sstyle=")([^"]*)"/gi
const CSS_PICTURE = new RegExp(
  String.raw`url\(\s*(?:"|'|&quot;|&#39;)?\s*${FILE}\s*(?:"|'|&quot;|&#39;)?\s*\)`,
  'gi',
)

/** The CSS with this device's address for each picture. */
export function picturesInCss(css: string, addressOf: (id: string) => string): string {
  return css.replace(CSS_PICTURE, (_, id: string) => `url('${addressOf(id)}')`)
}

/** The same for the HTML: in a tag's own attributes, never in the words. */
export function picturesInHtml(html: string, addressOf: (id: string) => string): string {
  const inAttribute = (id: string) => addressOf(id).replaceAll('&', '&amp;')
  return html.replace(START_TAG, (tag) =>
    tag
      .replace(PICTURE, (_, name: string, id: string) => `${name}${inAttribute(id)}"`)
      .replace(
        STYLE_ATTRIBUTE,
        (_, name: string, css: string) => `${name}${picturesInCss(css, inAttribute)}"`,
      ),
  )
}

/** The rule that carries the theme: rewritten in place when the theme changes. */
export function themeRule(valueOf: (token: string) => string, scheme: string): string {
  const values = Object.entries(THEME_TOKENS).map(([name, from]) => `${name}:${valueOf(from)};`)
  return `:root{color-scheme:${scheme};${values.join('')}}`
}

/** What every card starts from. A card's own rules come after and win. */
const BASE = `
html{overflow:hidden;background:transparent}
body{margin:0;color:var(--fg);background:transparent;font:14px/1.5 var(--font-ui);overflow-wrap:break-word}
*,*::before,*::after{box-sizing:border-box}
img,svg{max-width:100%}
[data-show="daily"]>:not([data-on]){display:none!important}
@media (prefers-reduced-motion:reduce){*,*::before,*::after{animation:none!important;transition:none!important}}
`

export interface Drawing {
  /** Cleaned HTML and CSS, with `files:` where a picture's address goes. */
  body: string
  style: string
  /** This device's address for a file. */
  addressOf: (id: string) => string
  /** The sources pictures and typefaces may load from, as the policy writes them. */
  pictures: string
  typefaces: string
  /** The `@font-face` rules for the app's own faces. */
  faces: string
  /** `themeRule`'s. */
  theme: string
}

/** The whole document, for the frame's `srcdoc`. */
export function cardDocument(d: Drawing): string {
  const policy = [
    "default-src 'none'",
    "style-src 'unsafe-inline'",
    `img-src ${d.pictures} data:`,
    `font-src ${d.typefaces} data:`,
    "form-action 'none'",
    "base-uri 'none'",
  ].join('; ')
  // A style element ends at the first `</style` whatever is around it. In CSS
  // the backslash is an escape that changes nothing.
  const css = (text: string) => text.replace(/<\/(?=style)/gi, '<\\/')
  return (
    '<!doctype html><html><head><meta charset="utf-8">' +
    `<meta http-equiv="Content-Security-Policy" content="${policy.replaceAll('"', '&quot;')}">` +
    `<style>${css(d.theme)}</style>` +
    `<style>${css(d.faces)}${BASE}</style>` +
    `<style>${css(picturesInCss(d.style, d.addressOf))}</style>` +
    `</head><body>${picturesInHtml(d.body, d.addressOf)}</body></html>`
  )
}

/**
 * Which of `count` things to show on a day, `YYYY-MM-DD`: the next one each
 * day, and the first again after the last.
 */
export function shownOn(day: string, count: number): number {
  if (count <= 0) return 0
  const days = Math.floor(Date.parse(`${day}T00:00:00Z`) / 86_400_000)
  return Number.isFinite(days) ? ((days % count) + count) % count : 0
}

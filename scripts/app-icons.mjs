// The icon of each app, for its own place in the dock, the taskbar and the
// Start menu (docs/plans/separate-apps.md). Run by `make app-icons`; what it
// writes is checked in, under crates/jatayu-app/icons/apps.
//
// Each is Jatayu's tile (icon.svg's own outline and margins) in the app's
// colour with the app bar's symbol in white. The names in a dock are cut
// short, so the icon is what a person goes by: the colours are the app's own
// from theme.css where those can be told apart at 32 pixels, and moved where
// they cannot -- Tasks, Files, Practice and Money are four near greens there.

import { readFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { SYMBOLS } from '../ui/src/lib/symbols.ts'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const icons = join(root, 'crates/jatayu-app/icons')

/** Lightness at the top and the bottom of the tile, chroma, hue. */
const APPS = {
  notes: { symbol: 'note', from: [0.8, 0.125, 222], to: [0.62, 0.135, 232] },
  todo: { symbol: 'check', from: [0.78, 0.19, 142], to: [0.58, 0.17, 146] },
  calendar: { symbol: 'calendar', light: true, from: [0.68, 0.21, 20], to: [0.58, 0.22, 24] },
  library: { symbol: 'book', from: [0.66, 0.2, 296], to: [0.47, 0.22, 292] },
  mail: { symbol: 'mail', from: [0.68, 0.17, 254], to: [0.49, 0.21, 262] },
  feed: { symbol: 'rss', from: [0.76, 0.18, 52], to: [0.63, 0.2, 40] },
  money: { symbol: 'wallet', from: [0.5, 0.09, 168], to: [0.32, 0.065, 172] },
  screentime: { symbol: 'hourglass', from: [0.5, 0.035, 262], to: [0.31, 0.035, 266] },
  files: { symbol: 'folder', from: [0.88, 0.165, 92], to: [0.76, 0.165, 76], ink: '#4a2c00' },
  health: { symbol: 'heart-pulse', from: [0.7, 0.21, 8], to: [0.57, 0.22, 12] },
  practice: { symbol: 'flashcards', from: [0.76, 0.115, 190], to: [0.55, 0.1, 196] },
  journal: { symbol: 'notebook', from: [0.56, 0.17, 336], to: [0.37, 0.14, 330] },
}

/** An oklch colour as sRGB hex: not every reader of an SVG knows oklch. */
function hex([l, c, h]) {
  const a = c * Math.cos((h * Math.PI) / 180)
  const b = c * Math.sin((h * Math.PI) / 180)
  const L = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const M = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const S = (l - 0.0894841775 * a - 1.291485548 * b) ** 3
  const linear = [
    4.0767416621 * L - 3.3077115913 * M + 0.2309699292 * S,
    -1.2684380046 * L + 2.6097574011 * M - 0.3413193965 * S,
    -0.0041960863 * L - 0.7034186147 * M + 1.707614701 * S,
  ]
  const byte = (v) => {
    const x = Math.min(1, Math.max(0, v))
    const s = x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055
    return Math.round(s * 255)
      .toString(16)
      .padStart(2, '0')
  }
  return `#${linear.map(byte).join('')}`
}

const master = readFileSync(join(icons, 'icon.svg'), 'utf8')
const tile = master.match(/<path id="tile" d="([^"]+)"/)?.[1]
if (!tile) throw new Error('icon.svg has no path called tile')

/** The symbol's strokes, which `Symbol.svelte` styles: written out here. */
const stroked = (art) =>
  art.replace(/<path class="s"(?: style="stroke-width:([\d.]+)")?/g, (_, width) => {
    const w = width ?? '2.3'
    return `<path fill="none" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"`
  })

/** The symbol, 24 units a side, in the middle of the tile. */
function drawn({ symbol, light, ink = '#fff', from }) {
  const size = 600
  const at = (1024 - size) / 2
  const open = `<g transform="translate(${at} ${at}) scale(${size / 24})"`
  if (light) {
    // A page torn off a calendar, with days for a date that would be wrong
    // tomorrow.
    const days = [0, 1, 2, 3, 4, 5]
      .map((i) => {
        const [x, y] = [6.2 + (i % 3) * 5.8, 12.4 + Math.floor(i / 3) * 5.6]
        return `<circle cx="${x}" cy="${y}" r="1.85" fill="${i === 4 ? hex(from) : '#8b8f9a'}"/>`
      })
      .join('')
    return `${open}>${days}</g>`
  }
  const { back, front, cut } = SYMBOLS[symbol]
  const mask = cut
    ? `<mask id="cut" maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24"><rect width="24" height="24" fill="#fff"/><g fill="#000" stroke="#000" stroke-width="0">${stroked(cut)}</g></mask>`
    : ''
  const paint = `fill="${ink}" stroke="${ink}" stroke-width="0"`
  return (
    `${open}>${mask}` +
    (back ? `<g ${paint} opacity=".5">${stroked(back)}</g>` : '') +
    `<g ${paint}${cut ? ' mask="url(#cut)"' : ''}>${stroked(front)}</g></g>`
  )
}

function icon(app) {
  const { from, to, light } = app
  const top = light ? '#ffffff' : hex(from)
  const bottom = light ? '#e4e6ec' : hex(to)
  // The band across the top of the calendar's page.
  const band = light
    ? `<clipPath id="in"><use href="#tile"/></clipPath><linearGradient id="band" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${hex(from)}"/><stop offset="1" stop-color="${hex(to)}"/></linearGradient>`
    : ''
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024"><defs>` +
    `<path id="tile" d="${tile}"/>` +
    `<linearGradient id="face" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${top}"/><stop offset="1" stop-color="${bottom}"/></linearGradient>${band}</defs>` +
    `<use href="#tile" y="14" fill="#000" opacity=".22"/>` +
    `<use href="#tile" fill="url(#face)"/>` +
    (light ? `<rect x="100" y="100" width="824" height="262" fill="url(#band)" clip-path="url(#in)"/>` : '') +
    `${drawn(app)}</svg>\n`
  )
}

const out = join(icons, 'apps')
mkdirSync(out, { recursive: true })
for (const [section, app] of Object.entries(APPS)) {
  writeFileSync(join(out, `${section}.svg`), icon(app))
}
console.log(`${Object.keys(APPS).length} icons in ${out}`)

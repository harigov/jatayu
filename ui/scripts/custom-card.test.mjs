// The document a custom card is drawn in (`lib/boards/custom-card.ts`): where
// its pictures come from, what its frame allows, and which of several it shows
// on a day. What the HTML may hold is decided in Rust and tested there
// (`jatayu_mail::custom_card`).

import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { load, makeCheck } from './harness.mjs'

const { check, ok, finish } = makeCheck()
const {
  modules: [cards, starters],
  close,
} = await load(['/src/lib/boards/custom-card.ts', '/src/lib/boards/card-starters.ts'])

const ID = '018f0000-0000-7000-8000-000000000001'
const at = (id) => `http://files.test/file/${id}?v=1&t=2`

// ── pictures ─────────────────────────────────────────────────────────

check(
  'a picture gets this device’s address',
  cards.picturesInHtml(`<img src="files:${ID}" alt="A hill">`, at),
  `<img src="http://files.test/file/${ID}?v=1&amp;t=2" alt="A hill">`,
)
check(
  'one in a drawing too, and in a style',
  cards.picturesInHtml(
    `<image xlink:href="files:${ID}"></image><p style="background: url(&quot;files:${ID}&quot;)">a</p>`,
    (id) => `/f/${id}`,
  ),
  `<image xlink:href="/f/${ID}"></image><p style="background: url('/f/${ID}')">a</p>`,
)
check(
  'words that look like one are words',
  cards.picturesInHtml(`<p>src="files:${ID}" url(files:${ID})</p>`, at),
  `<p>src="files:${ID}" url(files:${ID})</p>`,
)
check(
  'only a whole id is an address: nothing is added to it',
  cards.picturesInHtml(`<img src="files:${ID}/../../x">`, at),
  `<img src="files:${ID}/../../x">`,
)
for (const written of [`files:${ID}`, `"files:${ID}"`, `' files:${ID} '`]) {
  check(
    `in the CSS as ${written}`,
    cards.picturesInCss(`a{background:url(${written})}`, (id) => `/f/${id}`),
    `a{background:url('/f/${ID}')}`,
  )
}

// ── the document ─────────────────────────────────────────────────────

const drawing = {
  body: '<p>Hi</p>',
  style: 'p{color:red}</style><script>alert(1)</script>',
  addressOf: at,
  pictures: 'http://files.test/file/',
  typefaces: "'self' http://app.test",
  faces: '',
  theme: cards.themeRule((token) => `v${token}`, 'dark'),
}
const doc = cards.cardDocument(drawing)
check('CSS cannot close its own element', doc.match(/<\/style/g).length, 3)
ok('nor begin another', !/<\/style><script/.test(doc))
const policy = /http-equiv="Content-Security-Policy" content="([^"]*)"/.exec(doc)?.[1] ?? ''
ok('nothing loads unless it is named', policy.startsWith("default-src 'none'"))
ok('no script is ever named', !policy.includes('script-src'))
ok('pictures come from the vault’s files', policy.includes('img-src http://files.test/file/ data:'))
ok('the policy comes before anything it governs', doc.indexOf('http-equiv') < doc.indexOf('<style'))
ok(
  'the theme is the first rule, which a new theme rewrites',
  /<style>:root\{color-scheme:dark;/.test(doc),
)
ok('a card on the page is --bg-raised', doc.includes('--card:v--bg-raised;'))

// ── the frame ────────────────────────────────────────────────────────
//
// `allow-same-origin` lets the window measure a card. Beside `allow-scripts` it
// would let a card out of its sandbox, and beside `allow-popups` let a link open
// a window with the app's origin and no sandbox.

const here = dirname(fileURLToPath(import.meta.url))
const frame = readFileSync(join(here, '../src/components/cards/CustomFrame.svelte'), 'utf8')
check(
  'the sandbox is allow-same-origin and nothing beside it',
  [...frame.matchAll(/sandbox="([^"]*)"/g)].map((m) => m[1]),
  ['allow-same-origin'],
)
ok('the frame hears no pointer', /pointer-events: none/.test(frame))

// ── the day’s one of several ─────────────────────────────────────────

const days = ['2026-12-30', '2026-12-31', '2027-01-01', '2027-01-02']
const shown = days.map((day) => cards.shownOn(day, 3))
check('the next one each day, across a year', new Set(shown.slice(0, 3)).size, 3)
check('and the first again after the last', shown[3], shown[0])
check('nothing to choose from', cards.shownOn('2026-12-30', 0), 0)
check('no such day', cards.shownOn('soon', 3), 0)

// ── what a new one starts from ───────────────────────────────────────

const quote = starters.startFrom('quote', null)
ok('a quote changes by the day', quote.html.includes('data-show="daily"'))
const picture = starters.startFrom('picture', {
  id: ID,
  alt: starters.altOf('IMG-hills_at dusk.jpg'),
})
check('a picture is named for its file', picture.name, 'IMG hills at dusk')
const hill = { id: ID, alt: 'A hill' }
const card = '<style>p{}</style><p>a</p><STYLE>b{}</STYLE>'
const put = (before) => starters.pictureAt(card, card.indexOf(before), hill)
check('among the CSS it is an address', put('p{}'), `url(files:${ID})`)
check('in a second style too', put('b{}'), `url(files:${ID})`)
check('and a tag anywhere else', put('<p>'), `<img src="files:${ID}" alt="A hill">`)
check('at the end too', starters.pictureAt(card, card.length, hill).slice(0, 4), '<img')
ok('and is that file', picture.html.includes(`src="files:${ID}"`))
check(
  'a name cannot end the attribute it is in',
  starters.pictureTag({ id: ID, alt: '"><b>' }),
  `<img src="files:${ID}" alt="&quot;><b>">`,
)

await close()
finish('custom-card')

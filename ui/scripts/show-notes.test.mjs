// `lib/player/show-notes.ts`: an episode's show notes read into words, links and
// times. What it lets through is drawn in the app's own page, so the first
// thing held here is that nothing but words and web addresses comes out.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const {
  modules: [notes],
  close,
} = await load(['/src/lib/player/show-notes.ts'])
const { notesFrom, safeHref } = notes

const text = (value) => ({ nodeType: 3, nodeName: '#text', nodeValue: value, childNodes: [] })
/** An element: `el('a', { href }, 'words', el('b', {}, 'more'))`. */
const el = (name, attributes, ...children) => ({
  nodeType: 1,
  nodeName: name.toUpperCase(),
  nodeValue: null,
  childNodes: children.map((c) => (typeof c === 'string' ? text(c) : c)),
  getAttribute: (key) => attributes[key] ?? null,
})
const body = (...children) => el('body', {}, ...children)
const MIN = 60_000

// ── Blocks ───────────────────────────────────────────────────────────────
{
  const got = notesFrom(
    body(
      el('p', {}, 'A talk\n  about ', el('strong', {}, 'rivers'), '.'),
      el('h3', {}, 'In this episode'),
      el('ul', {}, el('li', {}, el('p', {}, 'Opening')), el('li', {}, 'Letters')),
      el('ol', {}, el('li', {}, 'One', el('ul', {}, el('li', {}, 'Under'))), el('li', {}, 'Two')),
      el('p', {}, ' '),
      el('p', {}, 'First line', el('br', {}), 'Second line'),
      'Loose words',
    ),
  )
  const seen = got.map((b) => [b.kind, b.mark ?? '', b.runs.map((r) => r.text).join('')])
  assert.deepEqual(seen, [
    ['text', '', 'A talk about rivers.'],
    ['heading', '', 'In this episode'],
    ['item', '•', 'Opening'],
    ['item', '•', 'Letters'],
    ['item', '1.', 'One'],
    ['item', '•', 'Under'],
    ['item', '2.', 'Two'],
    ['text', '', 'First line\nSecond line'],
    ['text', '', 'Loose words'],
  ])
  assert.deepEqual(got[0].runs[1], { strong: true, text: 'rivers' })
  assert.deepEqual([got[4].depth, got[5].depth], [1, 2])
}

// ── Nothing but words and web addresses ──────────────────────────────────
{
  const got = notesFrom(
    body(
      el('script', {}, 'steal()'),
      el('style', {}, 'p{}'),
      el('iframe', { src: 'https://a.example' }, 'frame'),
      el('p', {}, el('a', { href: 'javascript:steal()' }, 'Press me')),
      el('p', {}, el('a', { href: 'https://a.example/x' }, 'A site'), '<img onerror=x>'),
    ),
  )
  assert.deepEqual(got, [
    { kind: 'text', runs: [{ href: undefined, text: 'Press me' }] },
    {
      kind: 'text',
      runs: [{ href: 'https://a.example/x', text: 'A site' }, { text: '<img onerror=x>' }],
    },
  ])
  for (const bad of [
    'javascript:x',
    'data:text/html,x',
    'jatayu://news/x',
    '/relative',
    '',
    null,
  ]) {
    assert.equal(safeHref(bad), undefined, String(bad))
  }
  // Nothing in the player opens one: the address is there to be read instead.
  assert.equal(safeHref('mailto:a@b.example'), undefined)
  const mail = (words) =>
    notesFrom(body(el('p', {}, el('a', { href: 'mailto:a@b.example?subject=Hi' }, words))))
      .flatMap((b) => b.runs.map((r) => r.text))
      .join('')
  assert.equal(mail('Write to us'), 'Write to us (a@b.example)')
  assert.equal(mail('a@b.example'), 'a@b.example')
}

// ── Times ────────────────────────────────────────────────────────────────
{
  const times = (words, length = 0) =>
    notesFrom(body(el('p', {}, words)), length)
      .flatMap((b) => b.runs)
      .filter((r) => r.at !== undefined)
      .map((r) => [r.text, r.at])
  assert.deepEqual(times('0:00 Hello, (12:40) the main piece and [1:02:03] letters'), [
    ['0:00', 0],
    ['12:40', 12 * MIN + 40_000],
    ['1:02:03', 62 * MIN + 3_000],
  ])
  assert.deepEqual(times('75:10 is past the hour'), [['75:10', 75 * MIN + 10_000]])
  // Times of day, dates, ratios and versions are not places in the episode.
  assert.deepEqual(times('Live at 10:30 am or 7:15pm, 16:9, 2026-12-23, 1:2:3, 12:75'), [])
  assert.deepEqual(times('5:00 and 55:00', 50 * MIN), [['5:00', 5 * MIN]], 'none past its end')

  // A time that links to that moment somewhere else is a time here.
  const linked = notesFrom(body(el('a', { href: 'https://v.example/?t=90' }, '1:30')))
  assert.deepEqual(linked[0].runs, [{ at: 90_000, text: '1:30' }])
}

// ── Addresses written out ────────────────────────────────────────────────
{
  const [block] = notesFrom(body('See https://a.example/12:40/x, or (http://b.example).'))
  assert.deepEqual(block.runs, [
    { text: 'See ' },
    { href: 'https://a.example/12:40/x', text: 'https://a.example/12:40/x' },
    { text: ', or (' },
    { href: 'http://b.example/', text: 'http://b.example' },
    { text: ').' },
  ])
}

await close()
console.log('show-notes: all good')

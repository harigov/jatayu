// The document a phone makes a PDF of: it can load nothing and runs nothing,
// and its title is words.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module, close } = await load('/src/lib/shell/print-page.ts')
const { printPage } = module

try {
  const page = printPage({ title: 'A <b> & c', body: '<h1>Brief</h1>' }, 'h1 { margin: 0 }')
  assert.ok(page.includes("default-src 'none'; style-src 'unsafe-inline'; img-src data:"))
  assert.ok(page.includes('<title>A &lt;b&gt; &amp; c</title>'))
  assert.ok(page.includes('<style>h1 { margin: 0 }</style>'))
  assert.ok(page.includes('<div id="print-root"><h1>Brief</h1></div>'), 'styled as on a computer')
  console.log('print: all checks passed')
} finally {
  await close()
}

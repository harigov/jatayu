#!/usr/bin/env node
// A look at the lessons' world, for whoever is staging it:
//   node capture/look.mjs <section> <out.jpg> [--theme=dusk] [--phone] [--wait=2500] [--js='await page...; return ...']
// Prints what --js returns and the page's errors.
import { done } from './lib.mjs'
import { openWorld } from './world.mjs'

const [section, out, ...rest] = process.argv.slice(2)
const f = Object.fromEntries(rest.map((a) => { const [, k, v] = /^--([\w-]+)=?([\s\S]*)$/.exec(a); return [k, v || true] }))
const w = await openWorld({ section, theme: f.theme, ...(f.phone ? { mobile: true, viewport: { width: 393, height: 852 }, dpr: 2 } : { dpr: +(f.dpr ?? 1.5) }) })
await w.page.waitForTimeout(+(f.wait ?? 2500))
w.page.setDefaultTimeout(6000)
if (f.js) {
  const r = await new Function('page', `return (async () => { ${f.js} })()`)(w.page).catch((e) => `failed: ${e.message}`)
  if (r !== undefined) console.log(typeof r === 'string' ? r : JSON.stringify(r, null, 1))
  await w.page.waitForTimeout(500)
}
await w.page.screenshot({ path: out, type: 'jpeg', quality: 82, timeout: 45000 })
if (w.errors.length) console.log('page errors:', [...new Set(w.errors)].slice(0, 5))
await done()

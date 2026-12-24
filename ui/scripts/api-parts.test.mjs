// `api` is put together from a part for each domain, and a spread lets a
// later part replace an earlier one's call without a word. So a name is in one
// part and no other.
import { readdirSync } from 'node:fs'
import { load, makeCheck, stubBrowser } from './harness.mjs'

const { check, finish } = makeCheck()
stubBrowser({
  window: true,
  localStorage: true,
  matchMedia: true,
  document: true,
  navigator: true,
  location: true,
  createObjectURL: () => 'blob:stub',
})

const files = [
  ...readdirSync(new URL('../src/lib/api', import.meta.url))
    .filter((f) => !['transport.ts', 'media.ts'].includes(f))
    .map((f) => `/src/lib/api/${f}`),
  '/src/lib/generated/api.ts',
]
const { modules, close } = await load(['/src/lib/api.ts', ...files], { svelte: true })
const [{ api }, ...parts] = modules

const where = new Map()
const twice = []
parts.forEach((module, i) => {
  for (const part of Object.values(module)) {
    for (const name of Object.keys(part)) {
      if (where.has(name)) twice.push(`${name}: ${where.get(name)} and ${files[i]}`)
      where.set(name, files[i])
    }
  }
})
check('no name is in two parts', twice, [])
check(
  'and api has every part, so none is left out of the spread',
  [...where.keys()].filter((name) => !(name in api)),
  [],
)

await close()
finish('api-parts')

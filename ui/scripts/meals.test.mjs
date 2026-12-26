// Logging a meal: the rules in `lib/health/meals.ts`, and one sitting of it
// (`meal-draft.svelte.ts`) driven through the mock, whose stand-in model is
// unsure of a pizza, sees no food in a laptop and fails on "fail".

import assert from 'node:assert/strict'
import { load, stubBrowser } from './harness.mjs'

const stored = new Map()

stubBrowser({
  window: globalThis,
  localStorage: {
    getItem: (key) => stored.get(key) ?? null,
    setItem: (key, value) => stored.set(key, String(value)),
    removeItem: (key) => stored.delete(key),
  },
  matchMedia: true,
  document: {
    querySelector: () => null,
    documentElement: {
      style: { setProperty: () => {} },
      classList: { toggle: () => {} },
      setAttribute: () => {},
      removeAttribute: () => {},
    },
    addEventListener: () => {},
  },
  location: new URL('http://localhost/?unlocked=1'),
  createObjectURL: () => 'blob:stub',
})
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'node', language: 'en-US' },
  configurable: true,
})

const {
  modules: [
    meals,
    helpers,
    draftModule,
    stateModule,
    apiModule,
    agentModule,
    healthModule,
    typesModule,
  ],
  close,
} = await load(
  [
    '/src/lib/health/meals.ts',
    '/src/lib/health/health.ts',
    '/src/lib/health/meal-draft.svelte.ts',
    '/src/lib/state.svelte.ts',
    '/src/lib/api.ts',
    '/src/lib/assistant/agent.svelte.ts',
    '/src/lib/health/health.svelte.ts',
    '/src/lib/types.ts',
  ],
  { svelte: true },
)
const {
  amountText,
  mealMoment,
  mealName,
  nextAmount,
  ownMatches,
  saidAs,
  usualMeals,
  whenPhotographed,
  withAmount,
  withUnit,
  wordsOf,
} = meals
const { newMeal, itemFor } = helpers
const { MealDraft } = draftModule
const { app } = stateModule
const { api } = apiModule
const { agent } = agentModule
const { health } = healthModule
const { VaultError } = typesModule

// ── the rules ────────────────────────────────────────────────────────

const none = { kcal: 0, proteinG: 0, carbsG: 0, fatG: 0, extra: {} }
const had = (name, slot, day, foods = [name]) => ({
  id: `${name}-${day}`,
  name,
  slot,
  at: `2026-12-${String(day).padStart(2, '0')}T12:00:00Z`,
  offsetMin: 0,
  items: foods.map((f) => ({ name: f, amount: 1, unit: 'g', nutrients: none })),
})

{
  const list = [
    had('Soup', 'dinner', 1),
    had('Porridge', 'breakfast', 2),
    had('porridge ', 'breakfast', 3, ['Porridge']),
    had('Toast', 'breakfast', 4),
    had('Salad', 'lunch', 5),
    had('Salad', 'lunch', 6),
    had('Salad', 'lunch', 7),
    had('Waiting', 'breakfast', 8, []),
  ]
  const usual = usualMeals(list, 'breakfast')
  assert.deepEqual(
    usual.map((m) => m.name),
    ['porridge ', 'Toast', 'Salad', 'Soup'],
    'this time of day, then the often had; two alike are one, the latest; unfilled left out',
  )
  assert.equal(usualMeals(list, 'breakfast', 1).length, 1)
}

{
  const own = [{ name: 'Steel-cut oats' }, { name: 'Oatmeal' }, { name: 'Rice', brand: 'Oatley' }]
  assert.deepEqual(
    ownMatches(own, 'oat').map((f) => f.name),
    ['Oatmeal', 'Steel-cut oats', 'Rice'],
  )
  assert.deepEqual(ownMatches(own, 'oats steel').length, 1, 'every word, in any order')
  assert.deepEqual(ownMatches(own, '  '), [])
}

assert.equal(nextAmount(2, 'slice', 1), 3)
assert.equal(nextAmount(2, 'slice', -1), 1)
assert.equal(nextAmount(1, 'slice', -1), 0.5)
assert.equal(nextAmount(0.5, 'slice', 1), 1)
assert.equal(nextAmount(0.5, 'slice', -1), 0.5, 'never nothing')
assert.equal(nextAmount(0.25, 'cup', -1), 0.25, 'down never goes up')
assert.equal(nextAmount(180, 'g', 1), 190)
assert.equal(nextAmount(180, 'g', -1), 170)
assert.equal(nextAmount(50, 'ml', 1), 60)
assert.equal(nextAmount(50, 'ml', -1), 45)
assert.equal(nextAmount(5, 'g', -1), 4)
assert.equal(nextAmount(3, 'g', -1), 2, 'three grams of oil, less, is not five')
assert.equal(nextAmount(4, 'g', 1), 5)
assert.equal(nextAmount(1, 'g', -1), 1, 'never nothing')
assert.equal(nextAmount(0.4, 'g', -1), 0.4, 'down never goes up')

{
  const item = {
    name: 'Pizza',
    amount: 2,
    unit: 'slice',
    grams: 250,
    nutrients: { ...none, kcal: 600 },
    estimated: true,
  }
  const one = withAmount(item, undefined, 1)
  assert.equal(one.grams, 125)
  assert.equal(one.nutrients.kcal, 300)
  assert.equal(withAmount(item, undefined, 0), item, 'nothing is Remove, not an amount')
  assert.equal(withUnit(item, undefined, 'g').amount, 250)

  const food = {
    id: 'f',
    name: 'Bread',
    brand: '',
    source: { type: 'own' },
    per100g: { ...none, kcal: 250 },
    servings: [{ name: 'slice', grams: 40 }],
  }
  const bread = itemFor(food, 2, 'slice')
  assert.equal(withAmount(bread, food, 3).grams, 120)
  assert.equal(withAmount(bread, food, 3).nutrients.kcal, 300)
  assert.equal(withUnit(bread, food, 'g').amount, 80)
  assert.equal(withUnit(withUnit(bread, food, 'g'), food, 'slice').amount, 2)
}

assert.equal(amountText(2, 'slice'), '2 slices')
assert.equal(amountText(1, 'slice'), '1 slice')
assert.equal(amountText(180, 'g'), '180 g')
assert.equal(amountText(2, 'box'), '2 boxes')
assert.equal(amountText(3, 'berry'), '3 berries')
assert.equal(amountText(2, 'tbsp'), '2 tbsp')
assert.equal(amountText(1, '1 cup'), '1 cup')
assert.equal(amountText(2, '1 cup'), '2 cups')
assert.equal(amountText(1, '2 cookies'), '2 cookies')
assert.equal(amountText(1.5, '1 cup (240 g)'), '1.5 × 1 cup (240 g)')

assert.equal(mealName([], 'Lunch'), 'Lunch')
assert.equal(mealName([{ name: 'Rice' }, { name: 'Dal' }], 'Lunch'), 'Rice, Dal')
assert.equal(
  mealName([{ name: 'a' }, { name: 'b' }, { name: 'c' }, { name: 'd' }], 'Lunch'),
  'a, b and 2 more',
)

for (const words of ['two eggs', `${'a long account of lunch '.repeat(8)}`.trim()]) {
  const said = saidAs(words)
  assert.ok(said.name.length <= 91)
  assert.equal(wordsOf(said), words)
}

{
  const now = new Date(2026, 11, 25, 19, 40)
  const yesterday = new Date(2026, 11, 24, 13, 0)
  assert.equal(whenPhotographed(yesterday.toISOString(), now)?.getTime(), yesterday.getTime())
  assert.equal(whenPhotographed(new Date(2026, 10, 1).toISOString(), now), null, 'too old')
  assert.equal(whenPhotographed(new Date(2026, 11, 26).toISOString(), now), null, 'the future')
  assert.equal(whenPhotographed('not a time', now), null)
  assert.equal(whenPhotographed(null, now), null)

  const at = (m) => [m.at.getDate(), m.at.getHours(), m.at.getMinutes(), m.slot]
  assert.deepEqual(at(mealMoment(now)), [25, 19, 40, 'dinner'])
  assert.deepEqual(at(mealMoment(now, '2026-12-20')), [20, 12, 30, 'lunch'])
  assert.deepEqual(at(mealMoment(now, '2026-12-25', 'breakfast')), [25, 8, 0, 'breakfast'])
  assert.deepEqual(at(mealMoment(now, undefined, 'dinner')), [25, 19, 40, 'dinner'])
}

// ── one sitting ──────────────────────────────────────────────────────

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

async function until(what, condition) {
  for (let i = 0; i < 200; i++) {
    if (await condition()) return
    await sleep(20)
  }
  assert.fail(`never happened: ${what}`)
}

const mealOf = async (id) =>
  (
    await api.listMeals(
      new Date(Date.now() - 2 * 86_400_000).toISOString(),
      new Date(Date.now() + 86_400_000).toISOString(),
    )
  ).find((m) => m.id === id)

const trashed = async (name) =>
  (
    await api.listFiles({ origin: 'health', status: 'trashed', sort: 'added', descending: true })
  ).files.some((f) => f.name === name)

const sitting = (words = '') => {
  const draft = new MealDraft(newMeal(), false)
  draft.words = words
  return draft
}

await app.start()
await agent.loadSettings()

// Words become a list, with what else it could be.
{
  const draft = sitting('tandoori pizza, 2 slices')
  assert.equal(draft.canEstimate, true, 'the mock has a model set up')
  await draft.look()
  assert.equal(draft.stage, 'check')
  const [line] = draft.lines
  assert.equal(line.item.amount, 2)
  assert.equal(line.choices.length, 2)

  // Another of them keeps how much there was, and offers the old one back.
  draft.setAmount(line.key, 1)
  const was = draft.lines[0].item.name
  draft.swap(line.key, draft.lines[0].choices[0])
  assert.notEqual(draft.lines[0].item.name, was)
  assert.equal(draft.lines[0].item.amount, 1)
  assert.equal(draft.lines[0].choices[0].name, was)
  draft.dispose()
}

// No food in it: back to asking, saying what was seen.
{
  const draft = sitting('a laptop')
  await draft.show(new File(['x'], 'desk.jpg', { type: 'image/jpeg' }))
  await draft.look()
  assert.equal(draft.stage, 'ask')
  assert.match(draft.problem, /looks like a laptop on a desk, not food/)
  draft.dispose()
  await until('the photo of no meal is trashed', () => trashed('desk.jpg'))
}

// A failure keeps the words.
{
  const draft = sitting('fail')
  await draft.look()
  assert.equal(draft.stage, 'ask')
  assert.equal(draft.words, 'fail')
  assert.match(draft.problem, /OpenRouter/)
  draft.dispose()
}

// Nobody waits: kept as said, and filled in behind.
let filled
{
  const draft = sitting('tandoori pizza, 2 slices')
  assert.equal(await draft.save(), true)
  draft.dispose()
  await until('the foods are filled in', async () => {
    filled = await mealOf(draft.base.id)
    return !!filled && filled.items.length > 0
  })
}
{
  // With nobody to ask, it stays a meal with no foods yet.
  const draft = sitting('fail')
  assert.equal(await draft.save(), true)
  draft.dispose()
  const kept = await mealOf(draft.base.id)
  assert.equal(kept.name, 'fail')
  assert.deepEqual(kept.items, [])
}

// A usual one, logged again with one press.
{
  const draft = sitting()
  assert.equal(await draft.logAgain(filled), true)
  const again = await mealOf(draft.base.id)
  assert.notEqual(again.id, filled.id)
  assert.equal(again.name, filled.name)
  assert.equal(again.items.length, filled.items.length)
  await health.dropMeal(again.id)
  assert.equal(await mealOf(again.id), undefined, 'and taken back')
}

// A photo on no meal does not stay in Files.
{
  const draft = sitting()
  await draft.show(new File(['x'], 'unsaved.jpg', { type: 'image/jpeg' }))
  await draft.look()
  assert.equal(draft.stage, 'check')
  assert.equal(await trashed('unsaved.jpg'), false)
  draft.dispose()
  await until('it is trashed', () => trashed('unsaved.jpg'))
}

// A photo still on its way when the sheet closes does not stay in Files.
{
  const draft = sitting()
  await draft.show(new File(['x'], 'left.jpg', { type: 'image/jpeg' }))
  const going = draft.look()
  draft.dispose()
  await going
  await until('it is trashed', () => trashed('left.jpg'))
}

// One saved as the sheet closes keeps its photo.
{
  const draft = sitting()
  await draft.show(new File(['x'], 'kept.jpg', { type: 'image/jpeg' }))
  const saving = draft.save()
  draft.dispose()
  assert.equal(await saving, true)
  let kept
  await until('the foods are filled in', async () => {
    kept = await mealOf(draft.base.id)
    return !!kept && kept.items.length > 0
  })
  assert.ok(kept.photo)
  assert.equal((await api.getFile(kept.photo)).file.status.state, 'present')
}

// A photo put beside a list changes nothing else, and its foods can be added.
{
  const draft = sitting('two eggs')
  await draft.look()
  const count = draft.lines.length
  const at = [draft.date, draft.time, draft.slot]
  await draft.show(new File(['x'], 'beside.jpg', { type: 'image/jpeg' }))
  assert.equal(draft.lines.length, count)
  assert.equal(draft.picture.unread, true, 'its foods are on offer')

  const real = api.estimateMeal
  api.estimateMeal = async () => {
    throw new VaultError('network', 'Couldn’t reach OpenRouter.')
  }
  await draft.lookAtPicture()
  api.estimateMeal = real
  assert.match(draft.problem, /OpenRouter/)
  assert.equal(draft.revising, false)
  assert.equal(draft.picture.unread, true, 'still on offer after a failure')

  await draft.lookAtPicture()
  assert.ok(draft.lines.length > count)
  assert.equal(draft.picture.unread, false)
  assert.equal(draft.problem, '')
  assert.deepEqual([draft.date, draft.time, draft.slot], at)
  assert.equal(await draft.save(), true)
  draft.dispose()
  assert.ok((await mealOf(draft.base.id)).photo, 'and it is kept with the meal')
}

// A photo put beside a list is not sent with a correction of the list.
{
  const draft = sitting('two eggs')
  await draft.look()
  await draft.show(new File(['x'], 'beside-too.jpg', { type: 'image/jpeg' }))
  const real = api.estimateMeal
  const sent = []
  api.estimateMeal = (words, photo, change, items) => {
    sent.push(photo)
    return real(words, photo, change, items)
  }
  draft.fix = 'three eggs'
  await draft.revise()
  assert.deepEqual(sent, [null])
  assert.equal(draft.picture.unread, true, 'its foods are still on offer')
  await draft.lookAtPicture()
  draft.fix = 'three eggs'
  await draft.revise()
  api.estimateMeal = real
  assert.ok(sent[2], 'once they are on the list it helps to put them right')
  draft.dispose()
}

// A photo pasted while the words are being estimated has not been looked at.
{
  const draft = sitting('two eggs')
  const going = draft.look()
  await draft.show(new File(['x'], 'pasted.jpg', { type: 'image/jpeg' }))
  await going
  assert.equal(draft.stage, 'ask', 'asked again, with the photo')
  assert.equal(draft.words, 'two eggs')
  assert.equal(draft.picture.unread, true)
  draft.dispose()
}

// The photo's foods, once estimated, are not offered again.
{
  const draft = sitting()
  await draft.show(new File(['x'], 'plate.jpg', { type: 'image/jpeg' }))
  await draft.look()
  assert.equal(draft.picture.unread, false)
  draft.dispose()
}

// An answer from the words alone says so, until one that isn't.
{
  const draft = sitting('unseen soup')
  await draft.show(new File(['x'], 'soup.jpg', { type: 'image/jpeg' }))
  await draft.look()
  assert.equal(draft.stage, 'check')
  assert.equal(draft.unseen, true)
  assert.equal(await draft.lookAlso('an apple'), true)
  assert.equal(draft.unseen, false)
  draft.dispose()
}

// A computer on the release before has nothing to ask.
{
  const real = api.estimateMeal
  api.estimateMeal = async () => {
    throw new VaultError('unknown_command', 'unknown command estimate_meal')
  }
  const update = 'Update Jatayu on your computer to have it estimate meals.'
  const draft = sitting('soup')
  await draft.look()
  assert.equal(draft.problem, update)
  draft.problem = ''
  assert.equal(await draft.lookAlso('bread'), false)
  assert.equal(draft.problem, update)
  draft.dispose()
  api.estimateMeal = real
}

// A meal deleted elsewhere while it is open is not brought back without a word.
{
  const draft = new MealDraft(filled, true)
  await api.deleteMeal(filled.id)
  assert.equal(await draft.save(), false)
  assert.equal(draft.problem, 'This meal was deleted on another device. Save again to keep it.')
  assert.equal(await mealOf(filled.id), undefined)
  assert.equal(await draft.save(), true)
  assert.ok(await mealOf(filled.id), 'a second press keeps it')
  draft.dispose()
}

// Closed while a stored meal is being saved with a photo, it keeps the photo.
{
  const draft = new MealDraft(filled, true)
  await draft.show(new File(['x'], 'closing.jpg', { type: 'image/jpeg' }))
  await draft.lookAtPicture()
  const saving = draft.save()
  draft.dispose()
  assert.equal(await saving, true)
  const { photo } = await mealOf(filled.id)
  assert.ok(photo)
  await sleep(300)
  assert.equal((await api.getFile(photo)).file.status.state, 'present')
  assert.equal(await trashed('closing.jpg'), false)
}

// Not being able to look doesn't stop the save.
{
  const draft = new MealDraft(filled, true)
  const real = api.listMeals
  api.listMeals = async () => {
    api.listMeals = real
    throw new VaultError('network', 'Couldn’t reach your computer.')
  }
  assert.equal(await draft.save(), true)
  draft.dispose()
}

// A meal had before, added to a list, is its foods copied.
{
  const draft = sitting()
  draft.adding = true
  draft.addMeal(filled)
  draft.addMeal(filled)
  assert.equal(draft.adding, false)
  assert.equal(draft.stage, 'check')
  assert.equal(draft.lines.length, filled.items.length * 2)
  assert.equal(new Set(draft.lines.map((l) => l.key)).size, draft.lines.length)
  const amount = filled.items[0].amount
  draft.setAmount(draft.lines[0].key, amount + 3)
  assert.equal(filled.items[0].amount, amount, 'the meal had before is as it was')
  draft.dispose()
}

await close()
console.log('meals: all checks passed')
// `app.start()` arms the idle-vault poll, which would hold the process open.
process.exit(0)

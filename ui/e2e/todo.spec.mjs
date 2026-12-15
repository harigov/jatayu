// Todo, on the mock's tasks: adding one, the shorthand the field understands,
// finishing one, and the ways of looking at the list.
//
// The mock's list is seeded relative to the day, so nothing here counts on a
// number: a test reads a count, does something, and reads it again.

import { desktopOnly, expect, open, test } from './support.mjs'

desktopOnly()

/** The number in a tab or a sidebar button's name: "Open 2" is 2, and "Done"
 *  with nothing after it is none. */
async function count(locator) {
  const found = ((await locator.textContent()) ?? '').match(/(\d+)\s*$/)
  return found ? Number(found[1]) : 0
}

/** Counts are filled in a moment after the first paint: wait for the two that
 *  are always there. */
async function loaded(page) {
  await expect(page.getByRole('button', { name: /^All tasks \d/ })).toBeVisible()
  await expect(page.getByRole('tab', { name: /^Open \d/ })).toBeVisible()
}

const allTasks = (page) => page.getByRole('button', { name: /^All tasks/ })
const add = (page) => page.getByRole('textbox', { name: 'Add a task' })

test('a task typed into the field is added to the list', async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'todo')
  await loaded(page)
  const before = await count(allTasks(page))

  await add(page).fill('Buy oat milk')
  await add(page).press('Enter')

  await expect(add(page)).toHaveValue('')
  await expect.poll(() => count(allTasks(page))).toBe(before + 1)
  await allTasks(page).click()
  await expect(page.getByText('Buy oat milk').first()).toBeVisible()
  expect(errors).toEqual([])
})

test('an empty field adds nothing', async ({ page, isMobile }) => {
  await open(page, isMobile, 'todo')
  await loaded(page)
  const before = await count(allTasks(page))
  await add(page).press('Enter')
  await add(page).fill('   ')
  await add(page).press('Enter')
  expect(await count(allTasks(page))).toBe(before)
})

test('a #tag in a new task becomes a tag to filter by', async ({ page, isMobile }) => {
  await open(page, isMobile, 'todo')
  await loaded(page)
  const tags = page.getByRole('combobox', { name: 'Tag' })
  await expect(tags.getByRole('option', { name: 'errands' })).toHaveCount(0)

  await add(page).fill('Post the parcel #errands !high')
  await add(page).press('Enter')

  await expect(tags.getByRole('option', { name: 'errands' })).toHaveCount(1)
  // The shorthand is not left in the title.
  await allTasks(page).click()
  await expect(page.getByText('Post the parcel').first()).toBeVisible()
  await expect(page.getByText('#errands !high')).toHaveCount(0)
})

test('finishing a task moves it from open to done', async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'todo')
  await loaded(page)
  const open_ = page.getByRole('tab', { name: /^Open/ })
  const done = page.getByRole('tab', { name: /^Done/ })
  const [wasOpen, wasDone] = [await count(open_), await count(done)]

  await page.getByRole('button', { name: 'Mark as done' }).first().click()

  await expect.poll(() => count(open_)).toBe(wasOpen - 1)
  await expect.poll(() => count(done)).toBe(wasDone + 1)
  expect(errors).toEqual([])
})

test('the status tabs show the open tasks, the done ones, or all of them', async ({
  page,
  isMobile,
}) => {
  await open(page, isMobile, 'todo')
  await loaded(page)
  await allTasks(page).click()
  const tabs = {
    open: page.getByRole('tab', { name: /^Open/ }),
    done: page.getByRole('tab', { name: /^Done/ }),
    all: page.getByRole('tab', { name: /^All \d/ }),
  }
  // The view's own counts arrive a moment after the view does.
  await expect(tabs.done).toHaveText(/Done\s*\d/)
  const [nOpen, nDone, nAll] = [
    await count(tabs.open),
    await count(tabs.done),
    await count(tabs.all),
  ]
  expect(nOpen + nDone).toBe(nAll)
  expect(nDone).toBeGreaterThan(0)

  await tabs.done.click()
  await expect(tabs.done).toHaveAttribute('aria-selected', 'true')
  // A finished task is offered to be reopened, not finished again.
  await expect(page.getByRole('button', { name: 'Mark as done' })).toHaveCount(0)

  await tabs.all.click()
  await expect(tabs.all).toHaveAttribute('aria-selected', 'true')
})

test('the board shows the same tasks in columns, and the list brings them back', async ({
  page,
  isMobile,
  errors,
}) => {
  await open(page, isMobile, 'todo')
  await loaded(page)
  await allTasks(page).click()

  await page.getByRole('button', { name: 'Board view' }).click()
  await expect(page.getByRole('region', { name: 'Backlog' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Board view' })).toHaveAttribute(
    'aria-pressed',
    'true',
  )

  await page.getByRole('button', { name: 'List view' }).click()
  await expect(page.getByRole('region', { name: 'Backlog' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'List view' })).toHaveAttribute(
    'aria-pressed',
    'true',
  )
  expect(errors).toEqual([])
})

test('the sidebar looks at Today, Upcoming and Inbox in turn', async ({ page, isMobile }) => {
  await open(page, isMobile, 'todo')
  await loaded(page)
  for (const view of ['Upcoming', 'Inbox', 'Today']) {
    await page.getByRole('button', { name: new RegExp(`^${view}`) }).click()
    await expect(page.getByRole('heading', { level: 1 })).toContainText(view)
  }
})

test('the top bar filters the tasks as you type', async ({ page, isMobile }) => {
  await open(page, isMobile, 'todo')
  await loaded(page)
  await allTasks(page).click()
  const filter = page.getByRole('combobox', { name: 'Filter tasks' })
  await filter.fill('van')
  await expect(page.getByText('Book the van').first()).toBeVisible()
  await expect(page.getByText('Ring the dentist back')).toHaveCount(0)
})

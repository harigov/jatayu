// Goals: the page above the tasks that says what they are for.
//
// Reached from Todo's sidebar ("All goals"). A goal belongs to an area (Work,
// Parent, Health, ...), has a status, and holds projects whose tasks count
// towards it.

import { desktopOnly, expect, open, test } from './support.mjs'

desktopOnly()

async function openGoals(page, isMobile) {
  await open(page, isMobile, 'todo')
  await page.getByRole('button', { name: /All goals/ }).click()
  const main = page.getByRole('main')
  await expect(main.getByRole('heading', { name: 'Goals', level: 1 })).toBeVisible()
  return main
}

test('the goals are listed under the area each belongs to', async ({ page, isMobile, errors }) => {
  const main = await openGoals(page, isMobile)
  await expect(main.getByText(/\d+ open goals?/)).toBeVisible()
  for (const area of ['Work', 'Parent', 'Health', 'Friends', 'Myself']) {
    await expect(
      main.getByRole('button', { name: new RegExp(`${area} \\d+ goals?`) }),
    ).toBeVisible()
  }
  await expect(main.getByRole('button', { name: /^Run 10k without stopping/ })).toBeVisible()
  expect(errors).toEqual([])
})

test('a goal opens with its area and status', async ({ page, isMobile }) => {
  const main = await openGoals(page, isMobile)
  await main.getByRole('button', { name: /^Run 10k without stopping/ }).click()
  // The goal opens in a pane beside the list.
  const goal = main.getByRole('complementary').filter({
    has: page.getByRole('heading', { level: 2, name: 'Run 10k without stopping' }),
  })
  await expect(goal).toBeVisible()
  await expect(goal.getByRole('combobox', { name: 'Area' }).locator('option:checked')).toHaveText(
    /Health/,
  )
  await expect(goal.getByRole('combobox', { name: 'Status' }).locator('option:checked')).toHaveText(
    'Active',
  )
})

test('a goal can be added under an area, and opens', async ({ page, isMobile }) => {
  const main = await openGoals(page, isMobile)
  const add = main.getByRole('textbox', { name: 'Something you want under Myself…' })
  await add.fill('Learn to sail')
  await add.press('Enter')
  await expect(main.getByRole('heading', { level: 2, name: 'Learn to sail' })).toBeVisible()
  await expect(main.getByRole('button', { name: /^Learn to sail never touched/ })).toBeVisible()
})

test('a goal can be put on hold', async ({ page, isMobile }) => {
  const main = await openGoals(page, isMobile)
  await main.getByRole('button', { name: /^Run 10k without stopping/ }).click()
  const status = main.getByRole('combobox', { name: 'Status' })
  await status.selectOption({ label: 'Paused' })
  await expect(status.locator('option:checked')).toHaveText('Paused')
  await expect(
    main.getByRole('button', { name: /^Run 10k without stopping.*Paused/ }),
  ).toBeVisible()
})

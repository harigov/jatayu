// Journal, on the mock's entries: the calendar of days written, the journals
// on the left, and opening what was written.

import { desktopOnly, expect, open, test } from './support.mjs'

desktopOnly()

const heading = (page) => page.getByRole('heading', { level: 1 })
const editor = (page) => page.getByRole('textbox', { name: 'Title' })

test('the days with an entry can be opened and the days without cannot', async ({
  page,
  isMobile,
}) => {
  await open(page, isMobile, 'journal')
  const days = page.getByRole('grid', { name: 'Entries by day' })
  const written = days.getByRole('button', { name: /has an entry$/ })
  const empty = days.getByRole('button', { name: /nothing written$/ })
  await expect(written.first()).toBeEnabled()
  await expect(empty.first()).toBeDisabled()
  expect(await written.count()).toBeGreaterThan(0)
})

test("today's entry opens in the editor", async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'journal')
  await page.getByRole('button', { name: "Today's entry" }).first().click()
  await expect(editor(page)).toHaveValue('First frost')
  await expect(page.getByText(/The grass was stiff underfoot/).first()).toBeVisible()
  expect(errors).toEqual([])
})

test('an entry in the list opens, and so does the next one', async ({ page, isMobile }) => {
  await open(page, isMobile, 'journal')
  await page.getByRole('button', { name: /^A slow Sunday/ }).click()
  await expect(editor(page)).toHaveValue('A slow Sunday')
  await expect(page.getByText(/Bread, coffee, and most of a book/).first()).toBeVisible()

  await page.getByRole('button', { name: /^Arriving in Lisbon/ }).click()
  await expect(editor(page)).toHaveValue('Arriving in Lisbon')
})

test('each journal and the starred entries narrow the list', async ({ page, isMobile }) => {
  await open(page, isMobile, 'journal')
  const nav = page.getByRole('navigation').filter({ hasText: 'Journals' })

  await nav.getByRole('button', { name: /^✈️ Travel$/ }).click()
  await expect(heading(page)).toHaveText('Travel')
  await expect(page.getByRole('button', { name: /Arriving in Lisbon/ })).toBeVisible()
  await expect(page.getByRole('button', { name: /A slow Sunday/ })).toHaveCount(0)

  await nav.getByRole('button', { name: 'Starred' }).click()
  await expect(heading(page)).toHaveText('Starred')

  await nav.getByRole('button', { name: /^All entries/ }).click()
  await expect(heading(page)).toHaveText('All entries')
  await expect(page.getByRole('button', { name: /A slow Sunday/ })).toBeVisible()
})

test("the assistant's own journal is kept apart from yours", async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'journal')
  await page.getByRole('button', { name: /^✨ Robin's journal$/ }).click()
  await expect(heading(page)).toContainText("Robin's journal")
  expect(errors).toEqual([])
})

// Notes, on the mock's: finding one, reading one, writing one, and what the
// sidebar does with the ones that are not written yet (a call being
// transcribed, an assistant's proposal).

import { desktopOnly, expect, open, test } from './support.mjs'

desktopOnly()

const search = (page) => page.getByRole('combobox', { name: 'Search notes' })
const editor = (page) => page.getByRole('region', { name: 'Note editor' })
/** The sidebar's note rows: every row is a button whose name starts with its
 *  title. */
const row = (page, title) => page.getByRole('button', { name: new RegExp(`^${title}`) })
const howMany = (page) => page.getByText(/^\d+ (notes?|results?)$/)

test('searching narrows the list to what matches, and clearing brings it back', async ({
  page,
  isMobile,
  errors,
}) => {
  await open(page, isMobile, 'notes')
  await expect(howMany(page)).toContainText('notes')

  await search(page).fill('sourdough')
  await expect(howMany(page)).toHaveText('1 result')
  await expect(row(page, 'Sourdough')).toBeVisible()
  await expect(row(page, 'Sourdough').locator('mark')).toHaveText('Sourdough')
  await expect(row(page, 'Design sync')).toHaveCount(0)

  await search(page).fill('')
  await expect(howMany(page)).toContainText('notes')
  await expect(row(page, 'Design sync')).toBeVisible()
  expect(errors).toEqual([])
})

test('a search that matches nothing says so', async ({ page, isMobile }) => {
  await open(page, isMobile, 'notes')
  await search(page).fill('zzzz no such note')
  await expect(howMany(page)).toHaveText(/^(0 results|No results)$/)
})

test('a tag in the sidebar shows only the notes with it', async ({ page, isMobile }) => {
  await open(page, isMobile, 'notes')
  const tag = page.getByRole('group', { name: 'Tags' }).getByRole('button', { name: /^# recipes/ })
  await tag.click()
  await expect(row(page, 'Sourdough')).toBeVisible()
  await expect(row(page, 'Pasta e ceci')).toBeVisible()
  await expect(row(page, 'Design sync')).toHaveCount(0)
})

test('the tabs split the notes by who made them', async ({ page, isMobile }) => {
  await open(page, isMobile, 'notes')
  const tabs = page.getByRole('tablist', { name: 'Show notes by' })
  await tabs.getByRole('tab', { name: /^Meetings/ }).click()
  await expect(tabs.getByRole('tab', { name: /^Meetings/ })).toHaveAttribute(
    'aria-selected',
    'true',
  )
  await expect(row(page, 'Design sync')).toBeVisible()
  await expect(row(page, 'Sourdough')).toHaveCount(0)

  await tabs.getByRole('tab', { name: /^All/ }).click()
  await expect(row(page, 'Sourdough')).toBeVisible()
})

test('opening a note shows its title, tags and text', async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'notes')
  await expect(page.getByText('Pick a note')).toBeVisible()

  await row(page, 'Sourdough').click()
  await expect(editor(page).getByRole('textbox', { name: 'Title' })).toHaveValue(
    /^Sourdough, the version that works/,
  )
  await expect(editor(page).getByRole('button', { name: 'Remove tag recipes' })).toBeVisible()
  await expect(editor(page).getByText('500 g flour, 350 g water')).toBeVisible()
  await expect(page.getByText('Pick a note')).toHaveCount(0)
  expect(errors).toEqual([])
})

test('a new note can be titled and written, and shows in the list under its title', async ({
  page,
  isMobile,
  errors,
}) => {
  await open(page, isMobile, 'notes')
  await page.getByRole('button', { name: 'New note', exact: true }).first().click()

  await expect(row(page, 'Untitled note')).toBeVisible()
  const title = editor(page).getByRole('textbox', { name: 'Title' })
  await title.fill('Packing list')
  await title.press('Enter')
  // The body is the editor's other textbox, the one with no name.
  const body = editor(page).locator('[contenteditable=true]').last()
  await body.click()
  await page.keyboard.type('Passport, charger, the good umbrella.')

  await expect(row(page, 'Packing list')).toBeVisible()
  await expect(row(page, 'Untitled note')).toHaveCount(0)
  // Another note and back: what was written is still there.
  await row(page, 'Sourdough').click()
  await row(page, 'Packing list').click()
  await expect(editor(page).getByText('Passport, charger, the good umbrella.')).toBeVisible()
  expect(errors).toEqual([])
})

test('retitling a note changes it in the list', async ({ page, isMobile }) => {
  await open(page, isMobile, 'notes')
  await row(page, 'Sourdough').click()
  const title = editor(page).getByRole('textbox', { name: 'Title' })
  await title.fill('Sourdough, revised')
  await title.press('Enter')
  await expect(row(page, 'Sourdough, revised')).toBeVisible()
})

test('a note can be tagged from the editor', async ({ page, isMobile }) => {
  await open(page, isMobile, 'notes')
  await row(page, 'Sourdough').click()
  await editor(page).getByRole('button', { name: 'Tag', exact: true }).click()
  const field = editor(page).getByRole('combobox', { name: 'New tag' })
  await field.fill('weekend')
  await field.press('Enter')
  await expect(editor(page).getByRole('button', { name: 'Remove tag weekend' })).toBeVisible()
})

test('a call that failed to transcribe can be discarded', async ({ page, isMobile }) => {
  await open(page, isMobile, 'notes')
  await expect(page.getByText('Quarterly planning').first()).toBeVisible()
  await expect(page.getByText(/rate limited/)).toBeVisible()
  await page.getByRole('button', { name: 'Discard', exact: true }).click()
  await expect(page.getByText(/rate limited/)).toHaveCount(0)
})

test('accepting an assistant proposal makes it a note', async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'notes')
  const proposal = page.getByRole('button', {
    name: 'Open proposal: Create note: Packing day, the short version',
  })
  await expect(proposal).toBeVisible()
  await page.getByRole('button', { name: 'Accept proposal' }).first().click()
  await expect(proposal).toHaveCount(0)
  await expect(row(page, 'Packing day, the short version')).toBeVisible()
  expect(errors).toEqual([])
})

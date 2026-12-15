// Getting around: the app bar, the command bar, the keyboard's "go to", and
// the lock screen. What the frame around the apps does, whichever app is open.

import { appButton, desktopOnly, expect, open, PASSWORD, test } from './support.mjs'

desktopOnly()

/** What each app shows that no other does, so that "we are in it" is a thing a
 *  test can wait for. */
const LANDMARKS = {
  Notes: (page) => page.getByRole('combobox', { name: 'Search notes' }),
  Todo: (page) => page.getByRole('textbox', { name: 'Add a task' }),
  Calendar: (page) => page.getByRole('button', { name: 'Previous month' }),
  Mail: (page) => page.getByRole('button', { name: 'Compose' }),
  Feed: (page) => page.getByRole('searchbox', { name: 'Filter sources' }),
  Money: (page) => page.getByRole('navigation', { name: 'Money' }),
  Files: (page) => page.getByRole('navigation', { name: 'Files' }),
  Health: (page) => page.getByRole('navigation', { name: 'Health' }),
  Journal: (page) => page.getByRole('grid', { name: 'Entries by day' }),
}

test('the app bar opens each app', async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'overview')
  for (const [name, landmark] of Object.entries(LANDMARKS)) {
    await appButton(page, name).click()
    await expect(landmark(page), `${name} did not open`).toBeVisible()
  }
  expect(errors).toEqual([])
})

test('the command bar finds an app and goes to it', async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'overview')
  await page.keyboard.press('ControlOrMeta+k')

  // The input is always in the top bar; what opens is its list.
  const bar = page.getByRole('combobox', { name: 'Find a command' })
  const list = page.getByRole('listbox')
  await expect(list).toBeVisible()
  // Every app has a "go to" line, and so does what is not an app.
  await expect(page.getByRole('option', { name: /^Notes\b/ })).toBeVisible()
  await expect(page.getByRole('option', { name: /^Lock the screen/ })).toBeVisible()

  await bar.fill('calendar')
  await page.keyboard.press('Enter')
  await expect(LANDMARKS.Calendar(page)).toBeVisible()
  await expect(list).toBeHidden()
  expect(errors).toEqual([])
})

test('the command bar closes on escape and goes nowhere', async ({ page, isMobile }) => {
  await open(page, isMobile, 'todo')
  await page.keyboard.press('ControlOrMeta+k')
  await expect(page.getByRole('listbox')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('listbox')).toBeHidden()
  await expect(LANDMARKS.Todo(page)).toBeVisible()
})

test('"g" then a letter goes to an app', async ({ page, isMobile }) => {
  await open(page, isMobile, 'overview')
  // The hints the command bar lists: G then N is Notes, G then T is Todo.
  await page.keyboard.press('g')
  await page.keyboard.press('n')
  await expect(LANDMARKS.Notes(page)).toBeVisible()
  await page.keyboard.press('g')
  await page.keyboard.press('t')
  await expect(LANDMARKS.Todo(page)).toBeVisible()
})

test('locking asks for the password again, and the right one comes back to the same app', async ({
  page,
  isMobile,
  errors,
}) => {
  await open(page, isMobile, 'notes')
  await page.getByRole('button', { name: 'Lock', exact: true }).click()

  const password = page.locator('input[type=password]')
  await expect(password).toBeVisible()
  // Nothing of the vault is left on the page behind the lock screen.
  await expect(page.locator('.shell')).toHaveCount(0)

  await password.fill(PASSWORD)
  await password.press('Enter')
  await expect(page.locator('.shell')).toBeVisible()
  await expect(LANDMARKS.Notes(page)).toBeVisible()
  expect(errors).toEqual([])
})

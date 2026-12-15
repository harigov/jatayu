// Every app opens, on the mock backend, without an error on the page.
//
// Not much of a test of any one app, on purpose: it is the cheapest check that
// the whole interface -- every store, every route, the lock screen and the
// frame around the apps -- loads in a real browser, and that nothing throws
// while it does. A pipeline can gate on it; the specs beside this one
// (`support.mjs` says how they get in) test what each app does.

import { expect, open, PASSWORD, test } from './support.mjs'

/** The apps, in `APP_ORDER` (`src/lib/apps.ts`). A name added there and not
 *  here is an app this suite never opens; a name here and not there opens the
 *  default app, which is harmless but should be tidied. */
const APPS = [
  'overview',
  'notes',
  'todo',
  'calendar',
  'library',
  'mail',
  'feed',
  'money',
  'screentime',
  'files',
  'health',
  'assistant',
  'journal',
]

test('the demo password opens the vault, and a wrong one does not', async ({
  page,
  isMobile,
  errors,
}) => {
  await page.goto(isMobile ? '/?mobile' : '/')
  const password = page.locator('input[type=password]')
  await password.waitFor()

  await password.fill('not the password')
  await password.press('Enter')
  await expect(page.locator('.shell')).toHaveCount(0)
  await expect(password).toBeVisible()

  await password.fill(PASSWORD)
  await password.press('Enter')
  await expect(page.locator('.shell')).toBeVisible()
  expect(errors).toEqual([])
})

for (const section of APPS) {
  test(`${section} opens`, async ({ page, isMobile, errors }) => {
    await open(page, isMobile, section)
    // A store's first load and the transition into the app: let both finish
    // before judging the page by what it logged.
    await page.waitForLoadState('networkidle').catch(() => {})
    await expect(page.locator('.shell')).toBeVisible()
    expect(errors).toEqual([])
  })
}

// Overview: the page that opens first, and what the assistant has left on it
// for a person to answer.

import { desktopOnly, expect, open, test } from './support.mjs'

desktopOnly()

/** Open Overview and let it finish: its panels fill in one after another, and
 *  a menu opened while one does is detached under the click. The brief is the
 *  last to arrive. */
async function openAndSettle(page, isMobile) {
  await open(page, isMobile, 'overview')
  await expect(page.getByText("Today's brief")).toBeVisible()
  await page.waitForLoadState('networkidle').catch(() => {})
}

const attention = (page) => page.getByRole('region', { name: 'Needs attention' })
const proposals = (page) => attention(page).getByRole('button', { name: /^Open proposal:/ })

test('the home page lists what needs an answer, by kind', async ({ page, isMobile, errors }) => {
  await openAndSettle(page, isMobile)
  await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible()
  await expect(attention(page)).toBeVisible()
  for (const kind of ['Tasks', 'Time on the calendar', 'Memories']) {
    await expect(attention(page).getByRole('heading', { name: kind })).toBeVisible()
  }
  expect(await proposals(page).count()).toBeGreaterThan(3)
  expect(errors).toEqual([])
})

test('declining a proposal removes it', async ({ page, isMobile, errors }) => {
  await openAndSettle(page, isMobile)
  await expect(proposals(page).first()).toBeVisible()
  const before = await proposals(page).count()
  const first = await proposals(page).first().textContent()

  // Declining asks why, so that the assistant learns from it.
  await attention(page).getByRole('button', { name: 'Decline proposal' }).first().click()
  await page.getByRole('menuitem', { name: 'Just decline' }).click()

  await expect(proposals(page)).toHaveCount(before - 1)
  await expect(attention(page).getByText(first, { exact: true })).toHaveCount(0)
  expect(errors).toEqual([])
})

test('accepting a proposal to make a task adds that task to Todo', async ({
  page,
  isMobile,
  errors,
}) => {
  await openAndSettle(page, isMobile)
  const bookTheDentist = attention(page).getByRole('button', {
    name: 'Open proposal: Create task: Book the dentist',
  })
  await expect(bookTheDentist).toBeVisible()
  // The buttons that answer a proposal follow it, in the same order.
  const accept = attention(page).getByRole('button', { name: 'Accept proposal' })
  const at = await proposals(page).evaluateAll((all) =>
    all.findIndex((el) => el.textContent.includes('Create task: Book the dentist')),
  )
  await accept.nth(at).click()
  await expect(bookTheDentist).toHaveCount(0)

  await page.getByRole('navigation', { name: 'Apps' }).getByRole('button', { name: 'Todo' }).click()
  await page.getByRole('button', { name: /^All tasks/ }).click()
  await expect(page.getByText('Book the dentist').first()).toBeVisible()
  expect(errors).toEqual([])
})

test('the Brief tab shows the morning brief, and Home comes back', async ({
  page,
  isMobile,
  errors,
}) => {
  await openAndSettle(page, isMobile)
  const tabs = page.getByRole('tablist', { name: 'Overview pages' })
  await tabs.getByRole('tab', { name: 'Brief' }).click()
  await expect(tabs.getByRole('tab', { name: 'Brief' })).toHaveAttribute('aria-selected', 'true')
  await expect(attention(page)).toHaveCount(0)

  await tabs.getByRole('tab', { name: 'Home' }).click()
  await expect(attention(page)).toBeVisible()
  expect(errors).toEqual([])
})

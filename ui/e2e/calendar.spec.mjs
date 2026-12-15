// Calendar, on the mock's events: moving through time, the three views, an
// event's detail, the calendars on the left, and the tasks waiting for a slot.

import { desktopOnly, expect, open, test } from './support.mjs'

desktopOnly()

const heading = (page) => page.getByRole('heading', { level: 1 })
const view = (page, name) => page.getByRole('group', { name: 'View' }).getByRole('button', { name })

test('the week has seven days, and next, previous and today move through them', async ({
  page,
  isMobile,
  errors,
}) => {
  await open(page, isMobile, 'calendar')
  await expect(view(page, 'Week view')).toHaveAttribute('aria-pressed', 'true')
  // "Dec 6 – 12, 2026": a week, named by its first and last days, whichever
  // way it falls across a month or a year.
  await expect(heading(page)).toHaveText(/^[A-Z][a-z]{2} \d.*–.*\d{4}$/)
  const thisWeek = await heading(page).textContent()
  await expect(page.getByRole('button', { name: /^(Sun|Mon|Tue|Wed|Thu|Fri|Sat) \d/ })).toHaveCount(
    7,
  )

  await page.getByRole('button', { name: 'Next', exact: true }).click()
  await expect(heading(page)).not.toHaveText(thisWeek)
  const nextWeek = await heading(page).textContent()

  await page.getByRole('button', { name: 'Previous', exact: true }).click()
  await page.getByRole('button', { name: 'Previous', exact: true }).click()
  await expect(heading(page)).not.toHaveText(nextWeek)
  await expect(heading(page)).not.toHaveText(thisWeek)

  await page.getByRole('button', { name: 'Today', exact: true }).click()
  await expect(heading(page)).toHaveText(thisWeek)
  expect(errors).toEqual([])
})

test('the day, week and month views each show the calendar their way', async ({
  page,
  isMobile,
  errors,
}) => {
  await open(page, isMobile, 'calendar')

  await view(page, 'Day view').click()
  await expect(view(page, 'Day view')).toHaveAttribute('aria-pressed', 'true')
  await expect(view(page, 'Week view')).toHaveAttribute('aria-pressed', 'false')
  // A day is named, not ranged.
  await expect(heading(page)).not.toContainText('–')

  await view(page, 'Month view').click()
  await expect(view(page, 'Month view')).toHaveAttribute('aria-pressed', 'true')
  await expect(heading(page)).toHaveText(/^[A-Z][a-z]+ \d{4}$/)

  await view(page, 'Week view').click()
  await expect(view(page, 'Week view')).toHaveAttribute('aria-pressed', 'true')
  expect(errors).toEqual([])
})

test('the small month on the left moves on its own', async ({ page, isMobile }) => {
  await open(page, isMobile, 'calendar')
  const month = page.getByRole('button', { name: /^[A-Z][a-z]+ \d{4}$/ })
  const before = await month.textContent()
  await page.getByRole('button', { name: 'Next month' }).click()
  await expect(month).not.toHaveText(before)
  await page.getByRole('button', { name: 'Previous month' }).click()
  await expect(month).toHaveText(before)
})

test('an event opens its detail, and closes it again', async ({ page, isMobile, errors }) => {
  await open(page, isMobile, 'calendar')
  // The tracker above the detail offers "Design sync" too, to start timing it;
  // it is the event on the grid that opens.
  const onGrid = page
    .getByRole('button', { name: /Design sync/ })
    .filter({ hasNotText: 'start tracking' })
  await onGrid.first().click()

  const detail = page.getByText('Weekly design sync. Join:')
  await expect(detail).toBeVisible()
  // Where the event lives, and what can be done with it.
  await expect(page.getByText(/Read-only\. Changes belong on/)).toBeVisible()
  await expect(page.getByText('Make a task')).toBeVisible()

  // Close in the detail, not the one in the top bar that an event "on now" adds.
  await page.getByRole('main').getByRole('button', { name: 'Close', exact: true }).click()
  await expect(detail).toHaveCount(0)
  expect(errors).toEqual([])
})

test('hiding a calendar takes its events off the grid, and showing it brings them back', async ({
  page,
  isMobile,
}) => {
  await open(page, isMobile, 'calendar')
  // "Design sync" is on Petra's work calendar, the first of the list, and is
  // always today's. The tracker above the detail offers it too, to time it.
  // The bar at the top also names it, as the next event, so look in the main
  // pane only.
  // Its box holds the time too when it is short, so match on the start.
  const event = page
    .getByRole('main')
    .getByText(/^Design sync/)
    .filter({ hasNotText: 'start tracking' })
  await expect(event.first()).toBeVisible()

  const toggle = page.getByRole('button', { name: /^(Hide from|Show on) the grid$/ }).first()
  await expect(toggle).toHaveAttribute('aria-pressed', 'true')
  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-pressed', 'false')
  await expect(event).toHaveCount(0)

  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-pressed', 'true')
  await expect(event.first()).toBeVisible()
})

test('the tasks with no time yet wait beside the grid', async ({ page, isMobile }) => {
  await open(page, isMobile, 'calendar')
  const waiting = page.getByRole('complementary').filter({ hasText: 'Not scheduled' })
  await expect(waiting.getByRole('button', { name: /^Ring the dentist back/ })).toBeVisible()
  await expect(waiting.getByRole('button', { name: /^Take the shelves down/ })).toBeVisible()
})

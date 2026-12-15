// The other apps, a few behaviours each: what is in the sidebar goes where it
// says, what is toggled stays toggled, and what is typed shows up. Todo, Notes,
// Calendar, Journal and Overview have specs of their own; these are the ones
// that do not yet need one.
//
// All on the mock's data, which is seeded relative to the day, so nothing
// counts on a number or a date.

import { appButton, desktopOnly, expect, open, test } from './support.mjs'

desktopOnly()

const heading = (page) => page.getByRole('heading', { level: 1 })
const nav = (page, name) => page.getByRole('navigation', { name })
const pressed = (locator, on = true) => expect(locator).toHaveAttribute('aria-pressed', String(on))
const selected = (locator, on = true) =>
  expect(locator).toHaveAttribute('aria-selected', String(on))

test.describe('mail', () => {
  const row = (page, subject) => page.getByRole('button', { name: new RegExp(subject) })

  test('a category tab narrows the list to it', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'mail')
    await expect(row(page, 'The week in five stories')).toBeVisible()

    const tabs = page.getByRole('tablist', { name: 'Mail categories' })
    await tabs.getByRole('tab', { name: /^Priority/ }).click()
    await selected(tabs.getByRole('tab', { name: /^Priority/ }))
    await expect(row(page, 'Need your sign-off on the renewal')).toBeVisible()
    await expect(row(page, 'The week in five stories')).toHaveCount(0)

    await tabs.getByRole('tab', { name: /^All/ }).click()
    await expect(row(page, 'The week in five stories')).toBeVisible()
    expect(errors).toEqual([])
  })

  test('only unread mail can be asked for', async ({ page, isMobile }) => {
    await open(page, isMobile, 'mail')
    const unread = page
      .getByRole('group', { name: 'Show only' })
      .getByRole('button', { name: 'Unread' })
    await unread.click()
    await pressed(unread)
    await expect(row(page, 'Are you free to look at this before the call')).toBeVisible()
    // Read already.
    await expect(row(page, 'The week in five stories')).toHaveCount(0)
    await unread.click()
    await expect(row(page, 'The week in five stories')).toBeVisible()
  })

  test('a message opens in the reading pane, with its thread and a way to answer', async ({
    page,
    isMobile,
    errors,
  }) => {
    await open(page, isMobile, 'mail')
    await row(page, 'Need your sign-off on the renewal').click()
    await expect(heading(page)).toHaveText('Need your sign-off on the renewal before Friday')
    await expect(page.getByText(/^3 messages/)).toBeVisible()
    await expect(page.getByRole('button', { name: 'Reply to this message' })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Forward this message' })).toBeVisible()
    expect(errors).toEqual([])
  })

  test('a new message can be started and thrown away', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'mail')
    // Once the list is there the app has finished loading.
    await expect(row(page, 'The week in five stories')).toBeVisible()
    await page.getByRole('button', { name: 'Compose' }).click()
    const subject = page.getByRole('textbox', { name: 'Subject' })
    await expect(subject).toBeVisible()
    await subject.fill('Lunch on Thursday?')
    await expect(subject).toHaveValue('Lunch on Thursday?')
    await expect(page.getByRole('button', { name: 'Send', exact: true })).toBeVisible()

    await page.getByRole('button', { name: 'Discard the draft' }).click()
    await expect(subject).toHaveCount(0)
    expect(errors).toEqual([])
  })

  test('the folders list what is in them', async ({ page, isMobile }) => {
    await open(page, isMobile, 'mail')
    await page.getByRole('button', { name: /^Sent/ }).click()
    await expect(row(page, 'The week in five stories')).toHaveCount(0)
    await page.getByRole('button', { name: /^All inboxes/ }).click()
    await expect(row(page, 'The week in five stories')).toBeVisible()
  })
})

test.describe('feed', () => {
  test('the tabs choose newsletters, feeds or podcasts', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'feed')
    // The sidebar has the tabs, and the story list a second set that follows them.
    const tabs = page.getByRole('complementary').getByRole('tablist', { name: 'Show' })
    for (const name of ['Newsletters', 'Feeds', 'Podcasts', 'All']) {
      await tabs.getByRole('tab', { name }).click()
      await selected(tabs.getByRole('tab', { name }))
    }
    expect(errors).toEqual([])
  })

  test('the filter finds a source by name', async ({ page, isMobile }) => {
    await open(page, isMobile, 'feed')
    const source = (name) => page.getByRole('button', { name: new RegExp(`^${name}`) })
    await expect(source('Hacker News')).toBeVisible()
    await expect(source('The Slow Hour')).toBeVisible()

    await page.getByRole('searchbox', { name: 'Filter sources' }).fill('hacker')
    await expect(source('Hacker News')).toBeVisible()
    await expect(source('The Slow Hour')).toHaveCount(0)
  })

  test('a source that could not be refreshed says why', async ({ page, isMobile }) => {
    await open(page, isMobile, 'feed')
    await expect(
      page.getByRole('button', { name: /The Old Radio Blog.*Could not refresh: .*404/ }),
    ).toBeVisible()
  })

  test('with no story chosen the reading pane says how to choose one', async ({
    page,
    isMobile,
  }) => {
    await open(page, isMobile, 'feed')
    await expect(page.getByText('Select a story')).toBeVisible()
  })
})

test.describe('money', () => {
  test('the sidebar goes to each part of the app', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'money')
    for (const name of ['Transactions', 'Budget', 'Reports', 'Rules', 'Overview']) {
      await nav(page, 'Money').getByRole('button', { name, exact: true }).click()
      await expect(heading(page), name).toHaveText(name)
    }
    expect(errors).toEqual([])
  })

  test('the overview totals the accounts and flags the bank that needs a sign-in', async ({
    page,
    isMobile,
  }) => {
    await open(page, isMobile, 'money')
    await expect(page.getByText('Net worth')).toBeVisible()
    await expect(page.getByText(/\$[\d,]+\.\d\d/).first()).toBeVisible()
    const needsYou = page.getByRole('region', { name: 'Needs you' })
    await expect(needsYou.getByText(/Summit Card Services/)).toBeVisible()
    await expect(needsYou.getByRole('button', { name: 'Sign in again' })).toBeVisible()
  })

  test('transactions can be limited to one account, and the accounts add up to all', async ({
    page,
    isMobile,
  }) => {
    await open(page, isMobile, 'money')
    await nav(page, 'Money').getByRole('button', { name: 'Transactions', exact: true }).click()
    const total = page.getByText(/^\d+ transactions? ·/)
    // An account with none this month has no count to show.
    const count = async () =>
      (await total.count()) === 0 ? 0 : Number((await total.textContent()).match(/^(\d+)/)[1])
    await expect(total).toBeVisible()
    const all = await count()

    // How many there are in each depends on the day of the month, but every
    // transaction is in exactly one account.
    const account = page.getByRole('combobox', { name: 'Account' })
    const names = (await account.getByRole('option').allTextContents()).filter(
      (name) => name !== 'All accounts',
    )
    expect(names.length).toBeGreaterThan(1)
    let sum = 0
    for (const label of names) {
      await account.selectOption({ label })
      await expect(account.locator('option:checked')).toHaveText(label)
      // The list narrows a moment after the pick: take the number once it
      // has stopped changing.
      let last = -1
      let steady = 0
      await expect
        .poll(
          async () => {
            const n = await count()
            steady = n === last ? steady + 1 : 0
            last = n
            return steady
          },
          { intervals: [150] },
        )
        .toBeGreaterThanOrEqual(3)
      sum += last
    }
    expect(sum).toBe(all)
  })
})

test.describe('files', () => {
  test('a folder in the sidebar opens, and Browse comes back to the top', async ({
    page,
    isMobile,
    errors,
  }) => {
    await open(page, isMobile, 'files')
    await expect(page.getByRole('listbox', { name: 'Files' })).toBeVisible()
    await nav(page, 'Files')
      .getByRole('button', { name: /^Documents/ })
      .click()
    await expect(nav(page, 'Folder')).toContainText('Documents')

    await nav(page, 'Files').getByRole('button', { name: 'Browse' }).click()
    await expect(nav(page, 'Folder')).not.toContainText('Documents')
    expect(errors).toEqual([])
  })

  test('the layout switches between a grid and a list', async ({ page, isMobile }) => {
    await open(page, isMobile, 'files')
    const layout = page.getByRole('group', { name: 'Layout' })
    await pressed(layout.getByRole('button', { name: 'Grid' }))
    await layout.getByRole('button', { name: 'List' }).click()
    await pressed(layout.getByRole('button', { name: 'List' }))
    await pressed(layout.getByRole('button', { name: 'Grid' }), false)
  })

  test('the sort can be changed and turned round', async ({ page, isMobile }) => {
    await open(page, isMobile, 'files')
    const sort = page.getByRole('combobox', { name: 'Sort by' })
    await sort.selectOption({ label: 'Name' })
    await expect(sort).toHaveValue(/name/i)
    const order = page.getByRole('button', { name: /Reverse the order$/ })
    const before = await order.textContent()
    await order.click()
    await expect(order).not.toHaveText(before)
  })

  test('the trash and the encrypted files are their own places', async ({
    page,
    isMobile,
    errors,
  }) => {
    await open(page, isMobile, 'files')
    await nav(page, 'Files')
      .getByRole('button', { name: /^Trash/ })
      .click()
    await expect(page.getByText('Trash').first()).toBeVisible()
    await nav(page, 'Files')
      .getByRole('button', { name: /^Encrypted/ })
      .click()
    await expect(page.getByText('Encrypted').first()).toBeVisible()
    expect(errors).toEqual([])
  })
})

test.describe('health', () => {
  test('the sidebar goes to each part of the app', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'health')
    for (const name of [
      'Activity',
      'Sleep',
      'Vitals',
      'Nutrition',
      'Medications',
      'Records',
      'Today',
    ]) {
      await nav(page, 'Health').getByRole('button', { name, exact: true }).click()
      await expect(heading(page), name).toContainText(name)
    }
    expect(errors).toEqual([])
  })

  test('the day can be stepped back and forward, but not past today', async ({
    page,
    isMobile,
    errors,
  }) => {
    await open(page, isMobile, 'health')
    const day = page.getByRole('group', { name: 'Day' })
    await expect(day.getByText('Today', { exact: true })).toBeVisible()
    await expect(day.getByRole('button', { name: 'The day after' })).toBeDisabled()

    await day.getByRole('button', { name: 'The day before' }).click()
    await expect(day.getByText('Today', { exact: true })).toHaveCount(0)
    await expect(day.getByRole('button', { name: 'The day after' })).toBeEnabled()

    await day.getByRole('button', { name: 'The day after' }).click()
    await expect(day.getByText('Today', { exact: true })).toBeVisible()
    expect(errors).toEqual([])
  })

  test("today's medications are listed with their times", async ({ page, isMobile }) => {
    await open(page, isMobile, 'health')
    const meds = page.getByRole('region', { name: 'Medications' })
    // Which have been taken depends on the hour, so only that each is there.
    await expect(meds.getByRole('listitem').filter({ hasText: 'Levothyroxine' })).toContainText(
      /\d{1,2}:\d\d [AP]M/,
    )
    await expect(meds.getByText('Metformin').first()).toBeVisible()
  })
})

test.describe('library', () => {
  test('the status tabs narrow the shelf', async ({ page, isMobile }) => {
    await open(page, isMobile, 'library')
    const tabs = page.getByRole('tablist', { name: 'Status' })
    await selected(tabs.getByRole('tab', { name: 'All' }))
    await tabs.getByRole('tab', { name: 'Underway' }).click()
    await selected(tabs.getByRole('tab', { name: 'Underway' }))
    await selected(tabs.getByRole('tab', { name: 'All' }), false)
  })

  test('a shelf in the sidebar shows only its own kind', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'library')
    await expect(heading(page)).toHaveText('Everything')
    await page.getByRole('button', { name: /^📙 Books/ }).click()
    await expect(heading(page)).toContainText('Books')
    await page.getByRole('button', { name: /^Everything/ }).click()
    await expect(heading(page)).toHaveText('Everything')
    expect(errors).toEqual([])
  })

  test('covers and list are two views of the same shelf', async ({ page, isMobile }) => {
    await open(page, isMobile, 'library')
    const views = page.getByRole('group', { name: 'View' })
    // The chosen one is marked by a class, not by `aria-pressed`.
    const on = /(^|\s)on(\s|$)/
    await views.getByRole('button', { name: 'List' }).click()
    await expect(views.getByRole('button', { name: 'List' })).toHaveClass(on)
    await expect(views.getByRole('button', { name: 'Covers' })).not.toHaveClass(on)
    await views.getByRole('button', { name: 'Covers' }).click()
    await expect(views.getByRole('button', { name: 'Covers' })).toHaveClass(on)
  })

  test('the sort can be changed', async ({ page, isMobile }) => {
    await open(page, isMobile, 'library')
    const sort = page.getByRole('combobox', { name: 'Sort' })
    await sort.selectOption({ label: 'Title' })
    await expect(sort.locator('option:checked')).toHaveText('Title')
  })
})

test.describe('screen time', () => {
  test('the sidebar goes to each report', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'screentime')
    for (const name of ['Timeline', 'Apps & sites', 'Categories', 'Summary']) {
      await nav(page, 'Screen time')
        .getByRole('button', { name: new RegExp(`^${name.replace('&', '\\&')}`) })
        .click()
      await expect(heading(page), name).toHaveText(name)
    }
    expect(errors).toEqual([])
  })

  test('the summary covers a day, a week or a month, and not a future one', async ({
    page,
    isMobile,
  }) => {
    await open(page, isMobile, 'screentime')
    const span = page.getByRole('group', { name: 'How long the summary covers' })
    await pressed(span.getByRole('button', { name: 'Day' }))
    await expect(page.getByRole('button', { name: 'The one after' })).toBeDisabled()

    await span.getByRole('button', { name: 'Week' }).click()
    await pressed(span.getByRole('button', { name: 'Week' }))
    await pressed(span.getByRole('button', { name: 'Day' }), false)
    await span.getByRole('button', { name: 'Month' }).click()
    await pressed(span.getByRole('button', { name: 'Month' }))

    await page.getByRole('button', { name: 'The one before' }).click()
    await expect(page.getByRole('button', { name: 'The one after' })).toBeEnabled()
  })

  test('one device can be looked at alone', async ({ page, isMobile }) => {
    await open(page, isMobile, 'screentime')
    const all = page.getByRole('button', { name: 'All devices' })
    await pressed(all)
    await page.getByRole('button', { name: /^desktop$/ }).click()
    await pressed(page.getByRole('button', { name: /^desktop$/ }))
    await pressed(all, false)
  })
})

test.describe('assistant', () => {
  test('another conversation opens from the sidebar', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'assistant')
    await expect(heading(page)).toHaveText('Plan a week in Lisbon')
    await page.getByRole('button', { name: 'Which outboard should I buy for the boat?' }).click()
    await expect(heading(page)).toHaveText('Which outboard should I buy for the boat?')
    expect(errors).toEqual([])
  })

  test('a message sent is shown, and the mock answers it', async ({ page, isMobile, errors }) => {
    await open(page, isMobile, 'assistant')
    // A message sent before the conversation has loaded goes to the one that
    // is replaced by it.
    await expect(heading(page)).toHaveText('Plan a week in Lisbon')
    const box = page.getByRole('textbox', { name: 'Message the assistant' })
    await box.fill('Hello there')
    await box.press('Enter')

    const conversation = page.getByRole('log', { name: 'Conversation' })
    await expect(conversation.getByText('Hello there')).toBeVisible()
    await expect(box).toHaveValue('')
    // The mock's own stand-in for a model.
    await expect(conversation.getByText(/scripted reply/)).toBeVisible()
    expect(errors).toEqual([])
  })

  test('the work the assistant did while you were away is listed', async ({ page, isMobile }) => {
    await open(page, isMobile, 'assistant')
    await expect(page.getByText('While you were away')).toBeVisible()
    await expect(page.getByRole('button', { name: /^What it did/ })).toBeVisible()
    await expect(page.getByRole('button', { name: /^Waiting for you/ })).toBeVisible()
  })

  test('the app bar and the assistant button agree on where we are', async ({ page, isMobile }) => {
    await open(page, isMobile, 'notes')
    await page
      .getByRole('button', { name: /Assistant$/ })
      .first()
      .click()
    await expect(page.getByRole('textbox', { name: 'Message the assistant' })).toBeVisible()
    await appButton(page, 'Notes').click()
    await expect(page.getByRole('combobox', { name: 'Search notes' })).toBeVisible()
  })
})

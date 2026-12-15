// Settings: the panel the gear in the rail opens, and the sections in it.
//
// Settings is most of what is configurable in the app and the place most of
// its newer screens live (what the assistant remembers, who answers its web
// searches, how a notice reaches a phone, the check for updates), so the first
// test opens every section and the rest do one thing in the ones that changed
// most. Nothing here saves anything but to the mock: a page load starts it over.

import { desktopOnly, expect, open, test } from './support.mjs'

desktopOnly()

/** Open Settings, on `section` when one is named; the panel's two parts back. */
async function openSettings(page, isMobile, section) {
  await open(page, isMobile, 'overview')
  await page.getByRole('button', { name: 'Settings', exact: true }).click()
  const nav = page.getByRole('navigation', { name: 'Settings sections' })
  const main = page.getByRole('main', { name: 'Settings' })
  await expect(nav).toBeVisible()
  if (section) await goTo(nav, main, section)
  return { nav, main }
}

/** A section's button reads "Notices 1" when something in it wants you; the
 *  heading it opens on does not. */
const nameOf = (label) => label.replace(/\s+\d+$/, '')

async function goTo(nav, main, section) {
  await nav.getByRole('button', { name: new RegExp(`^${section}`) }).click()
  await expect(main.getByRole('heading', { level: 2 }).first()).toHaveText(section)
}

test('Settings opens from the rail, in two groups, and closes again', async ({
  page,
  isMobile,
}) => {
  const { nav } = await openSettings(page, isMobile)
  await expect(nav.getByRole('heading', { name: 'Platform' })).toBeVisible()
  await expect(nav.getByRole('heading', { name: 'Apps' })).toBeVisible()

  const panel = page
    .getByRole('complementary')
    .filter({ has: page.getByRole('heading', { name: 'Settings', level: 2 }) })
  await page.getByRole('button', { name: 'Close settings' }).click()
  await expect(panel).toHaveCount(0)
})

test('every section opens on its own heading, and nothing is logged on the way', async ({
  page,
  isMobile,
  errors,
}) => {
  const { nav, main } = await openSettings(page, isMobile)
  const labels = (await nav.getByRole('button').allTextContents()).map((t) => t.trim())
  // A section dropped or renamed shows up here; one added is simply tried too.
  expect(labels.length).toBeGreaterThan(20)
  for (const label of labels) {
    await nav.getByRole('button', { name: label }).click()
    await expect(main.getByRole('heading', { level: 2 }).first()).toHaveText(nameOf(label))
  }
  expect(errors).toEqual([])
})

test.describe('general', () => {
  test('checking for updates says which version is the newest', async ({ page, isMobile }) => {
    const { main } = await openSettings(page, isMobile, 'General')
    await main.getByRole('button', { name: 'Check for updates' }).click()
    await expect(
      main.getByRole('status').filter({ hasText: /is the newest version/ }),
    ).toBeVisible()
  })

  test('looking for new versions can be turned off and on', async ({ page, isMobile }) => {
    const { main } = await openSettings(page, isMobile, 'General')
    const look = main.getByRole('checkbox', { name: /Look for new versions/ })
    await expect(look).toBeChecked()
    await look.click()
    await expect(look).not.toBeChecked()
    await look.click()
    await expect(look).toBeChecked()
  })
})

test.describe('memory', () => {
  test('what the assistant remembers is kept in topics, and a topic opens on its own', async ({
    page,
    isMobile,
  }) => {
    const { main } = await openSettings(page, isMobile, 'Memory')
    const topics = main.getByRole('navigation', { name: 'Topics' })
    await expect(main.getByRole('heading', { name: 'This week' })).toBeVisible()
    for (const topic of ['Work', 'Family', 'Tastes']) {
      await topics.getByRole('button', { name: new RegExp(`^${topic}`) }).click()
      await expect(main.getByRole('heading', { level: 3, name: topic })).toBeVisible()
    }
  })

  test('accepting what it would like to remember files it under Not yet filed', async ({
    page,
    isMobile,
  }) => {
    const { main } = await openSettings(page, isMobile, 'Memory')
    const unfiled = main
      .getByRole('navigation', { name: 'Topics' })
      .getByRole('button', { name: /^Not yet filed/ })
    // One thing it knows has no topic yet; it first shows a larger number
    // while the topics fill in, so wait for the settled one.
    await expect(unfiled).toHaveText(/^Not yet filed\s*1$/)

    const proposal = main.getByRole('button', { name: 'Accept proposal' })
    await expect(proposal).toHaveCount(1)
    await proposal.click()
    await expect(proposal).toHaveCount(0)
    await expect(unfiled).toHaveText(/^Not yet filed\s*2$/)
  })
})

test.describe('assistant', () => {
  test('the web search engine can be chosen, and a key is asked for when it needs one', async ({
    page,
    isMobile,
  }) => {
    const { main } = await openSettings(page, isMobile, 'Assistant')
    await main.getByRole('tab', { name: 'Web and computer' }).click()

    const engines = main.getByRole('radiogroup', { name: 'Search engine' })
    const duck = engines.getByRole('radio', { name: /^DuckDuckGo/ })
    const brave = engines.getByRole('radio', { name: /^Brave Search/ })
    await expect(duck).toBeChecked()
    // DuckDuckGo needs nothing; the others do, and say so.
    await expect(main.getByRole('textbox', { name: /^Key for/ })).toHaveCount(0)

    await brave.click()
    await expect(brave).toBeChecked()
    await expect(duck).not.toBeChecked()
    const key = main.getByRole('textbox', { name: 'Key for Brave Search' })
    const save = main.getByRole('button', { name: 'Save key' })
    await expect(key).toBeVisible()
    await expect(save).toBeDisabled()
    await expect(main.getByText('DuckDuckGo answers until you save a key.')).toBeVisible()

    // Typed, not saved: nothing is kept without the button.
    await key.fill('a-key-that-is-not-sent')
    await expect(save).toBeEnabled()
  })

  test('the assistant settings are split across tabs', async ({ page, isMobile }) => {
    const { main } = await openSettings(page, isMobile, 'Assistant')
    const tabs = main.getByRole('tablist', { name: 'Assistant settings' })
    await expect(tabs.getByRole('tab', { name: 'Who it is' })).toHaveAttribute(
      'aria-selected',
      'true',
    )
    for (const name of ['Behaviour', 'Web and computer', 'Your day', 'Memory and mail']) {
      await tabs.getByRole('tab', { name }).click()
      await expect(tabs.getByRole('tab', { name })).toHaveAttribute('aria-selected', 'true')
    }
  })
})

test.describe('notices', () => {
  test('how a notice reaches you: the phone, the away switch and each source', async ({
    page,
    isMobile,
  }) => {
    const { main } = await openSettings(page, isMobile, 'Notices')
    await main.getByRole('tab', { name: /reached/ }).click()
    await expect(main.getByRole('heading', { name: 'Your phone' })).toBeVisible()
    await expect(main.getByText(/No phone has them yet/)).toBeVisible()
    await expect(main.getByRole('checkbox', { name: /I’m away/ })).not.toBeChecked()

    const sources = main.getByRole('heading', { name: 'Each source' })
    await expect(sources).toBeVisible()
    await expect(main.getByRole('list').getByRole('group')).not.toHaveCount(0)
  })

  test('a question waiting on you is answered from here, and no longer waits', async ({
    page,
    isMobile,
  }) => {
    const { main } = await openSettings(page, isMobile, 'Notices')
    const waiting = main.getByRole('tab', { name: /^Needs you/ })
    await expect(waiting).toHaveText(/1/)
    await main.getByRole('button', { name: /^A new table/ }).click()
    await expect(waiting).not.toHaveText(/1/)
  })
})

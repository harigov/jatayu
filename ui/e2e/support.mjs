// What every spec in this folder shares: getting into the interface, and
// noticing what the page logged on the way.
//
// How to get in is what `scripts/phone/check.mjs` does, and the selectors are
// the ones it has used: the mock accepts `?section=` and `?theme=` so the
// interface can be opened straight to an app (`state.svelte.ts`), and `?mobile`
// to stand in for the phone's shell (`api.ts`); its vault opens with the demo
// password. Each test gets a new page, so a new mock: nothing one test changes
// is seen by the next.

import { test as base, expect } from '@playwright/test'

export { expect }

export const PASSWORD = 'jatayu'

/** Console errors that are not the page's doing: WebKit warns, at error level,
 *  about a viewport key it does not know (`interactive-widget`), and a
 *  sandboxed frame -- a mail body, a feed story -- refuses a script a test
 *  runner may inject into it. */
const NOT_THE_PAGES = ["Blocked script execution in 'about:srcdoc'", 'interactive-widget']

/** `page`, with whatever it logged as an error or threw collected in `errors`. */
export const test = base.extend({
  errors: async ({ page }, use) => {
    const errors = []
    page.on('pageerror', (e) => errors.push(`exception: ${e.message}`))
    page.on('console', (m) => {
      if (m.type() !== 'error') return
      const text = m.text()
      if (NOT_THE_PAGES.some((s) => text.includes(s))) return
      errors.push(`console: ${text}`)
    })
    await use(errors)
  },
})

/** Open the interface on `section` and unlock the mock vault.
 *
 *  The mock is seeded relative to the clock -- what is due today, what is on
 *  now, which doses are taken -- so a spec can pass at one hour and fail at
 *  another. `E2E_NOW=2026-12-31T23:30:00Z npx playwright test` runs the page
 *  as if it were then, to find those; the clock still runs from there. */
export async function open(page, isMobile, section) {
  if (process.env.E2E_NOW) await page.clock.install({ time: new Date(process.env.E2E_NOW) })
  const params = new URLSearchParams({ theme: 'light', section })
  if (isMobile) params.set('mobile', '')
  await page.goto(`/?${params}`)
  const password = page.locator('input[type=password]')
  await password.waitFor()
  await password.fill(PASSWORD)
  await password.press('Enter')
  await expect(page.locator('.shell')).toBeVisible()
}

/** The whole file is for the desktop layout: the phone's has a bottom bar and
 *  no sidebar, and says its own things (`scripts/phone/check.mjs`). Call at
 *  the top of a spec. */
export function desktopOnly() {
  test.skip(({ isMobile }) => isMobile, 'laid out for a desktop window')
}

/** The app bar's button for the app `name`. */
export function appButton(page, name) {
  return page.getByRole('navigation', { name: 'Apps' }).getByRole('button', { name, exact: true })
}

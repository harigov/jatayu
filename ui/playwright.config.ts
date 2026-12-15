// End-to-end tests of the interface, in a real browser, on the mock backend.
//
// This is what `npm run test:e2e` runs, and what Harness CI runs through the
// harness-playwright-executor (`.harness/ci.yaml`): the executor installs
// the locked packages and the browsers, runs `npx playwright test` against
// *this* file, and adds a JUnit reporter of its own through a wrapper config.
// So no `reporter` is set here for it to replace -- the one below is the
// default for a person running the tests by hand, and the executor keeps it
// alongside its own. Its JUnit file goes to `harness-junit-artifacts/<key>/` at
// the workspace root, not under `ui/`; the pipeline reads it from there.
//
// The interface is tested through `vite` in development, not `vite build` and
// not `vite preview`. The in-memory backend the tests talk to is compiled out
// of every production build (`MOCK = import.meta.env.DEV && !SHELL` in
// `src/lib/api.ts`), so a built copy has nothing to answer with. See
// `scripts/phone/check.mjs` for the same arrangement in the phone check.
//
// Not a replacement for that check, which looks at every screen at three phone
// sizes for layout glitches and keeps screenshots: this is the pass/fail suite
// a pipeline can gate on, and a place to put a test that clicks something and
// expects something.

import { defineConfig, devices } from '@playwright/test'

// A server somebody else is already running -- a deployed preview, say --
// instead of starting our own. The executor's `envVariables` pass `URL`
// through unchanged, which is the name the other suites that use it share.
const url = process.env.URL
const port = 5273 // `server.port` in vite.config.ts, and `strictPort`: it is this or nothing.
const origin = url || `http://127.0.0.1:${port}`

const ci = !!process.env.CI

export default defineConfig({
  testDir: './e2e',
  // Every test opens its own page on a fresh in-memory vault, so none of them
  // depends on another.
  fullyParallel: true,
  forbidOnly: ci,
  retries: ci ? 1 : 0,
  // The dev server compiles on first request and a small runner has few cores.
  workers: ci ? 2 : undefined,
  reporter: [['list']],
  // A screen's first load pulls in its store and, on a cold dev server,
  // optimises its dependencies: slower than a test usually is.
  timeout: 60_000,
  expect: { timeout: 10_000 },

  use: {
    baseURL: origin,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },

  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
    {
      // A small Android phone, as the phone check's first size: the narrowest
      // screen the layout is written for. `isMobile` is what makes the specs
      // ask the mock for the phone's frame (`?mobile`).
      name: 'mobile-chromium',
      use: { ...devices['Pixel 7'], viewport: { width: 360, height: 780 } },
    },
  ],

  webServer: url
    ? undefined
    : {
        command: `npm run dev -- --host 127.0.0.1`,
        url: origin,
        reuseExistingServer: !ci,
        timeout: 120_000,
        env: { BROWSER: 'none' },
      },
})

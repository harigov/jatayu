// The phone's app lock: its card in Settings → Security, off, turned
// on (with Face ID on an iPhone, the fingerprint on Android), on a phone that
// has no passcode to ask with, and the cover itself with its button once the
// person has said no to the system's prompt. See ../scenarios.mjs.
//
// The cover scenarios start with the vault already open (`unlocked`): the
// cover is inert over the page, so there is no password box to type into.
// Only a phone has any of it, so a `--desktop` run opens the app and does
// nothing more.

import { press } from '../helpers.mjs'

const desktop = () => globalThis.PHONE_CHECK_DESKTOP === true

/** Settings → Security. */
async function openSecurity({ page, settle }) {
  if (desktop()) return
  await press(page.getByRole('button', { name: 'More', exact: true }))
  await settle()
  await press(page.getByRole('button', { name: 'Settings' }))
  await settle()
  const row = page
    .locator('nav[aria-label="Settings sections"] .tab')
    .filter({ has: page.locator('.side-text', { hasText: /^Security$/ }) })
  await press(row.first())
  await settle()
}

/** The switch that turns the lock on, pressed. */
async function turnOn({ page, settle }) {
  await press(page.getByRole('switch', { name: /to open Jatayu/ }))
  await settle()
}

export default {
  applock: [
    { name: 'card-off', section: 'overview', run: openSecurity },
    {
      name: 'card-on',
      section: 'overview',
      run: async (ctx) => {
        await openSecurity(ctx)
        if (!desktop()) await turnOn(ctx)
      },
    },
    {
      name: 'card-on-iphone',
      section: 'overview',
      query: 'ios',
      run: async (ctx) => {
        await openSecurity(ctx)
        if (!desktop()) await turnOn(ctx)
      },
    },
    { name: 'card-no-passcode', section: 'overview', query: 'nopasscode', run: openSecurity },
    {
      name: 'cover-locked',
      section: 'overview',
      query: 'applock&applockdenied&unlocked',
    },
    {
      name: 'cover-locked-iphone',
      section: 'overview',
      query: 'applock&applockdenied&unlocked&ios',
    },
  ],
}

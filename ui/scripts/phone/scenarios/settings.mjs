// Settings on a phone: the list of pages, then each page in turn, the pages'
// own sub-tabs, and back from a page to the list. See ../scenarios.mjs.
//
// These work on a desktop run too (`--desktop`, which clicks): there Settings
// is opened with the app bar's button and every page sits beside the list, so
// the screenshots are what `compare.py` holds still while the phone's rules
// change.

import { back, press } from '../helpers.mjs'

const desktop = () => globalThis.PHONE_CHECK_DESKTOP === true

/** Settings, on its list of pages. */
async function openSettings({ page, settle }) {
  if (desktop()) {
    await press(page.locator('.foot .barbtn[data-shortcut="app:settings"]'))
  } else {
    await press(page.getByRole('button', { name: 'More', exact: true }))
    await settle()
    await press(page.getByRole('button', { name: 'Settings' }))
  }
  await settle()
}

/** An app's sidebar, when it is away: a desktop starts with it out. */
async function showSidebar({ page, settle }) {
  const show = page.locator('button[aria-label="Show the sidebar"]')
  if ((await show.count()) > 0) await press(show.first())
  await settle()
}

/** A page of Settings by the name on its row. */
async function openPage(ctx, label) {
  await openSettings(ctx)
  await turnTo(ctx, label)
}

/** Another page, from the list of them. */
async function turnTo(ctx, label) {
  const row = ctx.page
    .locator('nav[aria-label="Settings sections"] .tab')
    .filter({ has: ctx.page.locator('.side-text', { hasText: new RegExp(`^${label}$`) }) })
  await press(row.first())
  await ctx.settle()
}

/** A sub-tab of the open page. */
async function openSub(ctx, label) {
  // A tab can carry a count after its name, and some come once their page has
  // loaded.
  const tab = ctx.page.getByRole('tab', { name: new RegExp(`^${label}( \\d+)?$`) })
  await tab
    .first()
    .waitFor({ timeout: 2000 })
    .catch(() => {})
  // Not every sub-tab is offered everywhere: a phone has no site shortcuts.
  if ((await tab.count()) === 0) return
  await press(tab.first())
  await ctx.settle()
}

/** [name, row label, sub-tabs worth a screen of their own] */
const PAGES = [
  ['general', 'General'],
  ['appearance', 'Appearance'],
  ['notices', 'Notifications', ['Sources', 'Quiet times', 'Devices']],
  ['keys', 'Keyboard & voice', ['Voice typing', 'Talk', 'Microphone']],
  ['profile', 'About you', ['What matters now', 'Areas', 'Feedback']],
  ['accounts', 'Accounts'],
  ['models', 'Models', ['Sorting', 'Speech', 'Voice', 'Image']],
  ['web', 'Web search', ['Access', 'Site shortcuts']],
  ['ai', 'AI features', ['In the apps']],
  ['assistant', 'Assistant', ['Permissions', 'Initiative', 'Computer']],
  ['memory', 'Memory', ['What Jatayu has learned']],
  ['skills', 'Skills'],
  ['routines', 'Routines'],
  ['briefs', 'Briefs', ['Evening brief', 'Weekly brief', 'Daily podcast']],
  ['connections', 'Connections', ['Other AI tools', 'Browser']],
  ['sorting', 'Mail', ['Follow-ups & automatic', 'Screener', 'Older mail', 'Pictures']],
  ['writing', 'Mail writing', ['Checks before sending']],
  ['feed', 'Feed', ['Recommended', 'Player', 'Clean-up']],
  ['money', 'Money'],
  ['screentime', 'Screen time', ['Limits', 'History']],
  ['files', 'Files', ['Reading', 'Storage']],
  ['health', 'Health', ['You', 'Goals', 'Reminders', 'Units & food']],
  ['meetings', 'Meetings', ['Calls', 'Voices']],
  ['keepintouch', 'Keeping in touch'],
  ['templates', 'Templates'],
  ['vault', 'Security'],
  ['devices', 'Devices'],
  ['backup', 'Backup', ['When', 'Copies']],
  ['data', 'Import & export'],
  ['trash', 'Recently deleted'],
]

/** Activity, which is a page of its own: the bell, or More on a phone. */
async function openActivity({ page, settle }) {
  if (desktop()) {
    await press(page.locator('button[data-shortcut="app:activity"]'))
  } else {
    await press(page.getByRole('button', { name: 'More', exact: true }))
    await settle()
    await press(page.getByRole('button', { name: /^Activity/ }))
  }
  await settle()
}

const scenarios = [
  // Not a scenario on a desktop, where the list and a page are one screen.
  { name: 'list', section: 'overview', run: openSettings },
  { name: 'activity', section: 'overview', run: openActivity },
]
for (const sub of ['Notifications', 'Changes', 'Background work', 'Security']) {
  scenarios.push({
    name: `activity-${sub.toLowerCase().replace(/[^a-z]+/g, '-')}`,
    section: 'overview',
    run: async (ctx) => {
      await openActivity(ctx)
      await openSub(ctx, sub)
    },
  })
}
for (const [name, label, subs = []] of PAGES) {
  scenarios.push({
    name,
    section: 'overview',
    run: (ctx) => openPage(ctx, label),
  })
  for (const sub of subs) {
    scenarios.push({
      name: `${name}-${sub.toLowerCase().replace(/[^a-z]+/g, '-')}`,
      section: 'overview',
      run: async (ctx) => {
        await openPage(ctx, label)
        await openSub(ctx, sub)
      },
    })
  }
}

scenarios.push({
  // The search box over the list: a word somebody would use for a setting,
  // then the page it leads to, scrolled to its section.
  name: 'search',
  section: 'overview',
  run: async (ctx) => {
    await openSettings(ctx)
    await ctx.page.getByRole('searchbox', { name: 'Search settings' }).fill('quiet hours')
    await ctx.settle()
  },
})

/** Something on a page, pressed: the sheets and forms a page raises. */
const onPage = (name, label, steps) =>
  scenarios.push({
    name,
    section: 'overview',
    run: async (ctx) => {
      await openPage(ctx, label)
      await steps(ctx)
    },
  })

onPage('accounts-menu', 'Accounts', async ({ page, settle }) => {
  await press(page.getByRole('button', { name: /^More, for/ }).first())
  await settle()
})
onPage('accounts-detail', 'Accounts', async ({ page, settle }) => {
  await press(page.locator('.rows .row .main').first())
  await settle()
})
onPage('accounts-add', 'Accounts', async ({ page, settle }) => {
  await press(page.getByRole('button', { name: 'Add account' }))
  await settle()
})
onPage('connections-add', 'Connections', async ({ page, settle }) => {
  await press(page.getByRole('button', { name: 'Add connection' }))
  await settle()
})
onPage('connections-detail', 'Connections', async ({ page, settle }) => {
  await press(page.locator('.conn .set-link').first())
  await settle()
})
onPage('routines-new', 'Routines', async ({ page, settle }) => {
  await press(page.getByRole('button', { name: 'New routine' }))
  await settle()
})
onPage('memory-add', 'Memory', async ({ page, settle }) => {
  await press(page.getByRole('button', { name: 'Add a memory' }))
  await settle()
})
// Everything folded away, opened: what changed before, and what was struck out.
onPage('memory-learned-open', 'Memory', async ({ page, settle }) => {
  await openSub({ page, settle }, 'What Jatayu has learned')
  for (const fold of await page.locator('details.set-advanced summary').all()) await press(fold)
  await settle()
})
onPage('memory-learned-edit', 'Memory', async ({ page, settle }) => {
  await openSub({ page, settle }, 'What Jatayu has learned')
  await press(page.locator('.set-row.line .words').first())
  await settle()
})
onPage('skills-new', 'Skills', async ({ page, settle }) => {
  await press(page.getByRole('button', { name: 'New skill' }))
  await settle()
})
onPage('templates-edit', 'Templates', async ({ page, settle }) => {
  await press(page.locator('.thing button.words').first())
  await settle()
})
// Only the phone app has the section, and everybody in the mock has a circle
// until the phone brings somebody who has none.
const contactsOn = async ({ page, settle }) => {
  await press(page.getByRole('switch', { name: 'Contacts' }))
  await settle()
}
onPage('accounts-contacts-on', 'Accounts', async (at) => {
  if (!desktop()) await contactsOn(at)
})
onPage('keepintouch-choose', 'Accounts', async (at) => {
  if (desktop()) return
  await contactsOn(at)
  await back(at.page)
  await at.settle()
  await turnTo(at, 'Keeping in touch')
  await press(at.page.getByRole('button', { name: 'Choose…' }))
  await at.settle()
})
onPage('about-you-area-menu', 'About you', async ({ page, settle }) => {
  await openSub({ page, settle }, 'Areas')
  await press(page.getByRole('button', { name: /^More, for/ }).first())
  await settle()
})

scenarios.push(
  {
    // A journal's own settings, from the drawer.
    name: 'journal-settings',
    section: 'journal',
    run: async ({ page, settle }) => {
      await showSidebar({ page, settle })
      await press(page.locator('button.cog').first())
      await settle()
    },
  },
  {
    // A followed source's settings, from its menu in the drawer.
    name: 'feed-source-settings',
    section: 'feed',
    run: async ({ page, settle }) => {
      await showSidebar({ page, settle })
      const row = await page.evaluate(() => {
        const rows = [...document.querySelectorAll('nav button, nav [role=button]')]
        const el = rows.find(
          (e) =>
            e.textContent.trim().length > 2 &&
            e.getAttribute('class')?.includes('side-row') &&
            e.querySelector('img, svg, .side-icon') &&
            !/All|Up Next|In progress|Recommended|History|Add|Find|Directory/i.test(e.textContent),
        )
        if (!el) return null
        el.setAttribute('data-probe-row', '1')
        return el.textContent.trim()
      })
      if (!row) return
      await page.evaluate(() => {
        const el = document.querySelector('[data-probe-row]')
        const r = el.getBoundingClientRect()
        el.dispatchEvent(
          new MouseEvent('contextmenu', {
            bubbles: true,
            cancelable: true,
            clientX: r.left + 80,
            clientY: r.top + 10,
          }),
        )
      })
      await settle()
      await press(page.getByRole('menuitem', { name: /^Source settings/ }))
      await settle()
    },
  },
  {
    // A page opened, then back: the list again.
    name: 'page-back',
    section: 'overview',
    run: async (ctx) => {
      await openPage(ctx, 'Models')
      if (!desktop()) {
        await back(ctx.page)
        await ctx.settle()
      }
    },
  },
  {
    // Back from the list closes Settings and shows the app it covered.
    name: 'list-back',
    section: 'todo',
    run: async (ctx) => {
      await openSettings(ctx)
      if (!desktop()) {
        await back(ctx.page)
        await ctx.settle()
      }
    },
  },
)

export default { settings: scenarios }

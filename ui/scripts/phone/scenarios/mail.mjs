// The mail app on a phone: the list that is its home, a thread opened over it
// and back, the writing screens (new message, reply, forward), the pickers
// and menus, the filters, search, Quick cleanup, the drawer's mailboxes and
// the lists of sends, and the empty states. See ../scenarios.mjs.
//
// Each scenario starts on a fresh page, so each one does what it needs to
// get to the screen. Written to run in a `--desktop` check too (the desktop
// baseline compares those screens): a press is a click there, and the one
// phone-only control -- the thread's "back" -- is reached through `back()`.
// What a phone's top bar holds is reached through `barAction`.

import {
  back,
  barAction,
  barView,
  drag,
  menuRow,
  middle,
  press,
  tap,
  openSearch,
} from '../helpers.mjs'

/** Playwright's own clock (`context.clock`, which `check.mjs` uses to stop
 *  the mock's time) injects a script into every frame the page makes --
 *  the sandboxed frame each message is drawn in too, where the sandbox
 *  refuses it and the console says so. That is the harness, not the page:
 *  this one message is let through to nobody, every other error still
 *  reaches `check.mjs`. */
const SANDBOX_NOISE = /Blocked script execution in 'about:srcdoc'/

function ignoreSandboxNoise(page) {
  for (const listener of page.listeners('console')) {
    page.off('console', listener)
    page.on('console', (message) => {
      if (!SANDBOX_NOISE.test(message.text())) listener(message)
    })
  }
}

/** The first conversation in the list, opened. */
/** Write a new message: the top bar's pencil on a phone. */
const compose = ({ page }) =>
  barAction(page, 'compose', 'New message', () => tap(page, '.listbar [data-action="compose"]'))

/** The list bar's Filter button: the top bar's on a phone. */
const filterButton = (page) =>
  barAction(page, 'filter', 'Filter', () => press(page.locator('.listbar [data-action="filter"]')))

/** A row of the list bar's ⋯ menu: Sync, Quick cleanup, Empty Trash. */
const moreRow = async (page, label) => {
  await press(
    page.locator('header.strip [data-action="more"], .listbar [data-action="more"]').first(),
  )
  await menuRow(page, label)
}

/** A row of the Filter menu: Unread, Starred, Attachments. */
const only = async ({ page, settle }, name) => {
  await filterButton(page)
  await menuRow(page, name)
  await settle()
}

/** One category of the list: a chip beside a pointer, or a row of the More
 *  after them where they do not all fit; a row of the title's menu on a
 *  phone. */
const category = (page, name) =>
  barView(page, name, async () => {
    const tab = page.getByRole('tab', { name: new RegExp(`^${name}`) })
    if ((await tab.count()) > 0) return press(tab)
    await press(page.getByRole('tab', { name: /^More/ }))
    await menuRow(page, new RegExp(`^\\s*${name}`))
  })

/** A message's own Listen: a button beside it, and on a phone a row of its ⋯. */
const listenToMessage = async ({ page }) => {
  if (desktopRun()) {
    return press(page.locator('button.act[aria-label="Listen to this message"]').first())
  }
  await press(page.locator('button.act[aria-label="Message actions"]').first())
  await menuRow(page, 'Listen to this message')
}

const openThread = async ({ page, settle }) => {
  await press(page.locator('button[data-thread]').first())
  await settle()
}

/** A conversation with a PDF and a picture on it: the Attachments toggle
 *  leaves the one in the Inbox. */
const openWithAttachments = async (ctx) => {
  const { page, settle } = ctx
  // What narrows the list is remembered from one scenario to the next, and a
  // second press would take it off again.
  const on = page.locator('header.strip, .listbar').filter({ hasText: 'Attachments' })
  if ((await on.count()) === 0) await only(ctx, 'Attachments')
  await press(page.locator('button[data-thread]').first())
  await settle(600)
}

/** The drawer's sidebar, open -- already there beside the app on a desktop --
 *  with every account folded, whatever an earlier screen left it as. */
const openDrawer = async ({ page, settle }) => {
  const show = page.locator('button[aria-label="Show the sidebar"]')
  if ((await show.count()) > 0) await press(show.first())
  await settle()
  await accounts(page, false)
  await settle()
}

/** Every account in the sidebar unfolded, or folded. */
async function accounts(page, open) {
  const toggles = page.locator('button.account-toggle')
  for (let i = 0; i < (await toggles.count()); i++) {
    const toggle = toggles.nth(i)
    if (((await toggle.getAttribute('aria-expanded')) === 'true') !== open) await press(toggle)
  }
}

/** A row of the sidebar, by its name. */
const mailbox = async ({ page, settle }, name) => {
  await press(
    page
      .locator('.side-row')
      .filter({ hasText: new RegExp(`^\\s*${name}`) })
      .first(),
  )
  await settle()
}

/** What a long press on a row says: the menu of what can be done to it. */
const longPress = async ({ settle }, locator) => {
  const box = await locator.boundingBox()
  await locator.dispatchEvent('contextmenu', {
    clientX: box.x + box.width / 2,
    clientY: box.y + box.height / 2,
    bubbles: true,
    cancelable: true,
  })
  await settle()
}

/** The thread's action pane, beside a pointer and on a phone alike. */
const pane = (page) => page.getByRole('toolbar', { name: 'Actions for this conversation' })

/** A button of the thread's pane, by its name: beside a pointer the name
 *  carries its key, "Archive (E)". */
const named = (page, name) =>
  pane(page)
    .getByRole('button', { name: new RegExp(`^${name}( \\(|$)`) })
    .first()

/** An action on the open thread: its button in the pane, or else the row of
 *  the pane's ⋯ menu that holds the rest. */
const action = async ({ page, settle }, name) => {
  const direct = pane(page).getByRole('button', { name: new RegExp(`^${name}( \\(|$)`) })
  if ((await direct.count()) > 0) {
    await press(direct.first())
    return
  }
  await press(pane(page).locator('[data-action="more"]'))
  await settle(200)
  await press(page.getByRole('menuitem', { name: new RegExp(`^${name}`) }))
}

/**
 * Answer the open thread: the pane's main button when that says `name`, else
 * the row of its variants' menu for it.
 */
const answerWith = async ({ page, settle }, name) => {
  const main = pane(page).locator('[data-action="reply"]')
  if (name !== 'Forward' && ((await main.getAttribute('aria-label')) ?? '').startsWith(name + ' ('))
    return press(main)
  if (name !== 'Forward' && (await main.getAttribute('aria-label')) === name) return press(main)
  await press(pane(page).locator('.variants'))
  await settle(200)
  await menuRow(page, name)
}

/** Whether this run is the desktop's. */
const desktopRun = () => globalThis.PHONE_CHECK_DESKTOP === true

/** Two conversations picked: from a row's menu and a tap on a phone, with
 *  the Control key held beside a pointer. */
const pickTwo = async (ctx) => {
  const { page, settle } = ctx
  const rows = page.locator('button[data-thread]')
  if (desktopRun()) {
    await rows.first().click({ modifiers: ['Control'] })
    await rows.nth(2).click({ modifiers: ['Control'] })
    await settle()
    return
  }
  await longPress(ctx, rows.first())
  const pick = page.getByRole('menuitem', { name: /^Select/ })
  if ((await pick.count()) === 0) return
  await press(pick.first())
  await settle()
  await press(rows.nth(2))
  await settle()
}

/** A chip of the thread's attachments, by what it is called. */
const chip = (page, label) => page.locator(`button[title^="Open ${label}"]`).first()

const scenarios = [
  { name: 'home' },

  // ── Reading ──────────────────────────────────────────────────────
  { name: 'thread', run: openThread },
  {
    name: 'thread-back',
    run: async (ctx) => {
      await openThread(ctx)
      await back(ctx.page)
      await ctx.settle()
    },
  },
  {
    name: 'thread-folded',
    // A conversation of several messages, with the older ones folded to a
    // line each: one tapped open beside the newest.
    run: async (ctx) => {
      const { page, settle } = ctx
      await press(page.locator('button[data-thread]').filter({ hasText: /\b3\b/ }).first())
      await settle(600)
      await press(page.locator('button.toggle[aria-expanded=false]').first())
      await settle(400)
    },
  },
  {
    name: 'thread-details',
    run: async (ctx) => {
      await openThread(ctx)
      await press(ctx.page.getByRole('button', { name: 'Show recipients' }).first())
      await ctx.settle()
    },
  },
  {
    name: 'thread-attachments',
    run: async (ctx) => {
      await openWithAttachments(ctx)
      await ctx.page.locator('.chips').last().scrollIntoViewIfNeeded()
      await ctx.settle()
    },
  },
  {
    name: 'viewer-image',
    run: async (ctx) => {
      await openWithAttachments(ctx)
      await press(chip(ctx.page, 'photo'))
      await ctx.settle(900)
    },
  },
  {
    name: 'viewer-pdf',
    run: async (ctx) => {
      await openWithAttachments(ctx)
      await press(chip(ctx.page, 'report.pdf'))
      await ctx.settle(2500)
    },
  },
  {
    name: 'viewer-back',
    run: async (ctx) => {
      await openWithAttachments(ctx)
      await press(chip(ctx.page, 'photo'))
      await ctx.settle(600)
      await back(ctx.page)
      await ctx.settle()
    },
  },

  // ── The action pane, listening and voice ───────────────────────────
  {
    name: 'thread-bar',
    // The bar at the foot of an open thread.
    run: openThread,
  },
  {
    name: 'thread-bar-top',
    // A long conversation scrolled to its top: the bar has not moved.
    run: async (ctx) => {
      const { page, settle } = ctx
      await press(page.locator('button[data-thread]').filter({ hasText: /\b3\b/ }).first())
      await settle(600)
      await page.locator('.main .scroll').evaluate((el) => (el.scrollTop = 0))
      await settle(300)
    },
  },
  {
    name: 'thread-bar-menu',
    // How to answer: Reply, Reply all, Forward.
    run: async (ctx) => {
      await openThread(ctx)
      await press(pane(ctx.page).locator('.variants'))
      await ctx.settle(300)
    },
  },
  {
    name: 'thread-pane-more',
    // The pane's ⋯: what its buttons had no room for, and the rest.
    run: async (ctx) => {
      await openThread(ctx)
      await press(pane(ctx.page).locator('[data-action="more"]'))
      await ctx.settle(300)
    },
  },
  {
    name: 'thread-message-more',
    // One message's own menu: Listen, Reply, Reply all, Forward.
    run: async (ctx) => {
      await openThread(ctx)
      await press(ctx.page.getByRole('button', { name: 'Message actions' }).first())
      await ctx.settle(300)
    },
  },
  {
    name: 'thread-bar-listen',
    // The round button: the thread's summary read aloud, the player in the top bar.
    run: async (ctx) => {
      await openThread(ctx)
      await press(ctx.page.locator('[data-action="listen"]'))
      await ctx.settle(900)
    },
  },
  {
    name: 'thread-message-listen',
    // One message read as it was written, from its own button.
    run: async (ctx) => {
      await openThread(ctx)
      await listenToMessage(ctx)
      await ctx.settle(900)
    },
  },
  {
    name: 'thread-listen-more',
    // The player's menu on a phone: skip, speed, sleep timer.
    run: async (ctx) => {
      await openThread(ctx)
      if (desktopRun()) return
      await listenToMessage(ctx)
      await ctx.settle(700)
      await press(ctx.page.locator('.player .phone-more'))
      await ctx.settle(300)
    },
  },
  {
    name: 'reply-voice-listening',
    // The pane turned into what is being heard, with words: a panel above
    // the thread beside a pointer.
    run: async (ctx) => {
      await openThread(ctx)
      await press(ctx.page.locator('[data-action="voice"]'))
      await ctx.settle(1400)
    },
  },
  {
    name: 'reply-voice-written',
    // Write reply: the reply opens with the words written into it.
    run: async (ctx) => {
      await openThread(ctx)
      await press(ctx.page.locator('[data-action="voice"]'))
      await ctx.settle(1600)
      await press(ctx.page.getByRole('button', { name: 'Write the reply from what you said' }))
      await ctx.settle(1800)
    },
  },
  {
    name: 'reply-voice-cancelled',
    // Cancel: back to the bar.
    run: async (ctx) => {
      await openThread(ctx)
      await press(ctx.page.locator('[data-action="voice"]'))
      await ctx.settle(600)
      await press(ctx.page.locator('.bar .cancel'))
      await ctx.settle(300)
    },
  },

  // ── Writing ──────────────────────────────────────────────────────
  {
    name: 'compose',
    run: async ({ page, settle }) => {
      await compose({ page })
      await settle(700)
    },
  },
  {
    name: 'compose-back',
    run: async ({ page, settle }) => {
      await compose({ page })
      await settle(700)
      await back(page)
      await settle()
    },
  },
  {
    name: 'compose-later',
    // Send later, whose menu opens above the footer.
    run: async ({ page, settle }) => {
      await compose({ page })
      await settle(700)
      await press(page.getByRole('button', { name: /Send later/ }))
      await settle()
    },
  },
  {
    name: 'reply',
    run: async (ctx) => {
      await openThread(ctx)
      await answerWith(ctx, 'Reply')
      await ctx.settle(700)
    },
  },
  {
    name: 'reply-fields',
    // The addresses and subject, folded behind the first line of a reply.
    run: async (ctx) => {
      await openThread(ctx)
      await answerWith(ctx, 'Reply all')
      await ctx.settle(700)
      await barAction(ctx.page, 'fields', 'Show the address fields', () =>
        press(ctx.page.locator('button.draft-to').first()),
      )
      await ctx.settle()
    },
  },
  {
    name: 'reply-back',
    // Back puts the reply away -- kept as a draft -- and shows the thread.
    run: async (ctx) => {
      await openThread(ctx)
      await answerWith(ctx, 'Reply')
      await ctx.settle(700)
      await back(ctx.page)
      await ctx.settle(700)
    },
  },
  {
    name: 'reply-typed',
    // Words in a reply, the keyboard's room left to them.
    run: async (ctx) => {
      await openThread(ctx)
      await answerWith(ctx, 'Reply')
      await ctx.settle(700)
      await ctx.page.locator('.ed-content').first().click()
      await ctx.page.keyboard.type('Thanks, that works for me. I will look at it this afternoon.')
      await ctx.settle(500)
    },
  },
  {
    name: 'thread-draft',
    // A reply put away with words in it comes back as a draft in its thread.
    run: async (ctx) => {
      await openThread(ctx)
      await answerWith(ctx, 'Reply')
      await ctx.settle(700)
      await ctx.page.locator('.ed-content').first().click()
      await ctx.page.keyboard.type('Thanks, that works for me.')
      await ctx.settle(800)
      // Back on a phone; the sheet's own close where there is no back.
      if (globalThis.PHONE_CHECK_DESKTOP)
        await press(
          ctx.page.getByRole('region', { name: 'Compose' }).getByRole('button', { name: 'Close' }),
        )
      else await back(ctx.page)
      await ctx.settle(900)
      await ctx.page.locator('.drafts').first().scrollIntoViewIfNeeded()
      await ctx.settle()
    },
  },
  {
    name: 'forward',
    run: async (ctx) => {
      await openThread(ctx)
      await answerWith(ctx, 'Forward')
      await ctx.settle(700)
    },
  },

  // ── Pickers and menus ────────────────────────────────────────────
  {
    name: 'snooze',
    run: async (ctx) => {
      await openThread(ctx)
      await press(named(ctx.page, 'Snooze…'))
      await ctx.settle()
    },
  },
  {
    name: 'snooze-back',
    run: async (ctx) => {
      await openThread(ctx)
      await press(named(ctx.page, 'Snooze…'))
      await ctx.settle()
      await back(ctx.page)
      await ctx.settle()
    },
  },
  {
    name: 'label',
    run: async (ctx) => {
      await openThread(ctx)
      await action(ctx, 'Label…')
      await ctx.settle()
    },
  },
  {
    name: 'thread-more',
    // What the pane keeps in its ⋯ menu.
    run: async (ctx) => {
      await openThread(ctx)
      await press(pane(ctx.page).locator('[data-action="more"]'))
      await ctx.settle()
    },
  },
  {
    name: 'swipe-half',
    // A row dragged to the right until letting go would mark it read, with
    // the finger still down: the colour and word behind it.
    moving: true,
    run: async ({ page }) => {
      const y = await middle(page.locator('button[data-thread]'))
      await drag(
        page,
        [
          { x: 120, y },
          { x: 230, y },
        ],
        { hold: true },
      )
    },
  },
  {
    name: 'swipe-left-far',
    // Dragged left past the second step: Trash, over Archive's place.
    moving: true,
    run: async ({ page }) => {
      const y = await middle(page.locator('button[data-thread]'))
      await drag(
        page,
        [
          { x: 340, y },
          { x: 60, y },
        ],
        { hold: true },
      )
    },
  },
  {
    name: 'swipe-archives',
    // And let go: the row is gone, and no conversation was opened by it.
    run: async ({ page, settle }) => {
      if (globalThis.PHONE_CHECK_DESKTOP) return
      const row = page.locator('.swipe button[data-thread]').nth(3)
      const id = await row.getAttribute('data-thread')
      const y = await middle(row)
      if (
        !(await drag(page, [
          { x: 300, y },
          { x: 180, y },
        ]))
      )
        return
      await settle(1200)
      if ((await page.locator(`button[data-thread="${id}"]`).count()) > 0) {
        throw new Error('the swiped conversation is still in the list')
      }
    },
  },
  {
    name: 'pull-held',
    // The list pulled down from its top and not let go: the arrow turning
    // above it.
    moving: true,
    run: async ({ page }) => {
      await drag(
        page,
        [
          { x: 200, y: 260 },
          { x: 200, y: 400 },
        ],
        { hold: true },
      )
    },
  },
  {
    name: 'swipe-back-half',
    // A conversation dragged off from the screen's left edge, over the
    // message's own frame, with the finger still down: the list beneath it.
    moving: true,
    run: async (ctx) => {
      await openThread(ctx)
      const y = await middle(ctx.page.locator('iframe'))
      await drag(
        ctx.page,
        [
          { x: 8, y },
          { x: 200, y },
        ],
        { hold: true },
      )
    },
  },
  {
    name: 'swipe-back',
    // And let go: the list, with nothing of the drag left on it.
    run: async (ctx) => {
      await openThread(ctx)
      const { page, settle } = ctx
      if (
        !(await drag(page, [
          { x: 8, y: 160 },
          { x: 220, y: 164 },
        ]))
      )
        return
      await settle(700)
      const list = page.locator('section.list')
      const shown = await list.evaluate((el) => getComputedStyle(el).visibility)
      if (shown !== 'visible') throw new Error('the conversation is still open')
      const left = await list.getAttribute('style')
      if (left) throw new Error(`the list kept a style: ${left}`)
    },
  },
  {
    name: 'row-menu',
    run: async (ctx) => {
      await longPress(ctx, ctx.page.locator('button[data-thread]').first())
    },
  },
  {
    name: 'row-snooze',
    // Snooze from a row's menu, which is where the list has it.
    run: async (ctx) => {
      await longPress(ctx, ctx.page.locator('button[data-thread]').first())
      await press(ctx.page.getByRole('menuitem', { name: /^Snooze/ }))
      await ctx.settle()
    },
  },
  {
    name: 'delete-forever',
    // The confirmation Delete forever asks, from Trash.
    run: async (ctx) => {
      await openDrawer(ctx)
      await mailbox(ctx, 'Trash')
      await longPress(ctx, ctx.page.locator('button[data-thread]').first())
      await press(ctx.page.getByRole('menuitem', { name: /^Delete forever/ }))
      await ctx.settle()
    },
  },

  // ── Several at once ──────────────────────────────────────────────
  {
    name: 'select',
    // Two conversations picked: the pane of what can be done to both.
    run: pickTwo,
  },

  // ── Filters, search, cleanup ─────────────────────────────────────
  {
    name: 'filter-unread',
    run: async ({ page, settle }) => {
      await only({ page, settle }, 'Unread')
    },
  },
  {
    name: 'filter-menu',
    // What the Filter button on a phone offers: the toggles that were a row
    // under the tabs.
    run: async ({ page, settle }) => {
      await filterButton(page)
      await settle()
    },
  },
  {
    name: 'filter-tab',
    run: async ({ page, settle }) => {
      await category(page, 'Newsletters')
      await settle()
    },
  },
  {
    name: 'filter-empty',
    // Starred promotions: nothing, and a way out.
    run: async ({ page, settle }) => {
      await category(page, 'Promotions')
      await settle()
      await only({ page, settle }, 'Starred')
    },
  },
  {
    name: 'filter-two',
    // Two toggles in force: the top bar's line says which.
    run: async (ctx) => {
      await only(ctx, 'Unread')
      await only(ctx, 'Attachments')
    },
  },
  {
    name: 'search',
    run: async ({ page, settle }) => {
      await openSearch(page)
      const bar = page.getByRole('combobox').first()
      await press(bar)
      await bar.fill('report')
      await settle(800)
    },
  },
  {
    name: 'search-none',
    run: async ({ page, settle }) => {
      await openSearch(page)
      const bar = page.getByRole('combobox').first()
      await press(bar)
      await bar.fill('zzzzqqqq')
      await settle(800)
    },
  },
  {
    name: 'select-more',
    // The ⋯ menu of the picked conversations.
    run: async (ctx) => {
      await pickTwo(ctx)
      await press(
        ctx.page
          .getByRole('toolbar', { name: 'Actions for the selected conversations' })
          .locator('[data-action="more"]'),
      )
      await ctx.settle()
    },
  },
  {
    name: 'cleanup',
    run: async ({ page, settle }) => {
      await moreRow(page, 'Quick cleanup')
      await settle(900)
    },
  },
  {
    // Two ticked, half way down: their buttons stay at the top.
    name: 'cleanup-selected',
    run: async ({ page, settle }) => {
      await moreRow(page, 'Quick cleanup')
      await settle(900)
      const ticks = page.locator('.cleanup-sheet .sender input[type=checkbox]')
      await ticks.nth(4).click()
      await ticks.nth(6).click()
      await settle()
    },
  },
  {
    name: 'cleanup-spam',
    run: async ({ page, settle }) => {
      await moreRow(page, 'Quick cleanup')
      await settle(900)
      await page.getByRole('button', { name: /likely spam$/ }).click()
      await settle()
    },
  },
  {
    // Blocked, with the Undo at the foot, over the dialog.
    name: 'cleanup-undo',
    run: async ({ page, settle }) => {
      await moreRow(page, 'Quick cleanup')
      await settle(900)
      await page.getByRole('button', { name: /likely spam$/ }).click()
      await page.locator('.cleanup-sheet .deeds').getByRole('button', { name: 'Block' }).click()
      await settle(600)
    },
  },
  {
    name: 'cleanup-back',
    run: async ({ page, settle }) => {
      await moreRow(page, 'Quick cleanup')
      await settle(900)
      await back(page)
      await settle()
    },
  },

  // ── Mailboxes ────────────────────────────────────────────────────
  { name: 'nav', run: openDrawer },
  {
    name: 'nav-trash',
    // Trash, with its "Empty Trash" bar.
    run: async (ctx) => {
      await openDrawer(ctx)
      await mailbox(ctx, 'Trash')
    },
  },
  {
    name: 'nav-sent',
    run: async (ctx) => {
      await openDrawer(ctx)
      await mailbox(ctx, 'Sent')
    },
  },
  {
    name: 'nav-drafts',
    run: async (ctx) => {
      await openDrawer(ctx)
      await mailbox(ctx, 'Drafts')
    },
  },
  {
    name: 'nav-account',
    // An account folded in the drawer, opened for its own folders.
    run: async (ctx) => {
      await openDrawer(ctx)
      await press(ctx.page.locator('button.account-toggle').first())
      await ctx.settle()
    },
  },
  {
    name: 'nav-scheduled',
    // The one queued send, under the account it is from.
    run: async (ctx) => {
      await openDrawer(ctx)
      await press(ctx.page.locator('button.account-toggle').first())
      await ctx.settle()
      await mailbox(ctx, 'Scheduled')
    },
  },
  {
    name: 'nav-scheduled-reschedule',
    run: async (ctx) => {
      await openDrawer(ctx)
      await press(ctx.page.locator('button.account-toggle').first())
      await ctx.settle()
      await mailbox(ctx, 'Scheduled')
      await press(ctx.page.getByRole('button', { name: 'Reschedule', exact: true }))
      await ctx.settle()
    },
  },
  {
    name: 'nav-outbox',
    // A message to an address the mock's server refuses, sent: it comes
    // back to the Outbox, which the drawer then offers.
    run: async (ctx) => {
      const { page, settle } = ctx
      await compose({ page })
      await settle(700)
      const to = page.getByRole('textbox', { name: 'To', exact: true })
      await to.fill('nobody@refused.example')
      await to.press('Enter')
      await page.getByRole('textbox', { name: 'Subject' }).fill('Hello')
      await barAction(page, 'send', 'Send', () =>
        press(page.getByRole('button', { name: 'Send', exact: true })),
      )
      await page.waitForTimeout(6500)
      await settle()
      await openDrawer(ctx)
      await mailbox(ctx, 'Outbox')
    },
  },
  {
    name: 'nav-snoozed',
    run: async (ctx) => {
      await openDrawer(ctx)
      await mailbox(ctx, 'Snoozed')
    },
  },
]

/** The list as a first visit finds it. The toggles and the category tab are
 *  kept on the device, and each scenario's page shares them with the last:
 *  put them back, so a screen does not depend on the one before it. */
async function plainList(page) {
  // The toggles are the Filter button's menu, and its badge says if any is on.
  const filter = page.locator(
    'header.strip [data-action="filter"].on, .listbar [data-action="filter"].on',
  )
  if ((await filter.count()) > 0) {
    await press(filter.first())
    await menuRow(page, 'Clear filters')
  }
  const all = page.locator('[data-view="all"]')
  if ((await all.count()) > 0 && (await all.first().getAttribute('aria-selected')) !== 'true')
    await press(all.first())
}

export default {
  mail: scenarios.map((scenario) => ({
    ...scenario,
    run: async (ctx) => {
      // The harness's own frame noise is let by; see `ignoreSandboxNoise`.
      ignoreSandboxNoise(ctx.page)
      await plainList(ctx.page)
      await ctx.settle(200)
      await scenario.run?.(ctx)
    },
  })),
}

// The todo app on a phone: the list (and what shapes it -- the filters, the
// order, the quick-add line), a task opened over it and back, the task's page
// scrolled and written in with the keyboard up, the row's menu, a project
// with its subtasks and its board, a card opened, the goals pane and a goal's
// page and its targets, the projects under one goal, a proposed task, the
// drawer, and the dialogs a task raises. See ../scenarios.mjs.
//
// The mock's clock is Wednesday 25 November. Today lists "Ring the dentist
// back" and "Book the van" (overdue; the van has a proposed change under it).
// "Move house" is a project with a task, "Pack the study", that has subtasks,
// and tasks in most columns of its board. "Ship the vault rewrite" is a goal
// with a project filed under it.
//
// A screen only a phone has -- the drawer's button, the way back -- is
// skipped in a `--desktop` run (see `check.mjs`): the desktop is compared
// screen for screen, and a scenario that cannot reach the screen shows the
// app's home instead.

import { back, barAction, barView, drag, menuRow, middle, press } from '../helpers.mjs'

/** Do something from the action pane (`ActionPane.svelte`): press the action's
 *  icon, or its row in the pane's ⋯ menu where the width had no room for it. */
const paneAction = async (page, id, label) => {
  const button = page.locator(`[role="toolbar"] [data-action="${id}"]`)
  if ((await button.count()) > 0) return press(button.first())
  await press(page.locator('[role="toolbar"] [data-action="more"]').first())
  await menuRow(page, label)
}

const desktop = () => globalThis.PHONE_CHECK_DESKTOP === true

const openDrawer = async ({ page, settle }) => {
  await press(page.getByRole('button', { name: 'Show the sidebar' }))
  await settle()
}

/** A sidebar row: in the drawer on a phone, and on the page on a desktop. */
const goTo = async (ctx, name) => {
  if (!desktop()) await openDrawer(ctx)
  await press(ctx.page.getByRole('button', { name }).first())
  await ctx.settle(600)
}

const openProject = (ctx) => goTo(ctx, /Move house/)

const openTask = async (ctx, title = 'Ring the dentist back') => {
  await press(ctx.page.getByText(title, { exact: true }).first())
  await ctx.settle(600)
}

/** The software keyboard, as far as the page can tell: the window shorter by
 *  what it covers, and the flag the shell raises. */
const raiseKeyboard = async ({ page, size, settle }) => {
  await page.setViewportSize({ width: size.width, height: 430 })
  await page.evaluate(() => document.documentElement.setAttribute('data-keyboard', ''))
  await settle()
}

/** Scrolled to the end of whatever scrolls. */
const toEnd = async ({ page, settle }) => {
  await page.evaluate(() => {
    for (const el of document.querySelectorAll('.scroll')) el.scrollTop = el.scrollHeight
  })
  await settle()
}

/** A button of the list bar: the top bar's on a phone, the list bar's beside a pointer. */
const bar = (page, id, label) =>
  barAction(page, id, label, () => press(page.locator(`.listbar [data-action="${id}"]`)))

/** The Status view (Open, Done, All): behind the top bar's title on a phone, a chip on a desktop. */
const status = ({ page }, label) =>
  barView(page, label, () => press(page.locator(`.listbar [data-view="${label.toLowerCase()}"]`)))

/** The filters: one menu behind the Filter button, on a phone and on a desktop. */
const filter = async ({ page }, rows) => {
  await bar(page, 'filter', 'Filter')
  for (const row of rows) await menuRow(page, row)
}

const showBoard = async (ctx) => {
  await openProject(ctx)
  // The app remembers the view, so an earlier scenario may have left it here.
  if ((await ctx.page.locator('[data-card]').count()) > 0) return
  await bar(ctx.page, 'layout', 'Show as a board')
  await ctx.settle(600)
}

const openGoals = (ctx) => goTo(ctx, /^All goals/)

const openSessions = (ctx) => goTo(ctx, /^Sessions/)

/** A session opened from its row, by the heading it is under. */
const openSession = async (ctx, under, at = 0) => {
  await openSessions(ctx)
  const group = ctx.page.locator('section', { has: ctx.page.getByRole('heading', { name: under }) })
  await press(group.locator('.look').nth(at))
  await ctx.settle(600)
}

const scenarios = [
  // The app as it opens: today's list.
  { name: 'home' },
  { name: 'home-bottom', run: toEnd },

  // What shapes the list.
  {
    name: 'filter-menu',
    run: async (ctx) => {
      await filter(ctx, [])
      await ctx.settle()
    },
  },
  {
    name: 'filter-all',
    run: async (ctx) => {
      await status(ctx, 'All')
      await ctx.settle()
    },
  },
  {
    name: 'filter-empty',
    run: async (ctx) => {
      await status(ctx, 'Done')
      await ctx.settle()
    },
  },
  {
    name: 'filter-priority',
    run: async (ctx) => {
      await filter(ctx, ['Priority', 'High'])
      await ctx.settle()
    },
  },
  {
    name: 'group',
    run: async ({ page, settle }) => {
      await bar(page, 'sort', 'Group')
      await menuRow(page, 'Priority')
      await settle()
    },
  },

  // The quick-add line.
  {
    name: 'add',
    run: async ({ page, settle }) => {
      await bar(page, 'add', 'Add a task')
      await page.getByPlaceholder('Add a task').fill('Buy milk @tomorrow !high #errands ~15m')
      await settle()
    },
  },
  {
    name: 'add-keyboard',
    run: async (ctx) => {
      await bar(ctx.page, 'add', 'Add a task')
      await raiseKeyboard(ctx)
      await ctx.page.getByPlaceholder('Add a task').fill('Buy milk @tomorrow !high')
      await ctx.settle()
    },
  },

  // The sidebar's half, in the drawer.
  {
    name: 'drawer',
    run: async (ctx) => {
      if (desktop()) return
      await openDrawer(ctx)
    },
  },
  {
    name: 'drawer-bottom',
    run: async (ctx) => {
      if (desktop()) return
      await openDrawer(ctx)
      await ctx.page.evaluate(() => {
        const nav = document.querySelector('aside.sidebar .side-nav')
        if (nav) nav.scrollTop = nav.scrollHeight
      })
      await ctx.settle()
    },
  },
  {
    name: 'drawer-new-project',
    run: async (ctx) => {
      if (desktop()) return
      await openDrawer(ctx)
      await press(ctx.page.getByRole('button', { name: 'New project' }))
      await ctx.settle()
    },
  },

  // A task opened over the list, and back to it.
  { name: 'task', run: (ctx) => openTask(ctx) },
  {
    name: 'task-back',
    run: async (ctx) => {
      if (desktop()) return
      await openTask(ctx)
      await back(ctx.page)
      await ctx.settle()
    },
  },
  {
    name: 'task-back-button',
    run: async (ctx) => {
      if (desktop()) return
      await openTask(ctx)
      await press(ctx.page.getByRole('button', { name: /^Back to/ }))
      await ctx.settle()
    },
  },
  {
    name: 'task-again',
    run: async (ctx) => {
      // Back, and the same task once more: it opens again.
      if (desktop()) return
      await openTask(ctx)
      await back(ctx.page)
      await ctx.settle()
      await openTask(ctx)
    },
  },
  {
    name: 'task-bottom',
    run: async (ctx) => {
      await openTask(ctx)
      await toEnd(ctx)
    },
  },
  {
    name: 'task-with-details',
    run: async (ctx) => {
      // The task with the most on it: a project, a reminder, tags, time.
      await openTask(ctx, 'Book the van')
    },
  },
  {
    name: 'task-purpose',
    run: async (ctx) => {
      await openTask(ctx)
      await press(ctx.page.getByRole('button', { name: 'Add…' }))
      await menuRow(ctx.page, 'Goal or area')
      await ctx.settle(200)
      await press(
        ctx.page
          .getByRole('button', { name: /No goal or area|Same as the project|Filed under/ })
          .first(),
      )
      await ctx.settle()
    },
  },
  {
    name: 'task-keyboard',
    run: async (ctx) => {
      await openTask(ctx)
      await raiseKeyboard(ctx)
      await ctx.page.locator('textarea.title').click()
      await ctx.settle()
    },
  },
  {
    name: 'task-notes-keyboard',
    run: async (ctx) => {
      await openTask(ctx)
      await toEnd(ctx)
      await ctx.page.locator('textarea.notes').click()
      await raiseKeyboard(ctx)
    },
  },
  {
    name: 'task-book',
    run: async (ctx) => {
      await openTask(ctx)
      await toEnd(ctx)
      await paneAction(ctx.page, 'schedule', 'Book time')
      await ctx.settle()
      await toEnd(ctx)
    },
  },
  {
    name: 'task-delete-asks',
    run: async (ctx) => {
      await openTask(ctx)
      await toEnd(ctx)
      await paneAction(ctx.page, 'delete', 'Delete task')
      await ctx.settle()
    },
  },
  // The pane's ⋯ with the rest of the row's menu, and the task done.
  {
    name: 'task-more',
    run: async (ctx) => {
      await openTask(ctx)
      await press(ctx.page.locator('[role="toolbar"] [data-action="more"]').first())
      await ctx.settle()
    },
  },
  {
    name: 'task-done',
    run: async (ctx) => {
      await openTask(ctx)
      await paneAction(ctx.page, 'done', 'Mark as done')
      await ctx.settle()
    },
  },
  {
    name: 'task-delete-back',
    run: async (ctx) => {
      // Confirmed: the task is gone and the list is what is left.
      await openTask(ctx)
      await toEnd(ctx)
      await paneAction(ctx.page, 'delete', 'Delete task')
      await ctx.settle()
      await press(ctx.page.locator('.sheet .btn-danger'))
      await ctx.settle(600)
    },
  },

  // A row's menu: the button on a phone, a right-click on a desktop.
  {
    name: 'row-menu',
    run: async ({ page, settle }) => {
      if (desktop()) {
        await page
          .getByText('Ring the dentist back', { exact: true })
          .first()
          .click({ button: 'right' })
      } else {
        // The row has no button on a phone: a long press raises the menu, which
        // is the contextmenu event, at the finger.
        const box = await page.locator('[data-row]').first().boundingBox()
        await page
          .locator('[data-row]')
          .first()
          .dispatchEvent('contextmenu', {
            clientX: box.x + box.width / 2,
            clientY: box.y + box.height / 2,
            bubbles: true,
          })
      }
      await settle()
    },
  },

  // A row half way through a swipe to the left: Today or Tomorrow showing
  // behind it, the finger still down.
  {
    name: 'swipe-half',
    moving: true,
    run: async ({ page }) => {
      if (desktop()) return
      const y = await middle(page.locator('[data-row]'))
      await drag(
        page,
        [
          { x: 330, y },
          { x: 200, y },
        ],
        { hold: true },
      )
    },
  },

  // A project: its tasks, their subtasks, and its board.
  { name: 'project', run: openProject },
  {
    name: 'project-bottom',
    run: async (ctx) => {
      await openProject(ctx)
      await toEnd(ctx)
    },
  },
  {
    name: 'project-collapsed',
    run: async (ctx) => {
      await openProject(ctx)
      await press(ctx.page.getByRole('button', { name: /of \d+ done/ }).first())
      await ctx.settle()
    },
  },
  {
    name: 'project-add-subtask',
    run: async (ctx) => {
      await openProject(ctx)
      await press(ctx.page.getByRole('button', { name: 'Add a subtask' }).first())
      await ctx.settle()
    },
  },

  // Sessions: the page of them, one looked at, one changed, one under way.
  { name: 'sessions', run: openSessions },
  { name: 'session', run: (ctx) => openSession(ctx, 'Today', 1) },
  { name: 'session-saved', run: (ctx) => openSession(ctx, 'Saved') },
  {
    name: 'session-step',
    run: async (ctx) => {
      await openSession(ctx, 'Saved')
      await press(ctx.page.getByText('Look back over the calendar').first())
      await ctx.settle()
    },
  },
  {
    name: 'session-new',
    run: async (ctx) => {
      await openSessions(ctx)
      await bar(ctx.page, 'new-session', 'New session')
      await ctx.settle(600)
    },
  },
  {
    name: 'session-now',
    run: async (ctx) => {
      await openSessions(ctx)
      await press(ctx.page.getByRole('button', { name: 'Start', exact: true }).nth(1))
      await ctx.settle(800)
    },
  },
  {
    name: 'session-back',
    run: async (ctx) => {
      if (desktop()) return
      await openSession(ctx, 'Saved')
      await back(ctx.page)
      await ctx.settle()
    },
  },
  { name: 'board', run: showBoard },
  {
    name: 'board-next',
    run: async (ctx) => {
      // The strip slid to its second column.
      await showBoard(ctx)
      await ctx.page.evaluate(() => {
        const board = document.querySelector('.board')
        if (board) board.scrollLeft = board.clientWidth
      })
      await ctx.settle(500)
    },
  },
  {
    name: 'board-end',
    run: async (ctx) => {
      await showBoard(ctx)
      await ctx.page.evaluate(() => {
        const board = document.querySelector('.board')
        if (board) board.scrollLeft = board.scrollWidth
      })
      await ctx.settle(500)
    },
  },
  {
    name: 'board-card',
    run: async (ctx) => {
      await showBoard(ctx)
      await press(ctx.page.locator('[data-card] .cardbody').first())
      await ctx.settle(600)
    },
  },
  {
    name: 'board-card-back',
    run: async (ctx) => {
      if (desktop()) return
      await showBoard(ctx)
      await press(ctx.page.locator('[data-card] .cardbody').first())
      await ctx.settle(600)
      await back(ctx.page)
      await ctx.settle()
    },
  },
  {
    name: 'board-add',
    run: async (ctx) => {
      await showBoard(ctx)
      await press(ctx.page.getByRole('button', { name: /^Add to / }).first())
      await ctx.settle()
    },
  },
  {
    name: 'board-menu',
    run: async (ctx) => {
      await showBoard(ctx)
      await ctx.page
        .locator('[data-card]')
        .first()
        .dispatchEvent('contextmenu', { clientX: 120, clientY: 300 })
      await ctx.settle()
    },
  },

  // What the assistant proposed, under the task it would change; and
  // Dismiss, with its reasons.
  {
    name: 'proposal',
    run: async ({ page, settle }) => {
      await press(page.getByRole('button', { name: /^Open suggestion: Update task/ }).first())
      await settle(600)
    },
  },
  {
    name: 'proposal-decline',
    run: async (ctx) => {
      await press(ctx.page.getByRole('button', { name: /^Open suggestion: Update task/ }).first())
      await ctx.settle(600)
      await paneAction(ctx.page, 'dismiss', 'Dismiss')
      await ctx.settle()
    },
  },

  // Goals: every goal under its area, one goal's page, and its targets.
  { name: 'goals', run: openGoals },
  {
    name: 'goals-goal',
    run: async (ctx) => {
      await openGoals(ctx)
      await press(ctx.page.locator('.goalrow', { hasText: 'Ship the vault rewrite' }))
      await ctx.settle(600)
    },
  },
  {
    name: 'goals-goal-bottom',
    run: async (ctx) => {
      await openGoals(ctx)
      await press(ctx.page.locator('.goalrow', { hasText: 'Ship the vault rewrite' }))
      await ctx.settle(600)
      await toEnd(ctx)
    },
  },
  {
    name: 'goals-goal-back',
    run: async (ctx) => {
      if (desktop()) return
      await openGoals(ctx)
      await press(ctx.page.locator('.goalrow', { hasText: 'Ship the vault rewrite' }))
      await ctx.settle(600)
      await back(ctx.page)
      await ctx.settle()
    },
  },
  {
    name: 'goals-add-target',
    run: async (ctx) => {
      await openGoals(ctx)
      await press(ctx.page.locator('.goalrow', { hasText: 'Ship the vault rewrite' }))
      await ctx.settle(600)
      await paneAction(ctx.page, 'target', 'Add a target')
      await ctx.settle()
      await toEnd(ctx)
    },
  },
  {
    name: 'goals-edit-target',
    run: async (ctx) => {
      await openGoals(ctx)
      await press(ctx.page.locator('.goalrow', { hasText: 'Ship the vault rewrite' }))
      await ctx.settle(600)
      await press(ctx.page.getByRole('button', { name: /^Edit targets/ }).first())
      await ctx.settle()
    },
  },
  {
    name: 'goals-goal-more',
    run: async (ctx) => {
      await openGoals(ctx)
      await press(ctx.page.locator('.goalrow', { hasText: 'Ship the vault rewrite' }))
      await ctx.settle(600)
      await press(ctx.page.locator('[role="toolbar"] [data-action="more"]').first())
      await ctx.settle()
    },
  },
  {
    name: 'goals-goal-status',
    run: async (ctx) => {
      // The chevron beside Complete: the other states the goal can be in.
      await openGoals(ctx)
      await press(ctx.page.locator('.goalrow', { hasText: 'Ship the vault rewrite' }))
      await ctx.settle(600)
      await press(ctx.page.locator('[role="toolbar"] .variants').first())
      await ctx.settle()
    },
  },
  {
    name: 'goals-new-goal',
    run: async (ctx) => {
      await openGoals(ctx)
      await ctx.page.locator('input.newgoal').first().fill('Learn to sail')
      await ctx.settle()
    },
  },
  {
    name: 'goal-projects',
    run: async (ctx) => {
      await goTo(ctx, /Ship the vault rewrite/)
    },
  },
  {
    name: 'goal-projects-more',
    run: async (ctx) => {
      await goTo(ctx, /Ship the vault rewrite/)
      await press(ctx.page.locator('[role="toolbar"] [data-action="more"]').first())
      await ctx.settle()
    },
  },
  {
    name: 'goal-projects-empty',
    run: async (ctx) => {
      await goTo(ctx, /Vera rides without stabilisers/)
    },
  },
]

/** The keyboard (and typing at the page) is a phone's: a desktop run shows the app's home for those. */
const withKeyboard = (scenario) =>
  /keyboard|format/.test(scenario.name)
    ? { ...scenario, run: async (ctx) => (desktop() ? undefined : scenario.run(ctx)) }
    : scenario

export default {
  todo: scenarios.map(withKeyboard),
}

// The feed app on a phone: the list of stories, a story opened over it (an
// article, an episode, one from Hacker News) and back out of each layer, the
// filters, the sidebar's drawer, Up Next, Recommended, the dialogs that follow
// something and browse podcasts, an episode playing, and the empty states.
// See ../scenarios.mjs.
//
// The mock follows Longform Weekly, Shipyard Notes, Hacker News, The Old
// Radio Blog, The Slow Hour (a podcast), Frame by Frame, The Download, The
// Algorithm and TLDR. Its clock is stopped at Wednesday 25 November, 10:30.
//
// A screen only a phone has -- the drawer -- is skipped in a `--desktop` run
// (see `check.mjs`): the desktop is compared screen for screen, and a
// scenario that cannot reach the screen shows the app's home instead.

import { back, barAction, barView, drag, menuRow, middle, press, openSearch } from '../helpers.mjs'

const desktop = () => globalThis.PHONE_CHECK_DESKTOP === true

const openDrawer = async ({ page, settle }) => {
  await press(page.getByRole('button', { name: 'Show the sidebar' }))
  await settle()
}

/** A row of the sidebar: in the drawer on a phone, beside the list on a desktop. */
const chooseRow = (name) => async (ctx) => {
  if (!desktop()) await openDrawer(ctx)
  await press(ctx.page.locator('.side-row', { hasText: name }).first())
  await ctx.settle(500)
}

/** The sidebar's add button. */
const sideButton = (label) => async (ctx) => {
  if (!desktop()) await openDrawer(ctx)
  await press(ctx.page.getByRole('button', { name: label }))
  await ctx.settle(600)
}

/** A row of the ⋯ beside "Following". */
const followingMenu = (label) => async (ctx) => {
  await sideButton('More for what you follow')(ctx)
  await menuRow(ctx.page, label)
  await ctx.settle(600)
}

/** A tab of the list, or -- when a dialog is open -- of the dialog (the drawer
 *  has tabs of its own with the same words, which a dialog's scrim covers). */
const tab = (name) => async (ctx) => {
  const scope = ctx.page.locator('[role=dialog]')
  const within = (await scope.count()) > 0 ? scope : ctx.page
  await press(within.getByRole('tab', { name, exact: true }).first())
  await ctx.settle()
}

/** Unread, All or Saved: the title's views on a phone, tabs over the list on a desktop. */
const show = (name) => async (ctx) => {
  await barView(ctx.page, name, () => tab(name)(ctx))
  await ctx.settle()
}

/** The first story row whose text has `title`. */
const openStory = (title) => async (ctx) => {
  await press(ctx.page.locator('button.row', { hasText: title }).first())
  await ctx.settle(700)
}

const scrollStoryToEnd = async ({ page, settle }) => {
  await page.evaluate(() => {
    for (const el of document.querySelectorAll('article.story .scroll'))
      el.scrollTop = el.scrollHeight
  })
  await settle()
}

/** A button of the open story's action pane, by its id: `listen`, `main`, `more`... */
const pane = (page, id) =>
  page.locator(`article.story [role="toolbar"] [data-action="${id}"]`).first()

/** The pane's ⋯ menu opened, and the row named `label` in it chosen when given. */
const paneMore = (label) => async (ctx) => {
  await press(pane(ctx.page, 'more'))
  await ctx.settle()
  if (label) {
    await menuRow(ctx.page, label)
    await ctx.settle()
  }
}

/** Play the episode whose row has `title` from its page, then open the player. */
const openPlayer = (title) => async (ctx) => {
  await openStory(title)(ctx)
  await press(pane(ctx.page, 'listen'))
  await ctx.settle(900)
  // A phone's strip is away while the episode playing is the page open, and
  // the page's menu opens the player.
  if (desktop()) await press(ctx.page.getByRole('button', { name: /^Open the player/ }))
  else {
    await press(pane(ctx.page, 'more'))
    await ctx.settle()
    await menuRow(ctx.page, 'Now playing')
  }
  await ctx.settle(600)
}

/**
 * Play the Up Next entry whose title begins `title`, through the page's own
 * stores: the Feed's list draws only the rows on screen, so an older episode
 * has no row to press until it is scrolled to.
 */
const playQueued = (title) => async (ctx) => {
  await ctx.page.evaluate(async (title) => {
    const { upnext } = await import('/src/lib/feed/upnext.svelte.ts')
    const { player } = await import('/src/lib/player/player.svelte.ts')
    await upnext.load()
    const item = upnext.items.find((i) => i.entry.title.startsWith(title))
    if (item) await player.playItem(item)
  }, title)
  await ctx.settle(900)
}

/** `playQueued`, then the player opened. */
const openQueued = (title) => async (ctx) => {
  await playQueued(title)(ctx)
  await press(ctx.page.getByRole('button', { name: /^Open the player/ }))
  await ctx.settle(600)
}

/** The player's own controls: the panel, or a phone's Now Playing sheet. */
const inPlayer = (page) => page.getByRole('complementary', { name: 'Player' })

/**
 * Wait for the topics of what is playing (the mock's Episode 40 has them),
 * then jump into its first ad, a couple of seconds in, so Skip ad shows. The
 * stores are the page's own modules, imported at the address the app loads
 * them from.
 */
const intoAd = async ({ page, settle }) => {
  await page.evaluate(async () => {
    const { topics } = await import('/src/lib/player/topics.svelte.ts')
    const { player } = await import('/src/lib/player/player.svelte.ts')
    for (let i = 0; i < 40 && topics.ads.length === 0; i++) {
      await new Promise((done) => setTimeout(done, 100))
    }
    const ad = topics.ads[0]
    if (ad) player.seek(ad.startMs + 2000)
  })
  await settle(600)
}

const quick = (run) => async (ctx) => {
  // A scenario that cannot find its control fails in seconds, not half a minute.
  ctx.page.setDefaultTimeout(8000)
  // Which tab of the list was last used is kept in the browser, and an earlier
  // scenario left it where it liked.
  const unread = desktop()
    ? ctx.page.getByRole('tab', { name: 'Unread', exact: true })
    : ctx.page.locator('header.strip .names-button')
  if (run && (await unread.count())) await show('Unread')(ctx)
  await run?.(ctx)
}

const aStory = (page) => page.locator('button.row', { hasText: 'Notes on a faster build' })

const scenarios = [
  { name: 'home' },
  { name: 'home-all', run: show('All') },
  { name: 'home-saved', run: show('Saved') },
  {
    // Everything that narrows or orders the list, behind one button.
    name: 'home-filter',
    run: async (ctx) => {
      await barAction(ctx.page, 'filter', 'Filter', () =>
        press(ctx.page.locator('.listbar [data-action="filter"]')),
      )
      await ctx.settle()
    },
  },
  {
    // The title's menu: Unread, All, Saved.
    name: 'home-views',
    run: async (ctx) => {
      if (desktop()) return
      await press(ctx.page.locator('header.strip .names-button'))
      await ctx.settle()
    },
  },
  {
    // A story dragged to the right until letting go would mark it read, with
    // the finger still down: the colour and word behind it.
    name: 'swipe-half',
    moving: true,
    run: async ({ page }) => {
      if (desktop()) return
      const y = await middle(aStory(page))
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
    // Dragged left past the second step: Delete, over Save's place.
    name: 'swipe-left-far',
    moving: true,
    run: async ({ page }) => {
      if (desktop()) return
      const y = await middle(aStory(page))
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
    name: 'home-end',
    run: async ({ page, settle }) => {
      await page.evaluate(() => {
        for (const el of document.querySelectorAll('.story-rows')) el.scrollTop = el.scrollHeight
      })
      await settle()
    },
  },
  {
    name: 'drawer',
    run: async (ctx) => {
      if (desktop()) return
      await openDrawer(ctx)
    },
  },

  // A story opened over the list, and back.
  { name: 'story', run: openStory('last lighthouse keepers') },
  {
    name: 'story-back',
    run: async (ctx) => {
      await openStory('last lighthouse keepers')(ctx)
      if (desktop()) return
      await back(ctx.page)
      await ctx.settle()
    },
  },
  {
    name: 'story-end',
    run: async (ctx) => {
      await openStory('last lighthouse keepers')(ctx)
      await scrollStoryToEnd(ctx)
    },
  },
  {
    // The action pane's ⋯: what the strip had no room for, and the rest.
    name: 'story-more',
    run: async (ctx) => {
      await openStory('last lighthouse keepers')(ctx)
      await paneMore()(ctx)
    },
  },
  {
    // The ⋯ menu's "Reading settings": a popover under the pane on a desktop,
    // a sheet on a phone.
    name: 'story-reading-settings',
    run: async (ctx) => {
      await openStory('last lighthouse keepers')(ctx)
      await paneMore('Reading settings')(ctx)
    },
  },
  {
    // An episode's ⋯: Mark read, Remove download and the rest of it.
    name: 'episode-more',
    run: async (ctx) => {
      await openStory('Episode 41')(ctx)
      await paneMore()(ctx)
    },
  },
  {
    name: 'story-summary',
    run: async (ctx) => {
      await openStory('last lighthouse keepers')(ctx)
      await tab('Summary')(ctx)
    },
  },

  // An episode: its head, then getting it and playing it.
  { name: 'episode', run: openStory('Episode 41') },
  {
    name: 'episode-tabs',
    run: async (ctx) => {
      await openStory('Episode 41')(ctx)
      await tab('Transcript')(ctx)
    },
  },
  {
    name: 'episode-playing',
    run: async (ctx) => {
      await openStory('Episode 41')(ctx)
      await press(pane(ctx.page, 'listen'))
      await ctx.settle(900)
    },
  },
  { name: 'player', run: openPlayer('Episode 41') },
  {
    // A search kept while an episode plays: the field and Cancel, and what
    // is playing still in reach at the end.
    name: 'search-kept-playing',
    run: async (ctx) => {
      await openStory('Episode 41')(ctx)
      await press(pane(ctx.page, 'listen'))
      await ctx.settle(900)
      // A page has no search on a phone: its list has.
      if (!globalThis.PHONE_CHECK_DESKTOP) await back(ctx.page)
      await ctx.settle()
      await openSearch(ctx.page)
      await ctx.page.keyboard.type('episode')
      await ctx.page.keyboard.press('Enter')
      await ctx.settle()
    },
  },
  {
    // The sleep timer's menu, from the open player.
    name: 'player-sleep',
    run: async (ctx) => {
      await openPlayer('Episode 41')(ctx)
      await press(inPlayer(ctx.page).getByRole('button', { name: /^Sleep timer/ }))
      await ctx.settle()
    },
  },
  {
    // A timer set: the panel's button counts down.
    name: 'player-sleep-set',
    run: async (ctx) => {
      await openPlayer('Episode 41')(ctx)
      await press(inPlayer(ctx.page).getByRole('button', { name: /^Sleep timer/ }))
      await ctx.settle()
      await press(ctx.page.getByRole('menuitem', { name: 'In 30 minutes' }))
      await ctx.settle()
    },
  },
  {
    // "Custom…": a length of one's own.
    name: 'player-sleep-custom',
    run: async (ctx) => {
      await openPlayer('Episode 41')(ctx)
      await press(inPlayer(ctx.page).getByRole('button', { name: /^Sleep timer/ }))
      await ctx.settle()
      await press(ctx.page.getByRole('menuitem', { name: 'Custom…' }))
      await ctx.settle()
    },
  },
  {
    // A phone's menu at the top of the sheet: Mark played, Stop, and the
    // conversation typed.
    name: 'player-more',
    run: async (ctx) => {
      await openPlayer('Episode 41')(ctx)
      if (desktop()) return
      await press(inPlayer(ctx.page).getByRole('button', { name: 'More', exact: true }))
      await ctx.settle()
    },
  },
  {
    // The conversation about what is playing, typed: "Ask about this" and then
    // "By typing" on the desktop, a row of a phone's menu. It opens,
    // and names what is playing.
    name: 'player-ask',
    run: async (ctx) => {
      await openPlayer('Episode 41')(ctx)
      if (desktop()) {
        const ask = inPlayer(ctx.page).getByRole('button', { name: 'Ask about this' })
        await press(ask)
        await ctx.settle()
        // Without a voice the button opens the typed one itself.
        const typed = ctx.page.getByRole('menuitem', { name: 'By typing' })
        if (await typed.count()) await press(typed)
      } else {
        await press(inPlayer(ctx.page).getByRole('button', { name: 'More', exact: true }))
        await ctx.settle()
        await press(ctx.page.getByRole('menuitem', { name: 'Ask about this' }))
      }
      await ctx.settle(900)
    },
  },
  {
    name: 'player-back',
    run: async (ctx) => {
      await openPlayer('Episode 41')(ctx)
      if (desktop()) return
      await back(ctx.page)
      await ctx.settle()
    },
  },
  {
    // An episode with topics (the mock's Episode 40): the list of them, the
    // one playing marked, an ad between two.
    name: 'player-topics',
    run: async (ctx) => {
      await openQueued('Episode 40')(ctx)
      await press(inPlayer(ctx.page).getByRole('tab', { name: /^Topics/ }))
      await ctx.settle()
    },
  },
  {
    // In an ad: Skip ad, with the time it has left, between the times under
    // the scrubber.
    name: 'player-ad',
    run: async (ctx) => {
      await openQueued('Episode 40')(ctx)
      await intoAd(ctx)
    },
  },
  {
    // In an ad with the player shut: the top bar's pill offers Skip ad -- on a
    // phone, in the title's place.
    name: 'player-ad-bar',
    run: async (ctx) => {
      await playQueued('Episode 40')(ctx)
      await intoAd(ctx)
    },
  },
  {
    name: 'list-playing',
    run: async (ctx) => {
      await show('All')(ctx)
      await press(ctx.page.getByRole('button', { name: /^Play$/ }).first())
      await ctx.settle(900)
    },
  },

  // A source of its own, with the points and sort of Hacker News.
  { name: 'source-hn', run: chooseRow('Hacker News') },
  {
    name: 'source-hn-story',
    run: async (ctx) => {
      await chooseRow('Hacker News')(ctx)
      await openStory('pocket-sized weather station')(ctx)
    },
  },
  { name: 'source-podcast', run: chooseRow('The Slow Hour') },

  // The pages that are not a list of stories.
  { name: 'upnext', run: chooseRow('Up Next') },
  { name: 'recommended', run: chooseRow('Recommended') },
  {
    name: 'recommended-story',
    run: async (ctx) => {
      await chooseRow('Recommended')(ctx)
      await press(ctx.page.locator('button.row').first())
      await ctx.settle(700)
    },
  },
  { name: 'history', run: chooseRow('History') },

  // Following something, and browsing for it.
  { name: 'add', run: sideButton('Follow something') },
  {
    name: 'add-hn',
    run: async (ctx) => {
      await sideButton('Follow something')(ctx)
      await tab('Hacker News')(ctx)
    },
  },
  {
    name: 'add-mail',
    run: async (ctx) => {
      await sideButton('Follow something')(ctx)
      await tab('Mail')(ctx)
    },
  },
  {
    name: 'add-opml',
    run: async (ctx) => {
      await sideButton('Follow something')(ctx)
      await tab('OPML')(ctx)
    },
  },
  {
    name: 'add-found',
    run: async (ctx) => {
      await sideButton('Follow something')(ctx)
      const field = ctx.page.getByRole('textbox', { name: 'Web address' })
      await field.fill('https://example.com')
      await press(ctx.page.getByRole('button', { name: 'Look up' }))
      await ctx.settle(900)
    },
  },
  {
    name: 'add-back',
    run: async (ctx) => {
      await sideButton('Follow something')(ctx)
      if (desktop()) return
      await back(ctx.page)
      await ctx.settle()
    },
  },
  { name: 'directory', run: followingMenu('Browse podcasts and feeds…') },
  {
    name: 'directory-search',
    run: async (ctx) => {
      await followingMenu('Browse podcasts and feeds…')(ctx)
      await ctx.page.getByRole('searchbox', { name: 'Search podcasts' }).fill('radio')
      await ctx.settle(1200)
    },
  },
  {
    name: 'directory-feeds',
    run: async (ctx) => {
      await followingMenu('Browse podcasts and feeds…')(ctx)
      await tab('Sites')(ctx)
      await ctx.page.getByRole('searchbox', { name: /^Search, or paste/ }).fill('weather')
      await ctx.settle(1200)
    },
  },

  // The Feed's page of cards: over the list on a phone, beside it on a desktop.
  {
    name: 'cards',
    run: async ({ page, settle }) => {
      await barView(page, 'Overview')
      await settle(700)
    },
  },
  {
    name: 'cards-back',
    run: async ({ page, settle }) => {
      if (desktop()) return
      await barView(page, 'Overview')
      await settle(700)
      await back(page)
      await settle()
    },
  },

  // Nothing to show.
  {
    name: 'empty-search',
    run: async ({ page, settle }) => {
      await openSearch(page)
      const bar = page.getByRole('combobox', { name: /^Search the Feed/ })
      await bar.fill('zzzzqx')
      await bar.press('Enter')
      await settle(900)
    },
  },
  {
    name: 'caught-up',
    run: async ({ page, settle }) => {
      await barAction(page, 'mark-read', 'Mark all read', () =>
        press(page.getByRole('button', { name: 'Mark all read' })),
      )
      await settle()
    },
  },
  {
    // Last: the kind chosen is kept, and narrows every scenario after it.
    name: 'home-filter-podcasts',
    run: async (ctx) => {
      await barAction(ctx.page, 'filter', 'Filter', async () => {
        await followingMenu('Podcasts')(ctx)
      })
      if (!desktop()) await menuRow(ctx.page, 'Podcasts')
      await ctx.settle()
    },
  },
]

export default { feed: scenarios.map((s) => ({ ...s, run: quick(s.run) })) }

<script lang="ts">
  // Settings, as a page with a rail.
  //
  // It was a popover, then a dialog, and outgrew both. It is laid out the way
  // every other app in the window is: `AppBar` stays where it always is, the
  // list below is this page's left column the way `TodoNav` is the todo app's,
  // and the chosen page fills the rest. What the pages are, how they are
  // grouped and what the search box finds is `settings-map.ts`; which of them
  // this window offers is `settings-shown.ts`; how a setting is drawn is
  // `components/settings/`, and docs/plans/settings.md says when to use what.
  //
  // `App.svelte` draws it in the panes, in place of whichever app was open.
  // `app.section` is left untouched while this is open, so leaving Settings --
  // the close button, Escape outside a field, or picking a different app from
  // the bar -- returns to exactly what was there before.
  //
  // It is also, for the same reason, not modal: there is no focus trap and no
  // `role="dialog"`, and the window's shortcuts work over this exactly as they
  // do over Notes or Mail. Escape is a row in `shortcuts.svelte.ts`'s table,
  // not a handler here; the search box takes its own first.

  import { onDestroy, onMount, tick, untrack } from 'svelte'
  import { admin } from '../lib/admin.svelte'
  import { agent } from '../lib/agent.svelte'
  import { isWeb, mobileShell } from '../lib/api'
  import { assistant } from '../lib/assistant.svelte'
  import { jobs } from '../lib/jobs.svelte'
  import { notices } from '../lib/notices.svelte'
  import { panels } from '../lib/panels.svelte'
  import { closesOnBack, phone } from '../lib/phone.svelte'
  import { proposals } from '../lib/proposals.svelte'
  import {
    SETTINGS_GROUPS,
    SETTINGS_PAGES,
    searchSettings,
    settingsPageInfo,
    settingsParts,
    type SettingsEntry,
    type SettingsTab,
  } from '../lib/settings-map'
  import { SETTINGS_COMPONENTS } from '../lib/settings-pages'
  import { settingsEntryShown, settingsTabShown } from '../lib/settings-shown'
  import { app } from '../lib/state.svelte'
  import { inTopBar } from '../lib/topbar.svelte'
  import Icon from './Icon.svelte'
  import Symbol from './Symbol.svelte'

  const shown = $derived(SETTINGS_PAGES.filter((p) => settingsTabShown(p.id)))
  // A link can ask for a page whose app is switched off; `shown` leaves it out
  // of the list, so General is what opens rather than a page nobody can reach.
  const tab = $derived.by<SettingsTab>(() => {
    const asked = panels.settings ?? 'general'
    return shown.some((p) => p.id === asked) ? asked : 'general'
  })
  const here = $derived(settingsPageInfo(tab))
  const Page = $derived(SETTINGS_COMPONENTS[tab])

  // A phone has room for the list of pages or for one page, not both side by
  // side: it shows the list, a tap on a row shows that page over the whole
  // screen with a way back in the top bar, and back -- the button, Android's --
  // shows the list again. Opened *at* a page -- a link in another app's empty
  // state, "Turn it on" in Screen time -- it starts on that page, so the
  // list is what the plain way in (the bar's Settings, `panels.openSettings()`
  // with no tab, which is General) lands on. A page asked for while this is
  // open, by a link from one page to another, is shown the same way. On a
  // desktop the flag is kept and ignored.
  let pageOpen = $state(phone.on && panels.settings !== 'general')
  let asked = panels.settings
  $effect(() => {
    const t = panels.settings
    // A part or a section asked for is a page asked for, the last one too.
    const within = panels.settingsPart ?? panels.settingsSection
    untrack(() => {
      if (t === asked && within === null) return
      asked = t
      if (t !== null) pageOpen = true
    })
  })
  // Android's back closes the page first; Settings itself is closed by
  // `App.svelte`'s own layer, which this one has to lie over. Opened at a
  // page, both would be laid down in the one frame, this one first, so it
  // waits a turn: back then takes the page off, and the next back Settings.
  let armed = $state(false)
  onMount(() => {
    const t = setTimeout(() => (armed = true))
    return () => clearTimeout(t)
  })
  closesOnBack(
    () => phone.on && pageOpen && armed,
    () => (pageOpen = false),
  )
  const showList = $derived(!phone.on || !pageOpen)
  const showPage = $derived(!phone.on || pageOpen)

  // A phone's top bar: the list is "Settings", a page has the name of the
  // page and the way back to the list, and both have the way out. A page
  // with a page of its own inside -- a connection, an account -- says its own
  // after this one.
  inTopBar(() => {
    const close = {
      id: 'close',
      label: 'Close settings',
      icon: 'close',
      run: () => panels.closeSettings(),
    } as const
    return pageOpen
      ? {
          back: { label: 'Settings', run: () => (pageOpen = false) },
          title: here.label,
          actions: [close],
        }
      : { title: 'Settings', actions: [close] }
  })

  // Activity's count is what needs an answer now, and an answer can come due
  // while Settings is open on any page -- so the store is kept current for as
  // long as the rail is on screen, not only while its page is. Polled, not
  // pushed: see `notices.svelte.ts`.
  $effect(() => {
    if (!agent.supported) return
    // Untracked: what `use` reads to start polling is not what this
    // depends on, and a dependency on it would start it twice. It answers
    // its own release, which is this effect's teardown.
    return untrack(() => notices.use())
  })

  // Whether this window can administer its server, and whether the token is
  // held, is asked of the shell when Settings opens and when the connection
  // changes: cheap, and no network.
  $effect(() => {
    void app.remote?.id
    if (!isWeb && !mobileShell) void admin.refresh()
  })

  /** What Activity's row counts: what needs an answer, and what was done since
   *  it was last looked at. */
  const waiting = $derived(
    notices.needsYouCount +
      (app.supportsProposals ? proposals.unseen : 0) +
      (app.supportsRoutines ? assistant.unseen : 0) +
      (app.supportsJobs ? jobs.unseen : 0),
  )

  /** `shown`, under its group headings. A group with nothing left in it here
   *  is not drawn, heading and all. */
  const grouped = $derived(
    SETTINGS_GROUPS.map((g) => ({ ...g, pages: shown.filter((p) => p.group === g.id) })).filter(
      (g) => g.pages.length > 0,
    ),
  )

  function open(id: SettingsTab) {
    panels.openSettings(id)
    pageOpen = true
  }

  // ── Search ─────────────────────────────────────────────────────────────

  let query = $state('')
  const found = $derived(searchSettings(query, offered).slice(0, 12).map(placed))

  /** A window onto a vault another computer serves, or a phone: Devices says so
   *  where its sections would be. */
  const servesNothing = $derived(isWeb || !!app.remote || !app.can('serveOthers'))

  /** Whether this window has what `entry` names: `settingsEntryShown` answers
   *  for the page, and this for the sections and tabs a page leaves out. */
  function offered(entry: SettingsEntry): boolean {
    if (!settingsEntryShown(entry)) return false
    if (entry.at === 'Use another vault') return !servesNothing
    if (entry.part === 'browser') return app.supportsScreenTime
    return true
  }

  /** Where `entry` leads here. Letting an agent in has no tab in a window that
   *  cannot, so it leads to what says why. */
  function placed(entry: SettingsEntry): SettingsEntry {
    if (entry.part !== 'agents' || !servesNothing) return entry
    return { label: entry.label, tab: 'devices', at: 'Share on your network' }
  }

  /** "Web search › Access": where a hit is. */
  function whereIs(entry: SettingsEntry): string {
    const part = settingsParts(entry.tab).find((p) => p.id === entry.part)
    const page = settingsPageInfo(entry.tab).label
    return part && part.label !== entry.label ? `${page} › ${part.label}` : page
  }

  function goTo(entry: SettingsEntry) {
    panels.openSettings(entry.tab, entry.part ?? null, entry.at ?? null)
    pageOpen = true
    if (phone.on) query = ''
  }

  function searchKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && query) {
      e.preventDefault()
      e.stopPropagation()
      query = ''
    } else if (e.key === 'Enter' && !e.isComposing && found[0]) {
      e.preventDefault()
      goTo(found[0])
    }
  }

  // ── Landing on a section ───────────────────────────────────────────────

  let pane = $state<HTMLElement | null>(null)

  // A page starts at its top, whatever the one before it was scrolled to.
  $effect(() => {
    void tab
    if (pane) pane.scrollTop = 0
  })

  let stopLanding: (() => void) | undefined
  onDestroy(() => stopLanding?.())

  $effect(() => {
    const title = panels.settingsSection
    if (title === null || !pane) return
    const root = pane
    untrack(() => {
      stopLanding?.()
      stopLanding = landOn(root, title)
      panels.settingsSection = null
    })
  })

  /**
   * Scroll to the section titled `title`, and stay with it for a few seconds:
   * many pages read their settings before they draw them, so it may not be
   * there yet, and what loads above it later pushes it away. Anything the
   * person does ends this. Answers how to end it.
   */
  function landOn(root: HTMLElement, title: string): () => void {
    const inputs = ['pointerdown', 'keydown', 'wheel', 'touchstart'] as const
    const until = Date.now() + 4000
    let marked: Element | null = null
    let over = false
    const stop = () => {
      over = true
      clearInterval(timer)
      for (const name of inputs) window.removeEventListener(name, stop, true)
    }
    const look = () => {
      if (over) return
      const at = root.querySelector(`[data-section="${CSS.escape(title)}"]`)
      if (at) {
        // The pane alone: `scrollIntoView` also shoves the window's own
        // boxes up when the pane is still too short to reach.
        root.scrollTop += at.getBoundingClientRect().top - root.getBoundingClientRect().top - 16
        if (at !== marked) {
          marked = at
          at.classList.add('found')
          setTimeout(() => at.classList.remove('found'), 1600)
        }
      }
      if (Date.now() > until) stop()
    }
    const timer = setInterval(look, 100)
    for (const name of inputs) window.addEventListener(name, stop, { capture: true, passive: true })
    void tick().then(look)
    return stop
  }
</script>

<!-- This page's left column, the way `TodoNav` or `CalendarNav` is the todo
     or calendar app's -- see `Sidebar.svelte`, which draws exactly this shape
     around those. Settings has no app of its own to be drawn inside, so it
     draws its own aside rather than being handed one. -->
{#if showList}
  <aside class="nav shell-card">
    <!-- A phone has this in its top bar: `inTopBar`, above. -->
    <div class="head desktop-only">
      <h2 class="pane-title">Settings</h2>
      <button class="ghost" onclick={() => panels.closeSettings()} title="Close settings">
        <Icon name="close" size={16} />
      </button>
    </div>
    <div class="find">
      <span class="glass"><Icon name="search" size={15} /></span>
      <input
        class="field"
        type="search"
        placeholder="Search settings"
        aria-label="Search settings"
        autocomplete="off"
        spellcheck="false"
        bind:value={query}
        onkeydown={searchKey}
      />
    </div>
    {#if query.trim()}
      <div class="scroll side-nav tabs" role="group" aria-label="Settings found">
        {#each found as entry (`${entry.tab}/${entry.label}`)}
          <button class="side-row hit" onclick={() => goTo(entry)}>
            <span class="side-icon"
              ><Symbol name={settingsPageInfo(entry.tab).icon} size={17} /></span
            >
            <span class="side-text">
              <span>{entry.label}</span>
              <small>{whereIs(entry)}</small>
            </span>
          </button>
        {:else}
          <p class="hint none" role="status">Nothing called that.</p>
        {/each}
      </div>
    {:else}
      <nav class="scroll side-nav tabs" aria-label="Settings sections">
        {#each grouped as g (g.id)}
          <!-- A group with its heading as its name, so a screen reader announces
           "Apps" on entering one, the way the eye reads it. -->
          <div
            class="group"
            role="group"
            aria-labelledby={g.label ? `settings-group-${g.id}` : undefined}
            aria-label={g.label ? undefined : 'Jatayu'}
          >
            {#if g.label}
              <div class="side-head">
                <h3 class="eyebrow" id="settings-group-{g.id}">{g.label}</h3>
              </div>
            {/if}
            {#each g.pages as p (p.id)}
              <!-- No row is the open one on a phone: the list is a list of
               places to go, and the page is somewhere else. -->
              <button
                class="side-row tab"
                class:sel={tab === p.id && !phone.on}
                class:sub={p.sub}
                aria-current={tab === p.id && !phone.on ? 'page' : undefined}
                onclick={() => open(p.id)}
              >
                <span class="side-icon"><Symbol name={p.icon} size={17} /></span>
                <span class="side-text">{p.label}</span>
                {#if p.id === 'activity' && waiting > 0}
                  <span class="side-count strong">{waiting}</span>
                {/if}
                <span class="phone-only go"><Icon name="chevron" size={14} /></span>
              </button>
            {/each}
          </div>
        {/each}
      </nav>
    {/if}
  </aside>
{/if}

{#if showPage}
  <div class="shell-stage settings-stage">
    <main class="pane scroll" aria-label="Settings" bind:this={pane}>
      <div class="content">
        <!-- A desktop's page has a title too, drawn here for every tab so the
           pages need not each draw their own. A phone's is in the header
           above, outside what scrolls, so it is not said twice. -->
        {#if !phone.on}
          <header class="pagetitle">
            <h2 class="pane-title">{here.label}</h2>
            <p class="pane-sub">{here.about}</p>
          </header>
        {/if}
        <Page />
      </div>
    </main>
  </div>
{/if}

<style>
  /* The same width, background and border every app's sidebar draws with --
     see `Sidebar.svelte`'s own `.sidebar`, and `.shell-card` in app.css for
     the corners and lift a glass theme gives both. Settings is not handed that
     component (it has no journal list, no "All entries" row, none of what
     makes a sidebar a sidebar everywhere else), so this is a second place
     that says so; the two have to be kept in step by eye. */
  .nav {
    /* As tall as the row by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    width: var(--sidebar-w);
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--sidebar);
    border-right: var(--shell-rule);
  }
  /* A header the height of every app's own, so the row under the strip at
     the top of the window still lines up app to app, with a title and a
     close button. No allowance for the macOS window controls any more:
     they sit over that strip now (`TopBar.svelte`), not over this. */
  .head {
    display: flex;
    align-items: center;
    flex: none;
    height: var(--header-h);
    padding: 0 var(--sp-3) 0 var(--sp-4);
    border-bottom: 1px solid var(--border);
  }
  .head h2 {
    flex: 1;
  }
  .ghost {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    color: var(--fg-subtle);
  }
  .ghost:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }

  /* The rows are every app's sidebar rows -- app.css's "Sidebars" -- so
     a page picked here reads the way a folder picked in Mail does. What is
     Settings' own: the column itself, the search box over it, and the
     Assistant's pages set in under it, a size smaller. */
  .tabs {
    display: flex;
    flex-direction: column;
    padding-top: var(--sp-1);
  }
  /* Each group is a column of rows under a heading in every sidebar's own
     style. The first has none: it is the app itself. */
  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .find {
    position: relative;
    flex: none;
    padding: var(--sp-3) var(--sp-3) var(--sp-1);
  }
  .find .field {
    height: 34px;
    padding-left: 32px;
    font-size: var(--text-sm);
  }
  .glass {
    position: absolute;
    left: calc(var(--sp-3) + 10px);
    top: calc(var(--sp-3) + 17px);
    display: inline-flex;
    transform: translateY(-50%);
    color: var(--fg-faint);
    pointer-events: none;
  }
  /* What the search found: the setting, and where it is under it. */
  .hit {
    height: auto;
    min-height: var(--side-row-h);
    padding-block: 6px;
  }
  .hit .side-text {
    display: flex;
    flex-direction: column;
    white-space: normal;
  }
  .hit small {
    font-size: var(--text-xs);
    color: var(--fg-faint);
  }
  .none {
    padding: var(--sp-2) var(--sp-3);
  }
  .side-row.sub {
    height: calc(var(--side-row-h) - 4px);
    padding-left: calc(var(--sp-3) + 10px);
    font-size: var(--text-sm);
  }

  /* The page's own flex item, next to `.nav` the way every other app's main
     view sits next to its sidebar. Padding lives here rather than on
     `.content`, so the same top padding applies above every tab regardless
     of its own height. No room left at the foot for the floating assistant
     button: `App.svelte` does not draw it over Settings, whose corner is
     where a tab's Save is pinned. */
  .pane {
    /* As tall as the stage by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    flex: 1;
    min-width: 0;
    padding: var(--sp-8) var(--sp-8) 0;
  }
  /* The foot of the scroll, for a tab with no Save to end on. */
  .content::after {
    content: '';
    display: block;
    height: var(--settings-foot, var(--sp-8));
  }

  /* A tab with a draft ends on its `.save` row -- Assistant, Models, Mail
     sorting, Meetings and the rest each draw their own. Pinned to the foot
     of the pane, so Save is always at the bottom of what is on screen
     rather than wherever the end of a long page happens to have scrolled
     to, which was halfway up the window as often as not. Each panel keeps
     its own row's layout; this adds only where it sits and what is behind
     it: `--float`, opaque enough in a glass theme that the page scrolling
     underneath does not show through the button. It has to be the last
     thing in its panel, with nothing that saves itself after it -- a panel
     with such a section puts it on a tab of its own (`SubTabs`). */
  .pane .content > :global(.save) {
    position: sticky;
    bottom: 0;
    z-index: 2;
    margin-bottom: calc(-1 * var(--settings-foot, var(--sp-8)));
    padding-bottom: var(--sp-4);
    background: var(--float);
  }

  /* The page's title and the one line under it, above whichever tab is
     drawn. */
  .pagetitle {
    margin-bottom: var(--sp-6);
  }
  .pagetitle .pane-title {
    font-size: var(--text-xl);
  }
  .pagetitle .pane-sub {
    margin-top: var(--sp-1);
    font-size: var(--text-sm);
    white-space: normal;
  }

  /* One column, every tab: the same `--measure` the journal's own editor is
     wrapped to, centred the same way. This used to opt a handful of
     list-heavy tabs out to the pane's full width -- a row of email accounts
     reads fine stretched, the thinking went -- but the width and the left
     edge then changed walking from tab to tab, which read as broken rather
     than considered. A row of accounts or of routines is no harder to read
     at this width than a row in any other list in this application, and a
     settings page people visit rarely is not the place to ask them to
     relearn where the edge is. */
  .content {
    width: 100%;
    max-width: calc(var(--measure) + var(--sp-8) * 2);
    margin: 0 auto;
  }

  /* ── A phone ──────────────────────────────────────────────────────────
     The list of pages is the screen, then one page is. See `pageOpen`. */
  :global([data-phone]) .nav {
    flex: 1;
    width: auto;
    min-width: 0;
    border-right: 0;
    padding-left: var(--safe-left);
    padding-right: var(--safe-right);
  }
  /* The indent is the cue; the row is still a finger's height. */
  :global([data-phone]) .side-row.sub {
    height: auto;
  }
  .go {
    display: none;
    flex: none;
    color: var(--fg-faint);
  }
  :global([data-phone]) .go {
    display: inline-flex;
  }
  /* The page, under the top bar. */
  :global([data-phone]) .settings-stage {
    flex-direction: column;
    padding-left: var(--safe-left);
    padding-right: var(--safe-right);
  }
  :global([data-phone]) .pane {
    height: auto;
    flex: 1;
    padding: var(--sp-4) var(--sp-4) 0;
    --settings-foot: calc(var(--sp-4) + var(--bar-clear));
  }
  :global([data-phone]) .tabs {
    padding-bottom: var(--fab-clear);
  }
  :global([data-phone]) .find .field {
    height: 42px;
    font-size: 16px;
  }
  :global([data-phone]) .glass {
    top: calc(var(--sp-3) + 21px);
  }
  /* A pinned Save with a message and two or three buttons beside it is wider
     than the screen: it wraps instead of running off the left edge. */
  :global([data-phone]) .pane .content > :global(.save) {
    padding-bottom: var(--settings-foot);
    flex-wrap: wrap;
    row-gap: var(--sp-2);
  }
  /* A choice between a few words -- the same control, drawn again in every
     page that has one -- wraps rather than cutting off its last option, each
     a finger tall. `.segmented` is the older per-page copy some pages still
     draw; it goes when they move to `.seg-group`. */
  :global([data-phone]) .settings-stage :global(:is(.segmented, .seg-group)) {
    flex-wrap: wrap;
  }
  :global([data-phone]) .settings-stage :global(.segmented > .seg),
  :global([data-phone]) .settings-stage :global(.seg-group > .seg-opt) {
    flex: 1 1 auto;
    height: auto;
    min-height: 40px;
    white-space: normal;
  }
  /* A link-looking button that stands on its own -- the Edit, Duplicate and
     Delete under a card, Forget beside a fact -- is an action, so it is a
     finger tall. One in the middle of a sentence is a word and stays one. */
  :global([data-phone])
    .settings-stage
    :global(
      :not(p, small, span, label, em, strong, li, dd, b)
        > :is(button.link, button.textlink, button.linkish)
    ) {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    padding-inline: var(--sp-2);
  }
  /* A setting whose words sit beside a button or a menu -- "Rescan now",
     "Keep the trash for" -- is a sentence a column wide and a control, which
     left the sentence a few words a line. The control goes under it. Drawn
     by four pages, each with its own copy of the row. */
  :global([data-phone]) .settings-stage :global(.row-setting:has(> .btn, > select)) {
    flex-direction: column;
    align-items: stretch;
    gap: var(--sp-2);
  }
  :global([data-phone]) .settings-stage :global(.row-setting:has(> .btn, > select) > .btn) {
    align-self: flex-start;
  }
  /* What every page's fields are, whatever each says of its own: sixteen
     pixels or more, or iOS zooms the page into one when it takes focus. A
     page's own rule for a field's size is more specific than the shared
     phone one in app.css, so this has to be said over it. */
  :global([data-phone])
    .settings-stage
    :global(
      input:not(
        [type='checkbox'],
        [type='radio'],
        [type='range'],
        [type='color'],
        [type='file'],
        [type='hidden']
      )
    ),
  :global([data-phone]) .settings-stage :global(textarea),
  :global([data-phone]) .settings-stage :global(select) {
    font-size: max(16px, 1em) !important;
  }
  /* A tick or a dot a finger can hit; the label round it is the target, this
     is what it is aimed at. */
  :global([data-phone]) .settings-stage :global(input[type='checkbox']:not(.switch)),
  :global([data-phone]) .settings-stage :global(input[type='radio']) {
    width: 24px;
    height: 24px;
  }
  /* And what a tick is in is the target: a line with one on it is a finger
     tall, however short its words. */
  :global([data-phone])
    .settings-stage
    :global(label:has(> input[type='checkbox'], > input[type='radio'])) {
    min-height: 44px;
  }
</style>

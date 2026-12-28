<script lang="ts">
  // The strip across the top of the window: the sidebar's fold button, and
  // the one field that searches and does things -- see `CommandBar.svelte`.
  // Towards the right end, a few counts the person picked
  // (`GlanceStrip.svelte`).
  //
  // Across the whole window rather than over one app, because neither thing
  // in it belongs to an app. The fold button is the app bar's neighbour for
  // the same reason the app bar is outside the sidebar: it changes the shape
  // of whatever is open. The bar is the same field in every app, in the same
  // place, which is the point of having one.
  //
  // It is also the window's title bar, and the only one: the empty
  // stretches of it are where the window is dragged from, and a double
  // click on one maximises it. On macOS the system draws its controls over
  // this strip's left end (`titleBarStyle: Overlay`) -- nothing of ours is
  // drawn under them. Everywhere else the window has no bar of its own, so
  // its minimise, maximise and close buttons are ours, at the right end --
  // see `WindowControls.svelte`.
  //
  // On a phone it is the open app's header too: the app's name for where it
  // is and what can be done there, between the button at each end -- see
  // `topbar.svelte.ts` for how an app says so, and `TopBarApp.svelte` for how
  // it is drawn. An app that has said nothing has its name there.

  import { app } from '../../lib/state.svelte'
  import { appleKeyboard } from '../../lib/platform'
  import { pinned } from '../../lib/shell/appwindow'
  import { meetings } from '../../lib/meetings/meetings.svelte'
  import { APPS, hasSidebar } from '../../lib/apps'
  import { panels } from '../../lib/ui/panels.svelte'
  import { sidebar } from '../../lib/shell/sidebar.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import { glance } from '../../lib/shell/glance.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { searchNow } from '../../lib/shell/screen.svelte'
  import { settleSearch, type TopBarSpec } from '../../lib/ui/topbar'
  import { topbar } from '../../lib/ui/topbar.svelte'
  import ActivityBell from '../activity/ActivityBell.svelte'
  import CommandBar from './CommandBar.svelte'
  import GlanceStrip from './GlanceStrip.svelte'
  import HelpButton from '../help/HelpButton.svelte'
  import Icon from '../ui/Icon.svelte'
  import ListenPlayer from '../player/ListenPlayer.svelte'
  import Logo from '../ui/Logo.svelte'
  import PlayerBar from '../player/PlayerBar.svelte'
  import RecordingPill from '../meetings/RecordingPill.svelte'
  import SessionPill from '../sessions/SessionPill.svelte'
  import TopBarApp from './TopBarApp.svelte'
  import UpdatePill from './UpdatePill.svelte'
  import WindowControls from './WindowControls.svelte'

  const mac = appleKeyboard

  /** Some apps have no sidebar, and Settings and Activity stand in its place. */
  const foldable = $derived(hasSidebar(app.section) && panels.settings === null)
  const folded = $derived(foldable && sidebar.folded(app.section))

  /** On a phone: the bar is its round button, at the strip's right end,
   *  rather than a field across it. See `CommandBar.svelte`. */
  let searchFolded = $state(false)
  /** The field is being typed in, rather than only holding a search. */
  let searchTyping = $state(false)

  /** What the open screen puts in a phone's bar, or at least its name. */
  const here = $derived.by((): TopBarSpec | null => {
    if (!phone.on) return null
    const said = topbar.spec ?? {
      title:
        panels.settings === 'activity'
          ? 'Activity'
          : panels.settings !== null
            ? 'Settings'
            : APPS[app.section].label,
    }
    return settleSearch(said, searchNow() !== null)
  })
  /** No search button: a page over a list has the way back instead, and some
   *  screens want its room. The field is still in the page for a keyboard. */
  const searchless = $derived(!!here && !here.search)
</script>

<header
  class="strip"
  class:searching={phone.on && searchTyping}
  class:search-folded={phone.on && searchFolded}
  data-tauri-drag-region
>
  <div class="lead" data-tauri-drag-region>
    <!-- A window of one app has no app bar and no Ask: the mark says whose
         window it is. The main one has said so twice by then. -->
    {#if !mac && pinned}<Logo size={18} tile />{/if}
  </div>

  <div class="side" class:bare={!foldable && !here?.back} data-tauri-drag-region>
    {#if foldable && !here?.back}
      <!-- Resting on it shows a folded sidebar for a moment, the way the
           window's left edge does: the button is where somebody looking for
           the sidebar will put the pointer first. -->
      <button
        class="fold"
        class:folded={folded && !phone.on}
        onclick={() => (phone.on ? sidebar.open() : sidebar.toggle(app.section))}
        onpointerenter={(e) => {
          if (folded && e.pointerType === 'mouse') sidebar.reach()
        }}
        onpointerleave={() => {
          if (folded) sidebar.release()
        }}
        aria-pressed={phone.on ? undefined : !folded}
        aria-label={folded || phone.on ? 'Show the sidebar' : 'Hide the sidebar'}
        data-shortcut="window:sidebar"
      >
        <Icon name="sidebar" size={17} weight={1.7} />
      </button>
    {/if}
    <!-- A window of one app has no app bar, where the recording pill
         lives, and a Notes or Calendar window can start a recording: it is
         shown, and stopped, from here instead. See `appwindow.ts`. -->
    {#if pinned && meetings.supported && (app.canShow('notes') || meetings.capture)}
      <RecordingPill />
    {/if}
  </div>

  {#if here && !searchTyping}
    <TopBarApp
      spec={here}
      compact={!searchFolded}
      searchLabel={searchNow()?.placeholder ?? 'Find a command'}
    />
  {/if}

  <div class="middle">
    <CommandBar
      bind:folded={searchFolded}
      bind:typing={searchTyping}
      buttonless={searchless}
      elsewhere={!!here}
    />
  </div>

  <!-- A right-click on the counts, or on the empty part of this column
       around them, chooses what they are. The players and the window's own
       buttons keep their right-click. -->
  <div
    class="end"
    data-tauri-drag-region
    oncontextmenu={(e) => {
      if (phone.on || !(e.target instanceof Element)) return
      if (e.target === e.currentTarget || e.target.closest('[data-glance]')) {
        menu.show(e, glance.chooserItems())
      }
    }}
    role="presentation"
  >
    <!-- Whatever is being read aloud: here and not in an app, so it plays on
         and stays in reach while somebody moves between apps. Its buttons are
         not drag regions -- only an element carrying the attribute itself is
         one, and the pill and its children do not. The player for episodes,
         recordings and films stands beside it for the same reason. A phone's
         are at the foot of its screen (`PhoneStrip`). -->
    {#if !phone.on}
      <SessionPill />
      <PlayerBar />
      <ListenPlayer />
    {/if}
    <!-- The counts take what the column has left and keep to its right end,
         beside the window's own buttons. -->
    <GlanceStrip />
    <UpdatePill />
    {#if !phone.on}
      <ActivityBell />
      <HelpButton />
    {/if}
    <WindowControls />
  </div>
</header>
<!-- Under the bar and over the page, which it moves down: what was pressed is
     up here, and the page may be scrolled anywhere. -->
{#if here?.problem}
  <p class="problem" role="alert">{here.problem}</p>
{/if}

<style>
  .strip {
    display: grid;
    /* The middle column is the bar's, capped so it reads as a field rather
       than a ruler across a wide window; the two either side share what is
       left equally, so the bar stays centred on the window. Neither gives up
       more than its contents, though: in a narrow window the bar shrinks, or
       sits a little off centre, rather than sliding under the window's own
       buttons. */
    grid-template-columns:
      var(--appbar-w) minmax(max-content, 1fr) minmax(220px, 480px)
      minmax(max-content, 1fr);
    align-items: center;
    height: var(--topbar-h);
    flex: none;
    background: var(--chrome);
    border-bottom: var(--shell-rule);
  }

  .problem {
    flex: none;
    margin: 0;
    padding: var(--sp-2) calc(var(--safe-right) + var(--sp-4)) var(--sp-2)
      calc(var(--safe-left) + var(--sp-4));
    border-bottom: var(--shell-rule);
    background: color-mix(in oklab, var(--danger) 10%, var(--chrome));
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }

  .lead {
    display: grid;
    place-items: center;
    height: 100%;
  }

  .side,
  .end {
    display: flex;
    align-items: center;
    height: 100%;
    min-width: 0;
  }
  .side {
    gap: var(--sp-2);
    padding-left: var(--sp-2);
  }
  .end {
    justify-content: flex-end;
    padding-right: var(--sp-2);
  }

  .middle {
    min-width: 0;
    padding: 0 var(--sp-3);
  }

  .fold {
    display: grid;
    place-items: center;
    width: 30px;
    height: 28px;
    border-radius: var(--radius-sm);
    color: var(--fg-subtle);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .fold:hover {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .fold.folded {
    color: var(--fg-faint);
  }

  /* A phone: the button that opens the sidebar's drawer, what the open app
     puts here (`TopBarApp`), and whatever is playing -- all under the
     status bar. No logo -- the
     app's name is on the screen it was opened from -- and no window to drag
     or close. */
  :global([data-phone]) .strip {
    display: flex;
    height: calc(var(--topbar-h) + var(--safe-top));
    padding: var(--safe-top) calc(var(--safe-right) + var(--sp-1)) 0
      calc(var(--safe-left) + var(--sp-1));
  }
  :global([data-phone]) .lead {
    display: none;
  }
  :global([data-phone]) .side {
    flex: none;
    padding-left: 0;
  }
  /* Nothing to open and nothing to go back to: the title starts where an
     app's own text does. */
  :global([data-phone]) .side.bare {
    width: var(--sp-2);
  }
  :global([data-phone]) .fold {
    width: 40px;
    height: 40px;
    color: var(--fg-muted);
  }
  :global([data-phone]) .end {
    order: 1;
    flex: none;
    padding-right: 0;
  }
  :global([data-phone]) .middle {
    order: 2;
    flex: none;
    padding: 0;
  }
  /* The field is out -- typed in, or holding a search the list is narrowed
     by -- and has the strip, beside the drawer's button. While it is typed
     in, what is playing steps aside too. */
  :global([data-phone]) .strip:not(.search-folded) .middle {
    flex: 1;
    order: 0;
    padding: 0 var(--sp-1);
  }
  :global([data-phone]) .strip.searching .end {
    display: none;
  }
</style>

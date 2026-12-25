<script lang="ts">
  // The apps, and the two buttons that are not apps, as a bar down the left
  // edge of the window.
  //
  // They were a segmented control at the top of the sidebar, which was the
  // right shape for two of them and the wrong one for four, let alone for
  // what there are now: the labels stopped fitting on a row, so it wrapped --
  // and a wrapped segmented control reads as a set of filters over what is
  // below it rather than as the thing that decides what the whole window is.
  //
  // A bar says it better. Each app is a target you can hit without aiming,
  // with its name under its mark rather than beside it, and it sits outside
  // the sidebar because it is not part of any one app's navigation: the
  // panel to the right of it changes completely when one of these is
  // pressed, and the bar does not.

  import { app, type Section } from '../../lib/state.svelte'
  import { api } from '../../lib/api'
  import { canOpenWindows } from '../../lib/shell/appwindow'
  import { APPS as APP_REGISTRY, BAR_ORDER, DAILY_APPS } from '../../lib/apps'
  import { assistant } from '../../lib/assistant/assistant.svelte'
  import { jobs } from '../../lib/assistant/jobs.svelte'
  import { mail } from '../../lib/mail/mail.svelte'
  import { proposals } from '../../lib/assistant/proposals.svelte'
  import { meetings } from '../../lib/meetings/meetings.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { panels } from '../../lib/ui/panels.svelte'
  import { tray, type TrayEntry } from '../../lib/shell/tray.svelte'
  import { views, type ViewKey } from '../../lib/views.svelte'
  import type { Group } from '../../lib/shell/shortcuts.svelte'
  import Symbol from '../ui/Symbol.svelte'
  import RecordingPill from '../meetings/RecordingPill.svelte'
  import type { IconName } from '../../lib/icons'
  import type { SymbolName } from '../../lib/symbols'

  interface AppEntry {
    id: Section
    /**
     * What the tab says, and -- the same word, deliberately -- the heading
     * this app's quick actions are filed under in the action table.
     *
     * Typed as a `Group` so the two cannot come apart. There used to be a
     * separate `source` field holding the same name in lower case, and two
     * spellings of one name is how the right-click menu below would quietly
     * come back empty after the table was renamed.
     */
    label: Group
    icon: IconName
    symbol: SymbolName
  }

  /** `apps.ts`'s registry entry, narrowed to what a bar button draws. */
  function entryOf(id: Section): AppEntry {
    const a = APP_REGISTRY[id]
    return { id, label: a.label, icon: a.icon, symbol: a.symbol }
  }

  // Each tab is hidden on a backend that cannot carry it, so a vault never
  // offers an app that cannot work.
  //
  // Two groups with a little room between them: the five somebody is in and
  // out of all day, in the order a phone's bar has them, then the ones gone
  // to on purpose. A column of thirteen equal marks has to be read; five and
  // eight can be aimed at.
  //
  // The list is `apps.ts`'s `BAR_ORDER`, since Ctrl/Cmd 1 to 9 count along it
  // too. The Assistant is not in it and sits apart, below: see `ASSISTANT`.
  const shown = $derived(BAR_ORDER.map(entryOf).filter((a) => app.canShow(a.id)))
  const isDaily = (id: Section) => (DAILY_APPS as readonly Section[]).includes(id)
  /** Where the second group starts, when there is one before it. */
  const restFrom = $derived(shown.findIndex((a) => !isDaily(a.id)))

  /**
   * The assistant, which is an app and is not one of the list.
   *
   * Every app above keeps its own records; this one works on all of theirs.
   * Filed among them it read as a sixth place to keep things, so it sits
   * apart at the foot of the bar, above the vault's own controls.
   */
  const ASSISTANT: AppEntry = entryOf('assistant')

  /**
   * What has not been looked at: runs, background jobs, and proposals waiting
   * for an answer. Three counts because three stores keep them, one badge
   * because nobody arriving at this button needs to know which kind it is
   * before opening it.
   */
  const unseen = $derived(assistant.unseen + jobs.unseen + proposals.unseen)

  /** Mail waiting to go that the server would not take: the one thing in
   *  Mail worth a mark on the bar, so it is seen without opening the app. */
  const mailStuck = $derived(mail.outbox.length)

  /**
   * A tray entry as a menu row.
   *
   * The two menus are the same shape by luck rather than by design -- one is
   * drawn by the platform and one by us -- but the mapping is three lines,
   * and the alternative is a second list of an app's quick actions written
   * beside the first.
   */
  function toItem(entry: TrayEntry): MenuItem {
    if ('separator' in entry) return SEP
    if ('items' in entry) {
      return {
        label: entry.label,
        disabled: entry.enabled === false,
        items: entry.items.map(toItem),
      }
    }
    return {
      label: entry.label,
      disabled: entry.enabled === false,
      checked: entry.checked,
      run: entry.run,
    }
  }

  /** Go there, and whatever that app can start from a standing stop. */
  function appMenu(entry: AppEntry): MenuItem[] {
    return tidyMenu([
      {
        label: `Open ${entry.label}`,
        icon: entry.icon,
        // Not disabled while Settings covers it, for the same reason the
        // button itself does not read as current then: `app.section` names
        // this app but it is not what is on screen, so "Open" is still a
        // real action -- it is what leaves Settings and shows it.
        disabled: app.section === entry.id && panels.settings === null,
        run: () => app.setSection(entry.id),
      },
      // The app alone, beside this window -- see `appwindow.ts`. This window
      // goes on offering it too, on a server's vault as on one in this process.
      canOpenWindows && {
        label: 'Open in a new window',
        icon: 'restore',
        run: () => void api.openAppWindow(entry.id).catch(() => {}),
      },
      SEP,
      ...tray.entriesFor(entry.label).map(toItem),
    ])
  }

  /** Fetch what a button shows as the pointer or the focus reaches it, so
   *  the press that usually follows has nothing to wait for. */
  function warm(key: ViewKey) {
    void views.ensure(key)
  }

  // In a window too short for every app the list scrolls, and a key can open
  // one that is out of sight.
  let list = $state<HTMLElement>()
  $effect(() => {
    void app.section
    list?.querySelector('[aria-current]')?.scrollIntoView({ block: 'nearest' })
  })
</script>

<!-- No cap at the top any more: the window controls sit over the strip
     across the top of the window instead -- see `TopBar.svelte`. -->
<div class="bar" style:--rows={shown.length + (app.canShow(ASSISTANT.id) ? 3 : 2)}>
  <!-- The recording pill: present in every app, because a call being
       recorded is a fact about the vault rather than about whichever app
       is open, the same reason `Notices` sits above every pane rather than
       inside one of them. -->
  {#if meetings.supported && (app.canShow('notes') || meetings.capture)}
    <RecordingPill />
  {/if}

  <!-- A bar with one app on it is a decoration: a backend that stores
       journals and nothing else leaves nothing to switch between. The two
       buttons at the foot are there either way. -->
  {#if shown.length > 1}
    <nav aria-label="Apps" bind:this={list}>
      {#each shown as a, i (a.id)}
        {#if i === restFrom && i > 0}<span class="between" aria-hidden="true"></span>{/if}
        <!-- Not current while Settings is showing: Settings stands in this
             app's place rather than over it, so the app underneath reading
             as "current" at the same time as the Settings button would be
             two buttons both claiming to be where you are. -->
        {@const on = app.section === a.id && panels.settings === null}
        <button
          class="barbtn"
          class:on
          style:--app="var(--app-{a.id})"
          aria-current={on ? 'page' : undefined}
          data-shortcut="go:{a.id}"
          onclick={() => app.setSection(a.id)}
          onpointerenter={() => warm(a.id)}
          onfocus={() => warm(a.id)}
          oncontextmenu={(e) => menu.show(e, appMenu(a))}
        >
          <span class="glyph app">
            <Symbol name={a.symbol} size={22} />
            {#if a.id === 'mail' && mailStuck > 0}
              <span class="warn-dot" role="img" aria-label="Mail waiting in Outbox"></span>
            {/if}
          </span>
          <span class="barlabel">{a.label}</span>
        </button>
      {/each}
    </nav>
  {/if}

  <!-- Settings and the lock live down here rather than under the sidebar's
       nav, because neither belongs to whichever app is open: they are the
       vault's, and so is the bar.

       The assistant's app heads the foot, ruled off from the apps above it
       for the reason given on `ASSISTANT`. Ask, at the end of the field in
       the top bar -- see `CommandBar.svelte` -- is the other way in, and a
       different thing: that one opens a chat about what is on screen, this
       one is the assistant's own page of conversations, memory and
       routines. -->
  <div class="foot">
    {#if app.canShow(ASSISTANT.id)}
      {@const on = app.section === ASSISTANT.id && panels.settings === null}
      <button
        class="barbtn"
        class:on
        style:--app="var(--app-{ASSISTANT.id})"
        aria-current={on ? 'page' : undefined}
        data-shortcut="go:{ASSISTANT.id}"
        title={unseen > 0 ? `${unseen} new from Jatayu` : undefined}
        onclick={() => app.setSection(ASSISTANT.id)}
        onpointerenter={() => warm(ASSISTANT.id)}
        onfocus={() => warm(ASSISTANT.id)}
        oncontextmenu={(e) => menu.show(e, appMenu(ASSISTANT))}
      >
        <span class="glyph app">
          <Symbol name={ASSISTANT.symbol} size={22} />
          <!-- How anybody finds out the assistant did something while they
               were away. A dot, with the number in its tooltip: work done
               overnight is a queue, not an alarm, and a count in the accent
               was the loudest thing in every window. -->
          {#if unseen > 0}
            <span class="new-dot" role="img" aria-label="{unseen} new"></span>
          {/if}
        </span>
        <span class="barlabel">{ASSISTANT.label}</span>
      </button>
    {/if}
    <button
      class="barbtn"
      class:on={panels.settings !== null}
      onclick={() => panels.openSettings()}
      onpointerenter={() => warm('settings')}
      onfocus={() => warm('settings')}
      data-shortcut="app:settings"
    >
      <span><Symbol name="settings" size={20} /></span>
      <span class="barlabel">Settings</span>
    </button>
    <button
      class="barbtn"
      onclick={() => app.lockNow()}
      data-shortcut="vault:lock-all"
      title="Lock the vault everywhere"
    >
      <span><Symbol name="lock" size={20} /></span>
      <span class="barlabel">Lock</span>
    </button>
  </div>
</div>

<style>
  .bar {
    /* As tall as the row by a stated height, not stretched: see
       `.shell-stage` in app.css. */
    height: 100%;
    width: var(--appbar-w);
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    /* The first app sits a little way under the strip above, rather than
       flush against its rule. */
    padding-top: var(--sp-2);
    background: var(--chrome);
    border-right: var(--shell-rule);
  }

  .glyph {
    position: relative;
    display: grid;
    place-items: center;
  }

  /* The eagle's own gold, on the eagle. */
  .new-dot {
    position: absolute;
    top: -2px;
    right: -5px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--wing-gold);
    box-shadow: 0 0 0 2px var(--chrome);
  }

  .warn-dot {
    position: absolute;
    top: -3px;
    right: -5px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--danger);
    border: 2px solid var(--chrome);
  }

  /* Every row the same height, and that height what the window has room for:
     generous on a tall screen, and on a small laptop still all of them, whole.
     Only a window shorter than that scrolls, under a fade so the cut never
     lands in the middle of a mark. Settings and Lock never scroll away --
     pushed off the end, reaching one with Tab moved the whole window up. */
  .bar {
    --row: clamp(
      42px,
      calc((100vh - var(--topbar-h) - var(--shell-gap) - 42px) / var(--rows) - 1px),
      56px
    );
  }
  .barbtn {
    flex: none;
    height: var(--row);
    padding: 0;
    gap: clamp(1px, calc((var(--row) - 42px) / 2), 3px);
  }
  nav {
    flex: 0 1 auto;
    min-height: 0;
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1px;
    padding-bottom: 10px;
    overflow-y: auto;
    scrollbar-width: none;
    mask-image: linear-gradient(to bottom, #000 calc(100% - 12px), transparent);
  }
  .between {
    flex: none;
    width: 20px;
    height: 1px;
    margin: 7px 0;
    background: var(--border-strong);
  }

  /* Pushed to the bottom: the space between says these are not apps. */
  .foot {
    flex: none;
    margin-top: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1px;
    padding: 0 0 var(--sp-2);
    width: 100%;
  }

  /* Every app's icon is in the app's own colour, always -- `--app-<id>` in
     `theme.css` -- so the bar is read by colour before it is read at all.
     The open one sits on the same quiet fill as whatever is open anywhere
     else, its label at full strength: a tint of its own hue made seventeen
     different kinds of "you are here". Settings and Lock are the vault's,
     not apps, and stay grey. */
  .glyph.app {
    color: var(--app);
  }
  .barbtn.on {
    background: var(--bg-active);
    color: var(--fg);
  }
</style>

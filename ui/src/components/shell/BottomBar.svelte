<script lang="ts">
  // The app bar, on a phone: along the bottom, where a thumb reaches, with
  // the four apps the person chose (`phonebar.svelte.ts`) and "More" for the
  // rest. "More" opens Activity and every app as a grid, with the vault's own
  // two -- Settings and Lock -- under it, and is where the bar is chosen: "Edit bar",
  // then tap apps on and off it and drag the bar's own into order. The tab you
  // are on, pressed again, goes back a page or to the top. The desktop's `AppBar` is the same list
  // standing up the window's left edge; this is drawn instead of it.

  import { app, type Section } from '../../lib/state.svelte'
  import { APPS, APP_ORDER } from '../../lib/apps'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { activity } from '../../lib/activity/activity.svelte'
  import { help } from '../../lib/help/help.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { phoneBar, BAR_SIZE } from '../../lib/phone/phonebar.svelte'
  import { back, closesOnBack } from '../../lib/phone/phone.svelte'
  import { dragToClose } from '../../lib/ui/drag-close'
  import { trapFocus } from '../../lib/ui/focus'
  import { reorder } from '../../lib/ui/reorder'
  import { scrollToTop } from '../../lib/ui/scroll-top'
  import Icon from '../ui/Icon.svelte'
  import Symbol from '../ui/Symbol.svelte'

  let more = $state(false)
  let editing = $state(false)
  let scrim = $state<HTMLElement | null>(null)
  closesOnBack(
    () => more,
    () => close(),
  )

  const bar = $derived(phoneBar.apps.filter((s) => app.canShow(s)))
  const all = $derived(APP_ORDER.filter((s) => app.canShow(s)))
  /** Where you are is under "More" when it is not one of the four, or is
   *  Settings or Activity. */
  const elsewhere = $derived(panels.settings !== null || !bar.includes(app.section))

  function close() {
    more = false
    editing = false
  }

  function open(section: Section) {
    close()
    // The assistant opened over this app ("Ask" on what is playing, the
    // round button) leaves the bar showing, and the app's own tab is the way
    // back to it -- an iPhone has no back button. Another app's tab puts the
    // assistant away by changing app (`App.svelte`); this one changes
    // nothing, so it says so itself. Not in the Assistant app, where the
    // conversation is the page and nothing is over it.
    if (section === app.section && section !== 'assistant' && agent.open) {
      void agent.toggle()
    }
    app.setSection(section)
  }

  /** A tab on the bar. The one that is open already has something to do too:
   *  what was opened from it is put away, one press at a time, and then the
   *  page goes back to its top. */
  function tab(section: Section) {
    if (editing) return pick(section)
    const here = section === app.section && panels.settings === null && !agent.open
    if (!here || more) return open(section)
    if (back.depth > 0) history.back()
    else scrollToTop()
  }

  function pick(section: Section) {
    if (editing) phoneBar.toggle(section, (s) => app.canShow(s))
    else open(section)
  }
</script>

<!-- A keyboard on a phone is rare, but an external one is not unheard of, and
     a dialog that cannot be left with Escape is a trap. -->
<svelte:window
  onkeydown={(e: KeyboardEvent) => {
    if (e.key === 'Escape' && more) close()
  }}
/>

<div class="barfade" aria-hidden="true"></div>
<nav
  class="bottombar floatbar"
  class:editing
  data-bottom-bar
  aria-label="Apps"
  use:reorder={{
    axis: 'x',
    disabled: !editing,
    move: (id, before) => phoneBar.move(id as Section, before as Section | null),
  }}
>
  {#each bar as id (id)}
    {@const on = app.section === id && panels.settings === null && !more}
    <button
      class="tab"
      class:on
      style:--app="var(--app-{id})"
      aria-current={on ? 'page' : undefined}
      title={APPS[id].label}
      data-order={id}
      data-grip={editing ? '' : undefined}
      onclick={() => tab(id)}
    >
      <span class="glyph">
        <Symbol name={APPS[id].symbol} size={24} />
      </span>
      <span class="label">{APPS[id].label}</span>
    </button>
  {/each}
  <button
    class="tab more"
    class:on={more || elsewhere}
    aria-expanded={more}
    aria-haspopup="dialog"
    title="More apps"
    onclick={() => (more ? close() : (more = true))}
  >
    <span class="glyph">
      <Icon name="grid" size={22} weight={1.7} />
      {#if activity.fresh}
        <span class="dot" role="img" aria-label="Something new in Activity"></span>
      {/if}
    </span>
    <span class="label">More</span>
  </button>
</nav>

{#if more}
  <!-- Over everything but the bar's own row, so "More" closes it again. -->
  <div bind:this={scrim} class="scrim" aria-hidden="true" onclick={close}></div>
  <div
    class="moresheet sheet"
    role="dialog"
    aria-modal="true"
    aria-label="All apps"
    use:trapFocus
    use:dragToClose={{ close, behind: () => scrim }}
  >
    <div class="grabber" aria-hidden="true"></div>
    <div class="head">
      <h2>{editing ? `Up to ${BAR_SIZE} on the bar` : 'Apps'}</h2>
      <button class="btn btn-sm" onclick={() => (editing = !editing)}>
        {editing ? 'Done' : 'Edit bar'}
      </button>
    </div>
    {#if editing}
      <p class="how">
        Tap an app to put it on the bar or take it off. Drag the bar’s own to change their order.
      </p>
    {/if}
    {#if !editing}
      <button
        class="row activity"
        aria-current={panels.settings === 'activity' ? 'page' : undefined}
        onclick={() => {
          close()
          panels.openSettings('activity')
        }}
      >
        <Icon name="bell" size={20} />
        <span>Activity</span>
        {#if activity.waiting > 0}
          <span class="badge" aria-label="{activity.waiting} waiting for you">
            {activity.waiting > 9 ? '9+' : activity.waiting}
          </span>
        {/if}
      </button>
    {/if}
    <div class="grid">
      {#each all as id (id)}
        {@const on = !editing && app.section === id && panels.settings === null}
        {@const pinned = phoneBar.has(id)}
        <button
          class="app"
          class:on
          class:pinned={editing && pinned}
          style:--app="var(--app-{id})"
          aria-pressed={editing ? pinned : undefined}
          aria-current={on ? 'page' : undefined}
          disabled={editing && !pinned && bar.length >= BAR_SIZE}
          onclick={() => pick(id)}
        >
          <span class="glyph">
            <Symbol name={APPS[id].symbol} size={28} />
            {#if editing && pinned}
              <span class="tick"><Icon name="tick" size={12} weight={2.4} /></span>
            {/if}
          </span>
          <span class="label">{APPS[id].label}</span>
        </button>
      {/each}
    </div>
    {#if !editing}
      <div class="vault">
        <button
          class="row"
          onclick={() => {
            close()
            panels.openSettings()
          }}
        >
          <Symbol name="settings" size={20} />
          <span>Settings</span>
        </button>
        <button
          class="row"
          onclick={() => {
            close()
            help.show()
          }}
        >
          <Icon name="help" size={20} />
          <span>Help</span>
        </button>
        <button
          class="row"
          onclick={() => {
            close()
            void app.lockNow()
          }}
        >
          <Symbol name="lock" size={20} />
          <span>Lock</span>
        </button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .bottombar {
    display: flex;
    gap: 0;
    padding: 4px;
  }

  .tab {
    flex: 1;
    min-width: 0;
    display: grid;
    justify-items: center;
    gap: 3px;
    align-content: center;
    padding: 0;
    border-radius: var(--radius-pill);
    color: var(--fg-muted);
    transition:
      background var(--fast) var(--ease),
      color var(--fast) var(--ease);
  }
  .tab .glyph {
    position: relative;
    display: grid;
    place-items: center;
    height: 24px;
    color: var(--app, currentColor);
  }
  .tab.more .glyph {
    color: inherit;
  }
  .tab.on {
    background: var(--bg-active);
    color: var(--fg);
  }
  .tab:active,
  .app:active,
  .row:active {
    background: var(--bg-active);
  }
  .label {
    max-width: 100%;
    overflow: hidden;
    font-size: var(--text-2xs);
    font-weight: 500;
    line-height: 1.1;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .dot {
    position: absolute;
    top: -2px;
    right: -5px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
  }
  .badge {
    display: grid;
    place-items: center;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--fg-on-accent);
    font-size: var(--text-2xs);
    font-weight: 600;
    line-height: 1;
  }

  /* A sheet up from the bar rather than the centred one `.sheet` is
     elsewhere: the bar stays where it is, under the thumb that opened it.
     Both classes, to come before the phone's own rule for every sheet. */
  .moresheet.sheet {
    top: auto;
    bottom: calc(var(--bottombar-h) + var(--safe-bottom));
    left: 0;
    right: 0;
    translate: none;
    width: auto;
    max-height: calc(100dvh - var(--bottombar-h) - var(--safe-bottom) - var(--safe-top) - 24px);
    overflow-y: auto;
    padding: var(--sp-2) max(var(--sp-4), var(--safe-left)) var(--sp-3)
      max(var(--sp-4), var(--safe-right));
    border-radius: var(--radius-lg) var(--radius-lg) 0 0;
    border-bottom: none;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: var(--sp-3);
  }
  .how {
    margin: 0 0 var(--sp-3);
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
  /* Over the dimming while it is being put in order. */
  .bottombar.editing {
    z-index: 68;
  }
  .head h2 {
    font-size: var(--text-md);
    font-weight: 600;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: var(--sp-1);
  }
  .app {
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: 12px 2px 10px;
    border-radius: var(--radius-lg);
    color: var(--fg-muted);
  }
  .app .glyph {
    position: relative;
    display: grid;
    place-items: center;
    height: 28px;
    color: var(--app);
  }
  .app.on,
  .app.pinned {
    background: var(--bg-active);
    color: var(--fg);
  }
  .app[disabled] {
    opacity: 0.45;
  }
  .app .label {
    font-size: var(--text-xs);
  }
  .tick {
    position: absolute;
    right: -8px;
    bottom: -4px;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--fg-on-accent);
  }

  .vault {
    display: flex;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
    padding-top: var(--sp-3);
    border-top: 1px solid var(--border);
  }
  .row.activity {
    width: 100%;
    justify-content: flex-start;
    padding: 0 var(--sp-3);
    margin-bottom: var(--sp-3);
  }
  .row.activity .badge {
    margin-left: auto;
  }
  .row {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-2);
    min-height: 44px;
    border-radius: var(--radius);
    background: var(--bg-hover);
    color: var(--fg);
    font-weight: 500;
  }
</style>

<script lang="ts">
  // The one place to act on what is open: see `lib/ui/action-pane.ts`. At the
  // foot of the screen on a phone, straight above the item beside a pointer;
  // the same icons in the same order in both.

  import { untrack } from 'svelte'
  import { actionPanes } from '../../lib/ui/action-pane.svelte'
  import { TIGHT, fitPane, paneMenu, type ActionPaneSpec } from '../../lib/ui/action-pane'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { app } from '../../lib/state.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { offer } from '../../lib/ui/offers'
  import { phone } from '../../lib/phone/phone.svelte'
  import { shortcutOf, type TopBarAction } from '../../lib/ui/topbar'
  import Icon from './Icon.svelte'

  let { spec, label }: { spec: ActionPaneSpec; label: string } = $props()

  let width = $state(untrack(() => (phone.on ? window.innerWidth - 16 : 600)))
  const fitted = $derived(fitPane(spec, width))

  /** A phone's assistant is over the item, which is not what is to be acted
   *  on then: the apps' bar is out instead, as it is the way back. */
  const covered = $derived(phone.on && agent.open && app.section !== 'assistant')
  $effect(() => {
    if (!covered) return actionPanes.out()
  })

  // For the keys that press them, the ones behind the ⋯ included.
  $effect(() => offer(() => [spec.main, spec.listen, spec.voice, ...spec.actions]))

  function raise(e: MouseEvent, items: () => MenuItem[]) {
    if (menu.at) return menu.close()
    menu.show(e, tidyMenu(items()))
  }
  function press(e: MouseEvent, action: TopBarAction) {
    if (action.menu) raise(e, action.menu)
    else void action.run?.(e)
  }
</script>

{#snippet slot(action: TopBarAction, kind: string)}
  <button
    class="slot {kind}"
    class:on={action.on}
    class:busy={action.busy}
    class:danger={action.danger}
    data-action={action.id}
    data-shortcut={shortcutOf(action, app.section)}
    disabled={action.disabled}
    aria-label={action.label}
    aria-pressed={action.on}
    aria-haspopup={action.menu ? 'menu' : undefined}
    onclick={(e) => press(e, action)}
  >
    <Icon name={action.icon ?? 'more'} size={20} filled={action.on && action.icon === 'star'} />
  </button>
{/snippet}

{#if !covered}
  {#if phone.on}<div class="barfade" aria-hidden="true"></div>{/if}
  <div
    class="frame"
    class:floatbar={phone.on}
    class:foot={phone.on}
    data-bottom-bar={phone.on ? '' : undefined}
  >
    <div
      class="pane"
      class:tight={width < TIGHT}
      role="toolbar"
      aria-label={label}
      bind:clientWidth={width}
    >
      {#if spec.back}
        <button
          class="slot back"
          aria-label={spec.back.label}
          data-shortcut={spec.back.shortcut ?? `${app.section}:back`}
          onclick={() => void spec.back?.run()}
        >
          <Icon name="chevron" size={18} />
        </button>
      {/if}
      {#if spec.selected !== undefined && !phone.on}
        <span class="count" role="status">{spec.selected.toLocaleString()} selected</span>
      {/if}
      {@render slot(
        spec.listen ?? {
          id: 'listen',
          label: 'Nothing to listen to',
          icon: 'play',
          disabled: true,
        },
        '',
      )}
      <span class="main" class:none={!spec.main}>
        {@render slot(
          spec.main ?? { id: 'main', label: 'Nothing to do first', icon: 'tick', disabled: true },
          'primary',
        )}
        {#if spec.variants}
          <button
            class="variants"
            aria-haspopup="menu"
            aria-label="Other ways to {(spec.main?.label ?? 'do it').toLowerCase()}"
            onclick={(e) => raise(e, spec.variants!)}
          >
            <Icon name="chevron" size={12} />
          </button>
        {/if}
      </span>
      {@render slot(
        spec.voice ?? { id: 'voice', label: 'Nothing to say here', icon: 'mic', disabled: true },
        '',
      )}
      <!-- What answers it, then what puts it somewhere. -->
      <span class="split"></span>
      {#each fitted.shown as action (action.id)}
        {@render slot(action, '')}
      {/each}
      <span class="gap"></span>
      {@render slot(
        {
          id: 'more',
          label: 'More',
          icon: 'more',
          menu: () => paneMenu(spec, fitted.rest, app.section),
        },
        '',
      )}
    </div>
  </div>
{/if}

<style>
  .frame {
    flex: none;
    display: grid;
    align-items: center;
    height: var(--header-h);
    padding: 0 var(--sp-3);
    border-bottom: 1px solid var(--border);
    background: var(--pane, var(--bg-raised));
  }
  /* A phone's floats in the place of the app selector, the same size and
     shape, with the assistant's button at its side: `.floatbar`, app.css. */
  .frame.foot {
    padding: 0 4px;
    border: 0;
  }
  .tight .slot {
    margin: 0;
  }
  .pane {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .split {
    flex: none;
    width: var(--sp-3);
  }
  .tight .split {
    width: 0;
  }
  .gap {
    flex: 1;
  }
  .slot {
    flex: none;
    display: grid;
    place-items: center;
    width: var(--ctl-lg);
    height: var(--ctl-lg);
    margin: 0 1px;
    border-radius: 50%;
    color: var(--fg-muted);
    transition: background var(--fast) var(--ease);
  }
  .slot:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .slot:disabled {
    opacity: 0.3;
  }
  .slot.on {
    background: var(--bg-active);
    color: var(--fg);
  }
  .slot.back {
    transform: rotate(180deg);
  }
  .slot.busy :global(svg) {
    animation: ky-spin 0.9s linear infinite;
  }
  .main {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    /* As wide with one way to do it as with several, so what follows is in
       the same place in every app. Neutral beside a list, whose own button
       for something new is the pane's one filled one; filled on a phone,
       where the page is all there is. */
    width: 56px;
    height: var(--ctl-lg);
    margin: 0 var(--sp-1);
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--fg);
  }
  .main :global(.slot.primary),
  .main :global(.slot.primary:hover:not(:disabled)) {
    margin: 0;
    background: none;
    color: inherit;
  }
  .foot .main {
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  /* Nothing for it to do here: as quiet as the other buttons that wait. */
  .main.none {
    background: none;
    color: var(--fg-muted);
  }
  .count {
    padding: 0 var(--sp-2);
    font-size: var(--text-sm);
    font-weight: 500;
    white-space: nowrap;
    color: var(--fg-muted);
  }
  .variants {
    display: grid;
    place-items: center;
    width: 24px;
    height: 100%;
    margin-left: -4px;
    padding-right: 4px;
    color: inherit;
  }
  .variants :global(svg) {
    transform: rotate(90deg);
  }
</style>

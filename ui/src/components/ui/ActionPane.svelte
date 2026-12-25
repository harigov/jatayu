<script lang="ts">
  // The one place to act on what is open: see `lib/ui/action-pane.ts`. At the
  // foot of the screen on a phone, straight above the item beside a pointer;
  // the same buttons in the same order in both, the main one with its word.

  import { untrack } from 'svelte'
  import { actionPanes } from '../../lib/ui/action-pane.svelte'
  import { TIGHT, fitPane, paneMenu, type ActionPaneSpec } from '../../lib/ui/action-pane'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { app } from '../../lib/state.svelte'
  import { menu } from '../../lib/ui/menu.svelte'
  import { SEP, tidyMenu, type MenuItem } from '../../lib/ui/menu'
  import { offer } from '../../lib/ui/offers'
  import { phone } from '../../lib/phone/phone.svelte'
  import { shortcutOf, wordOf, type TopBarAction } from '../../lib/ui/topbar'
  import Icon from './Icon.svelte'

  let { spec, label }: { spec: ActionPaneSpec; label: string } = $props()

  let width = $state(untrack(() => (phone.on ? window.innerWidth - 16 : 600)))
  const fitted = $derived(fitPane(spec, width, !phone.on))
  /** Room for the word: a side panel dragged to its narrowest has none. */
  const word = $derived(spec.main && width >= 250 ? wordOf(spec.main) : null)

  /** A phone's assistant is over the item, which is not what is to be acted
   *  on then: the apps' bar is out instead, as it is the way back. */
  const covered = $derived(phone.on && agent.open && app.section !== 'assistant')
  $effect(() => {
    if (!covered) return actionPanes.out()
  })

  // For the keys that press them, the ones behind the ⋯ included.
  $effect(() => offer(() => [spec.main, spec.listen, spec.voice, ...spec.actions]))

  /** What the ⋯ holds. A phone's assistant button is away while this bar is
   *  out, so asking about what is open is here. */
  function more(): MenuItem[] {
    const items = paneMenu(spec, fitted.rest, app.section)
    if (!phone.on || !agent.supported || app.section === 'assistant') return items
    return [
      ...items,
      SEP,
      {
        label: `Ask ${agent.displayName} about this`,
        icon: 'sparkle',
        run: () => void agent.toggle(),
      },
    ]
  }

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
    <Icon name={action.icon ?? 'more'} size={18} filled={action.on && action.icon === 'star'} />
    {#if kind === 'primary' && word}<span class="word">{word}</span>{/if}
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
      {#if spec.title && !phone.on}
        <div class="names">
          <h2 class="pane-title">{spec.title}</h2>
          {#if spec.detail}<div class="pane-sub">{spec.detail}</div>{/if}
        </div>
      {/if}
      {#if !spec.title && spec.selected === undefined && !spec.main && !phone.on}
        <!-- Nothing to say and nothing to do first: the rest still stands at
             the right. -->
        <span class="names"></span>
      {/if}
      {#if spec.selected !== undefined && !phone.on}
        <span class="count" role="status">{spec.selected.toLocaleString()} selected</span>
      {/if}
      {#if spec.listen}{@render slot(spec.listen, '')}{/if}
      {#if spec.main}
        <span class="main" class:worded={!!word} class:plain={spec.plain}>
          {@render slot(spec.main, 'primary')}
          {#if spec.variants}
            <button
              class="variants"
              aria-haspopup="menu"
              aria-label="Other ways to {spec.main.label.toLowerCase()}"
              onclick={(e) => raise(e, spec.variants!)}
            >
              <Icon name="chevron" size={12} />
            </button>
          {/if}
        </span>
      {/if}
      {#if spec.voice}{@render slot(spec.voice, '')}{/if}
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
          menu: more,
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
    padding: 0 var(--page-end, var(--page-pad)) 0 var(--page-pad);
  }
  /* A phone's floats in the place of the app selector, the same height and
     shape, the whole width of the screen: `.floatbar`, app.css. */
  .frame.foot {
    padding: 0 4px;
    border: 0;
  }
  .tight .slot {
    margin: 0;
  }
  .foot .slot {
    width: 40px;
    height: 40px;
  }
  .pane {
    display: flex;
    align-items: center;
    min-width: 0;
    /* A round button's mark stands on the margin, not its edge. */
    margin-inline: calc(-1 * var(--sp-2));
  }
  .foot .pane {
    margin-inline: 0;
  }
  .names {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    justify-content: center;
    min-width: 0;
    padding: 0 var(--sp-2);
  }
  .names .pane-title {
    margin: 0;
  }
  /* With a name on the row, what can be done stands at its other end, as in
     every list's title row. */
  .names ~ .split,
  .names ~ .gap {
    display: none;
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
    width: var(--ctl);
    height: var(--ctl);
    margin: 0 2px;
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
    /* Neutral beside a list, whose own button for something new is the pane's
       one filled one; filled on a phone, where the page is all there is. */
    min-width: 56px;
    height: var(--ctl);
    margin: 0 var(--sp-1) 0 var(--sp-2);
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--fg);
  }
  .main :global(.slot.primary),
  .main :global(.slot.primary:hover:not(:disabled)) {
    margin: 0;
    height: 100%;
    background: none;
    color: inherit;
  }
  .main.worded :global(.slot.primary) {
    display: flex;
    align-items: center;
    gap: 6px;
    width: auto;
    padding: 0 14px 0 12px;
    border-radius: inherit;
    font-size: var(--text-sm);
    font-weight: 500;
  }
  .main.worded:has(.variants) :global(.slot.primary) {
    padding-right: 10px;
  }
  .word {
    white-space: nowrap;
  }
  .foot .main {
    height: 40px;
    margin-left: var(--sp-1);
    background: var(--accent);
    color: var(--fg-on-accent);
  }
  .foot .main.plain {
    background: var(--bg-active);
    color: var(--fg);
  }
  .main :global(.slot.on svg) {
    color: var(--star);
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

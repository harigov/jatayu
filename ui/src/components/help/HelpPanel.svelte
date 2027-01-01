<script lang="ts">
  // Help: a panel at the window's right, over the page and not in its way, so
  // what it describes can be done while it is read. On a phone, a sheet.
  //
  // It opens on the page for what is on screen and follows it (`help.svelte.ts`).

  import { onMount, tick } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { sayNotSent } from '../../lib/goals/plan-actions'
  import { help } from '../../lib/help/help.svelte'
  import { onScreenNow } from '../../lib/shell/screen.svelte'
  import { toWire } from '../../lib/shell/onscreen'
  import { app } from '../../lib/state.svelte'
  import { panels } from '../../lib/ui/panels.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import HelpBody from './HelpBody.svelte'

  let panel = $state<HTMLElement>()
  let page = $state<HTMLElement>()

  // Focus goes to the page, not the field: a phone would raise its keyboard
  // over what somebody came to read.
  $effect(() => {
    if (phone.on) page?.focus({ preventScroll: true })
    else void tick().then(() => panel?.focus())
  })

  const topics = $derived(help.chosen === '' && !help.query.trim())
  const mayBack = $derived(help.trail.length > 0 || help.query.trim() !== '')

  function back() {
    if (help.query.trim()) help.query = ''
    else help.back()
  }

  // On a phone, back and the swipe from the edge go from a page (or what a
  // search found) to the list of topics, and only from there close the sheet.
  // Registered once the sheet has its own layer, so that this one is on top.
  let overSheet = $state(false)
  onMount(() => void tick().then(() => (overSheet = true)))
  closesOnBack(
    () => overSheet && phone.on && !topics,
    () => help.topics(),
    { step: true },
  )

  async function ask(question: string) {
    if (phone.on) help.close()
    if (!agent.open) await agent.toggle()
    await agent.ensureLoaded()
    if (!(await agent.openRegular())) return sayNotSent()
    const screen = onScreenNow()
    await agent.send(question, toWire(screen.app, screen.showing))
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented || phone.on) return
    // Only the panel's own Escape: one pressed in the page is the page's.
    if (!panel?.contains(document.activeElement)) return
    e.preventDefault()
    e.stopPropagation()
    if (help.query) help.query = ''
    else help.close()
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

{#snippet find()}
  <input
    class="field"
    type="search"
    placeholder="Search help"
    aria-label="Search help"
    bind:value={help.query}
  />
{/snippet}

{#snippet ways()}
  {#if !topics}
    <button type="button" class="btn btn-sm" onclick={() => help.topics()}>All topics</button>
  {/if}
  {#if app.screen === 'main' && !phone.on}
    <button
      type="button"
      class="btn btn-sm"
      data-shortcut="app:keys"
      onclick={() => {
        help.close()
        panels.shortcuts = true
      }}>Keyboard shortcuts</button
    >
  {/if}
{/snippet}

{#if phone.on}
  <Sheet
    title={topics ? 'Help' : ' '}
    label="Help"
    size="large"
    sheetClass="help-sheet"
    onclose={() => help.close()}
  >
    <div class="bar">
      {#if mayBack}<IconButton icon="chevron" label="Back" class="turned" onclick={back} />{/if}
      {@render find()}
    </div>
    <div data-help-scroll class="page" tabindex="-1" bind:this={page}>
      <HelpBody onsettings={() => help.close()} onask={(q: string) => void ask(q)} />
    </div>
    {#snippet footer()}{@render ways()}{/snippet}
  </Sheet>
{:else}
  <div class="panel" role="complementary" aria-label="Help" tabindex="-1" bind:this={panel}>
    <header>
      {#if mayBack}<IconButton icon="chevron" label="Back" class="turned" onclick={back} />{/if}
      {@render find()}
      <IconButton icon="close" label="Close help" onclick={() => help.close()} />
    </header>
    <div class="scroll" data-help-scroll>
      <HelpBody onsettings={() => {}} onask={(q: string) => void ask(q)} />
    </div>
    <footer>{@render ways()}</footer>
  </div>
{/if}

<style>
  .page {
    outline: none;
  }
  .panel {
    position: fixed;
    z-index: 45;
    top: calc(var(--topbar-h) + var(--sp-2));
    right: var(--sp-2);
    bottom: var(--sp-2);
    display: flex;
    flex-direction: column;
    width: min(400px, calc(100vw - var(--sp-4)));
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--float);
    box-shadow: var(--shadow-lg);
    outline: none;
  }
  header,
  .bar {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
  }
  header {
    flex: none;
    padding: var(--sp-3) var(--sp-3) var(--sp-2) var(--sp-4);
  }
  .bar {
    margin-bottom: var(--sp-3);
  }
  .field {
    flex: 1;
    min-width: 0;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--sp-2) var(--sp-4) var(--sp-5);
  }
  footer {
    display: flex;
    flex: none;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    border-top: 1px solid var(--border);
  }
  footer:empty {
    display: none;
  }
  :global([data-phone] .sheet.help-sheet) {
    height: 100dvh;
    max-height: none;
  }
</style>

<script lang="ts">
  // The ways on when OpenRouter's sign-in does not work: its bot check can
  // refuse the sheet the app opens, and nothing here can pass it. So the
  // person signs in with their own browser and pastes the code, or uses a key.
  // Drawn under the sign-in button in setup and in Settings.
  //
  // No `<form>`: setup's screen is one already, so Enter is taken by hand.

  import { onDestroy } from 'svelte'
  import { errorMessage } from '../../lib/errors'
  import {
    OPENROUTER_KEYS_URL,
    beginOpenRouterInBrowser,
    finishOpenRouterWithCode,
    stopOpenRouterSignIn,
  } from '../../lib/models/openrouter'
  import { openExternal } from '../../lib/shell/open-external'

  let {
    busy = false,
    keyNote,
    onsignin,
    onkey,
  }: {
    /** The screen is working on what was last pressed. */
    busy?: boolean
    /** What using a key here does, said beside its button. */
    keyNote: string
    /** Run a sign-in that ends with the pasted code, and say how it went. */
    onsignin: (finish: () => Promise<unknown>) => unknown
    onkey: (key: string) => unknown
  } = $props()

  const id = $props.id()
  let way = $state<'browser' | 'key' | null>(null)
  let started = $state<{ state: string; url: string; opened: boolean } | null>(null)
  let code = $state('')
  let key = $state('')
  let opening = $state(false)
  let error = $state<string | null>(null)
  let gone = false
  onDestroy(() => (gone = true))

  // Below a list of providers on a phone, this would appear out of sight.
  let root = $state<HTMLElement>()
  $effect(() => {
    if (way !== 'browser' || started) root?.scrollIntoView({ block: 'nearest' })
  })

  /** Stop the wait first, so that nothing connects twice. */
  async function choose(chosen: 'browser' | 'key') {
    if (opening) return
    opening = true
    error = null
    try {
      if (!(await stopOpenRouterSignIn()) || gone) return
      way = chosen
      if (chosen === 'browser') {
        started = null
        code = ''
        started = await beginOpenRouterInBrowser()
      }
    } catch (e) {
      error = errorMessage(e)
    } finally {
      opening = false
    }
  }

  function connectCode() {
    const signIn = started
    if (busy || !signIn || !code.trim()) return
    void onsignin(() => finishOpenRouterWithCode(signIn.state, code))
  }

  function connectKey() {
    if (busy || !key.trim()) return
    void onkey(key.trim())
  }

  function enter(e: KeyboardEvent, run: () => void) {
    if (e.key !== 'Enter') return
    e.preventDefault()
    run()
  }
</script>

<div class="fallback" bind:this={root}>
  <p class="ask">OpenRouter says it can’t verify your browser?</p>
  <div class="choices">
    <button type="button" class="btn btn-sm" disabled={opening} onclick={() => choose('browser')}
      >Sign in with your own browser</button
    >
    <button type="button" class="btn btn-sm" disabled={opening} onclick={() => choose('key')}
      >Use an API key instead</button
    >
  </div>

  {#if way === 'browser' && started}
    {#if !started.opened}
      <label class="field-label" for="{id}-url">Open this address in your browser</label>
      <input id="{id}-url" class="field" readonly value={started.url} />
    {/if}
    <label class="field-label" for="{id}-code">Code from OpenRouter</label>
    <div class="row">
      <input
        id="{id}-code"
        class="field"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        bind:value={code}
        onkeydown={(e) => enter(e, connectCode)}
      />
      <button
        type="button"
        class="btn btn-outline"
        disabled={busy || !code.trim()}
        onclick={connectCode}>{busy ? 'Checking…' : 'Connect'}</button
      >
    </div>
    <p class="note">Sign in there, then copy the code it shows. The code works for 10 minutes.</p>
  {:else if way === 'key'}
    <label class="field-label" for="{id}-key">API key</label>
    <div class="row">
      <input
        id="{id}-key"
        class="field"
        type="password"
        autocomplete="off"
        spellcheck="false"
        bind:value={key}
        onkeydown={(e) => enter(e, connectKey)}
      />
      <button
        type="button"
        class="btn btn-outline"
        disabled={busy || !key.trim()}
        onclick={connectKey}>{busy ? 'Checking…' : 'Connect'}</button
      >
    </div>
    <p class="note">{keyNote}</p>
    <button type="button" class="btn btn-sm" onclick={() => void openExternal(OPENROUTER_KEYS_URL)}
      >Get a key from OpenRouter</button
    >
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .fallback {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
    text-align: center;
  }
  .ask,
  .note {
    margin: 0;
    color: var(--fg-muted);
    font-size: var(--text-sm);
    line-height: var(--leading-snug);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2);
  }
  .field-label {
    text-align: left;
  }
  .row {
    display: flex;
    gap: var(--sp-2);
  }
  .row .field {
    flex: 1;
    min-width: 0;
  }
  .fallback > .btn {
    align-self: center;
  }
</style>

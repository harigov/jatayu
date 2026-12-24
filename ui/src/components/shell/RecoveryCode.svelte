<script lang="ts">
  // The recovery code: the one page that is shown exactly once.
  //
  // The code is a second key to the vault, made with a new vault, when
  // somebody joins a server, or when they ask for one in Settings. Nothing
  // keeps a copy, so a person who forgets their password and has lost this
  // code has lost what is inside. That is said plainly, and the way on is a
  // box to tick, so the page can't be clicked past by accident.
  //
  // Full-screen, over everything (a `fixed` layer), in the first run's frame,
  // so the same page serves the first run, joining a server and Settings.
  import { app } from '../../lib/state.svelte'
  import Stage from '../onboarding/Stage.svelte'

  let {
    code,
    onDone,
    onWithout = null,
    heading = 'Save your recovery code',
  }: {
    code: string
    /** Called when they have saved it and chosen to go on. */
    onDone: () => void | Promise<void>
    /** Go on without one, which undoes it: offered with a new vault. */
    onWithout?: (() => void | Promise<void>) | null
    heading?: string
  } = $props()

  let saved = $state(false)
  let copied = $state(false)
  let busy = $state(false)
  let sure = $state(false)

  /**
   * The code in groups of four, which is how somebody copies it onto paper
   * without losing their place. Only the display is grouped: copying puts the
   * code exactly as it was made on the clipboard.
   */
  const groups = $derived(groupsOf(code))

  function groupsOf(text: string): string[] {
    const plain = text.replace(/[\s-]+/g, '')
    const out: string[] = []
    for (let i = 0; i < plain.length; i += 4) out.push(plain.slice(i, i + 4))
    return out
  }

  async function copy() {
    try {
      await navigator.clipboard.writeText(code)
      copied = true
      setTimeout(() => (copied = false), 2000)
    } catch {
      // No clipboard in this webview: the code is on screen to copy by hand.
      copied = false
    }
  }

  function print() {
    try {
      window.print()
    } catch {
      // A webview without a print dialog: write it down by hand.
    }
  }

  async function go(then: () => void | Promise<void>) {
    if (busy) return
    busy = true
    try {
      await then()
    } finally {
      busy = false
    }
  }
</script>

<div
  class="recovery"
  class:over={app.screen !== 'recovery'}
  role="dialog"
  aria-modal="true"
  aria-label={heading}
>
  {#if sure && onWithout}
    <Stage
      mark={{ app: 'lock', tint: 'var(--accent)' }}
      title="Go without a recovery code?"
      line="If you forget your password, nobody can open this again, not even you. You can make a code later in Settings → Security."
      next={{ label: 'Keep my code', run: () => (sure = false) }}
      later={{ label: 'Continue without a code', run: () => go(onWithout) }}
    />
  {:else}
    <Stage
      mark={{ app: 'lock', tint: 'var(--accent)' }}
      title={heading}
      line="If you forget your password, this code is the only other way in. Keep it on paper or in a password manager, not just on this {app
        .boot?.capabilities?.runPrograms === false
        ? 'phone'
        : 'computer'}. You can make a new one in Settings → Security."
      next={{ label: 'Continue', busy, disabled: !saved, run: () => go(onDone) }}
      later={onWithout ? { label: 'Go without one', run: () => (sure = true) } : null}
    >
      <p class="code" aria-label="Recovery code" data-testid="recovery-code">
        {#each groups as group, i (i)}<span class="group">{group}</span>{/each}
      </p>
      <div class="actions">
        <button class="btn btn-outline" type="button" onclick={copy}
          >{copied ? 'Copied' : 'Copy'}</button
        >
        <button class="btn btn-outline" type="button" onclick={print}>Print</button>
      </div>
      <label class="check-row">
        <input type="checkbox" bind:checked={saved} />
        <span>I’ve saved it somewhere safe</span>
      </label>
      {#if app.onSharedServer}
        <p class="hint">
          The person who runs this server can’t read what’s yours, and can’t reset your password.
        </p>
      {/if}
    </Stage>
  {/if}
</div>

<style>
  .recovery {
    position: fixed;
    inset: 0;
    /* Under the window's own buttons, which stay on every full screen. */
    z-index: 30;
    background: var(--stage);
  }
  .over {
    z-index: 1000;
  }
  .code {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-2) var(--sp-3);
    margin: 0 0 var(--sp-3);
    padding: var(--sp-5);
    border-radius: var(--radius-lg);
    background: var(--bg-sunken);
    font-family: var(--font-mono);
    font-size: var(--text-lg);
    letter-spacing: 0.08em;
    user-select: all;
  }
  .actions {
    display: flex;
    justify-content: center;
    gap: var(--sp-2);
  }
  .check-row {
    justify-content: center;
    margin-top: var(--sp-6);
  }
  .hint {
    margin: var(--sp-5) 0 0;
    text-align: center;
  }

  /* On paper: the code and the words about it, nothing else. */
  @media print {
    .recovery {
      position: static;
      color: #000;
      background: #fff;
    }
    .recovery :global(footer),
    .recovery :global(.mark),
    .actions,
    .check-row {
      display: none !important;
    }
    .code {
      border: 1px solid #000;
      color: #000;
      background: #fff;
    }
  }
</style>

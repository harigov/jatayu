<script lang="ts">
  import { onMount } from 'svelte'
  import Icon from './Icon.svelte'
  import { api } from '../lib/api'
  import { isIOS } from '../lib/platform'
  import type { KeyboardStatus } from '../lib/types'

  // Settings → Vault → Security, on a phone: whether the Jatayu keyboard is
  // turned on, connected and able to hear. Turning it on happens in the
  // phone's settings, so this looks again each time the person comes back.
  // The shell connects a keyboard it finds turned on (`phone/keyboard.rs`);
  // the button is for the microphone, and for when that did not work.
  let status = $state<KeyboardStatus | null>(null)
  let busy = $state(false)
  let problem = $state('')

  const ios = isIOS()
  const ready = $derived(
    !!status && status.enabled && status.connected && status.microphone === 'granted',
  )
  /** What is left to do, in the order it is done. */
  const steps = $derived(
    status
      ? [
          {
            done: status.enabled,
            label: 'Turned on in the phone’s keyboards',
            todo: ios
              ? 'In Keyboard settings, open Keyboards, turn on Jatayu and Allow Full Access.'
              : 'In Keyboard settings, turn on Jatayu.',
          },
          {
            done: status.connected,
            label: 'Connected to your computer',
            todo: 'Set up the keyboard to connect it.',
          },
          {
            done: status.microphone === 'granted',
            label: 'Can use the microphone',
            todo:
              status.microphone === 'denied'
                ? 'The phone refuses it. Allow the microphone for Jatayu in the phone’s settings.'
                : 'Set up the keyboard, and allow the microphone when the phone asks.',
          },
        ]
      : [],
  )

  async function run(work: () => Promise<unknown>) {
    if (busy) return
    busy = true
    problem = ''
    try {
      await work()
      status = await api.keyboardStatus()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }

  async function look() {
    if (busy) return
    try {
      status = await api.keyboardStatus()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    }
  }

  let again: ReturnType<typeof setTimeout> | undefined
  async function returned() {
    if (document.visibilityState !== 'visible') return
    clearTimeout(again)
    await look()
    // Turned on a moment ago: the shell is connecting it now.
    if (status?.enabled && status.computer && !status.connected) {
      again = setTimeout(() => void look(), 3000)
    }
  }

  onMount(() => {
    void returned()
    return () => clearTimeout(again)
  })
</script>

<svelte:document onvisibilitychange={() => void returned()} />

<section>
  <h3 class="eyebrow">Jatayu keyboard</h3>
  <p class="hint">
    Dictate, rewrite and ask the assistant from any text field. The keyboard gets its own narrow
    connection, good only for writing help, and is revoked with this phone.
  </p>
  {#if status && !status.computer}
    <p class="hint">
      This phone keeps its vault by itself, and dictating, rewriting and Ask need a computer to do
      them. The keys work without one.
    </p>
  {:else if status}
    <ul>
      {#each steps as step (step.label)}
        <li class:done={step.done}>
          <Icon name={step.done ? 'check' : 'circle'} size={16} />
          <span>
            <b>{step.label}</b>
            {#if !step.done}<small>{step.todo}</small>{/if}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="row">
    {#if status?.computer}
      <button
        class="btn btn-sm"
        class:btn-primary={!ready}
        disabled={busy}
        onclick={() => void run(() => api.keyboardSetup())}
      >
        {status.connected && status.microphone !== 'ask' ? 'Reconnect keyboard' : 'Set up keyboard'}
      </button>
    {/if}
    <button
      class="btn btn-sm"
      disabled={busy}
      onclick={() => void run(() => api.keyboardOpenSettings())}
    >
      Keyboard settings
    </button>
    {#if status?.connected}
      <button
        class="btn btn-sm btn-outline"
        disabled={busy}
        onclick={() => void run(() => api.keyboardClear())}
      >
        Forget
      </button>
    {/if}
  </div>
  {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  {#if ready}
    <p class="hint">
      {ios
        ? 'Hold the globe key in any app to switch to it. It needs Full Access to reach your computer.'
        : 'Tap the keyboard button at the bottom of the screen in any app to switch to it.'}
    </p>
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-width: 0;
    margin-bottom: var(--sp-6);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    color: var(--fg-subtle);
  }
  li.done {
    color: var(--fg);
  }
  li span {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  li b {
    font-weight: 500;
  }
  li small {
    font-size: var(--text-sm);
    line-height: var(--leading-normal);
  }
</style>

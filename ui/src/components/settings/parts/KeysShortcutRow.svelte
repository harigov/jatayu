<script lang="ts">
  // The key a switch above it answers to: chosen here where Jatayu claims it,
  // or where the desktop keeps it and can be asked for another, and only read
  // here where the desktop keeps it and changes it itself.
  //
  // It is chosen by pressing it. The box is a button: pressed, it listens, and
  // the first whole shortcut is taken at once; Escape, or going anywhere else,
  // leaves the one there was. While it listens the shell's own keys do nothing
  // but say what they are, so one of Jatayu's can be pressed too. A key that
  // cannot be pressed here -- the desktop takes it first, the keyboard has none
  // -- can still be typed.

  import { onDestroy, tick } from 'svelte'
  import { api, onShortcutPressed } from '../../../lib/api'
  import { errorMessage } from '../../../lib/errors'
  import { userAgentMac } from '../../../lib/platform'
  import { ShortcutPresses, writtenModifiers } from '../../../lib/shell/shortcut-press'
  import type { KeyBinding, KeyStatus } from '../../../lib/types'
  import SettingRow from '../SettingRow.svelte'

  let {
    name,
    binding,
    keyStatus,
    current,
    draft = $bindable(),
    placeholder,
    hint,
    info,
    busy,
    onuse,
    onchosen,
  }: {
    /** The box's name for a screen reader: "Voice typing shortcut". */
    name: string
    binding: KeyBinding
    keyStatus: KeyStatus
    /** The combination chosen here, as it is stored. */
    current: string
    draft: string
    placeholder: string
    /** What may be typed in the box. */
    hint: string
    /** The (i)'s text, about keys worth choosing. */
    info?: string | null
    busy: boolean
    /** Claim the key in the box; not called where the desktop is asked for it. */
    onuse?: () => unknown
    /** The desktop has answered: any of its keys may be another now. */
    onchosen: () => unknown
  } = $props()

  /** Its own dialog is up, waiting for a yes or a no. */
  let asking = $state(false)
  let problem = $state<string | null>(null)

  // ── Pressing it ────────────────────────────────────────────────────────

  let recording = $state(false)
  /** What is held so far, written out. */
  let held = $state('')
  /** Why the last press was not a shortcut. */
  let refused = $state<string | null>(null)
  /** Typed instead of pressed. */
  let typing = $state(false)
  let box = $state<HTMLButtonElement | null>(null)
  let field = $state<HTMLInputElement | null>(null)
  let presses = new ShortcutPresses(userAgentMac)
  let stopHearing: (() => void) | null = null
  let leaving: ReturnType<typeof setTimeout> | undefined

  /** Fn, which is easy to hold and hard to press with anything, is for talking. */
  const talking = $derived(binding === 'voiceTyping' || binding === 'talk')

  function record() {
    if (recording) return
    recording = true
    held = ''
    refused = null
    problem = null
    presses = new ShortcutPresses(userAgentMac)
    // WebKit gives a pressed button no focus, and going elsewhere ends this.
    box?.focus()
    addEventListener('keydown', onkeydown, true)
    addEventListener('keyup', onkeyup, true)
    addEventListener('blur', left)
    stopHearing = onShortcutPressed((accelerator) => {
      if (accelerator === 'Fn' && !talking) refused = 'Fn is for talking. Choose another key.'
      else chosen(accelerator)
    })
    // A shell that cannot is no reason not to hear what the page is told.
    void api.recordShortcut(true).catch(() => {})
  }

  function stop() {
    if (!recording) return
    recording = false
    held = ''
    refused = null
    removeEventListener('keydown', onkeydown, true)
    removeEventListener('keyup', onkeyup, true)
    removeEventListener('blur', left)
    clearTimeout(leaving)
    stopHearing?.()
    stopHearing = null
    void api.recordShortcut(false).catch(() => {})
  }
  onDestroy(stop)

  /**
   * The box lost the keyboard: to something else here, which ends this, or with
   * the whole window. X11 takes it from the window for a moment as one of the
   * shell's own keys goes down, just before the shell says which, so the window
   * is given that moment to have it back.
   */
  function left() {
    if (document.activeElement !== box) {
      stop()
      return
    }
    clearTimeout(leaving)
    leaving = setTimeout(() => {
      if (!document.hasFocus()) stop()
    }, 500)
  }

  function chosen(accelerator: string) {
    stop()
    draft = accelerator
    void use()
  }

  /** Ahead of everything else in the window: no key of the app's own is meant now. */
  function onkeydown(e: KeyboardEvent) {
    e.stopImmediatePropagation()
    // The key that pressed the button, still down.
    if (e.repeat) {
      e.preventDefault()
      return
    }
    const got = presses.down(e)
    if (got.type === 'cancel' && got.tab) {
      stop()
      return
    }
    e.preventDefault()
    if (got.type === 'cancel') stop()
    else if (got.type === 'shortcut') chosen(got.accelerator)
    else if (got.type === 'refused') refused = got.why
    else {
      held = writtenModifiers(got.modifiers, userAgentMac)
      refused = null
    }
  }

  function onkeyup(e: KeyboardEvent) {
    e.stopImmediatePropagation()
    e.preventDefault()
    held = writtenModifiers(presses.up(e), userAgentMac)
  }

  async function typeIt(on: boolean) {
    stop()
    typing = on
    await tick()
    if (on) field?.focus()
    else box?.focus()
  }

  // ── Using it ───────────────────────────────────────────────────────────

  /** The key in force, which there is no point in asking for again. */
  const inForce = $derived(
    !keyStatus.desktopManaged ? current : keyStatus.registered ? keyStatus.shortcut : '',
  )

  /** What the box says: the key in force, as this system writes it. */
  const shown = $derived(keyStatus.shortcut || current)

  async function use() {
    if (!keyStatus.asksDesktop) {
      await onuse?.()
      return
    }
    problem = null
    asking = true
    const typed = draft
    try {
      await api.chooseShortcut(binding, typed)
      await onchosen()
    } catch (e) {
      problem = errorMessage(e)
      // Read again all the same: a refusal can cost the keys there were. What
      // was typed stays, to be put right.
      await onchosen()
      draft = typed
    } finally {
      asking = false
    }
  }
</script>

{#if keyStatus.desktopManaged && !keyStatus.asksDesktop}
  <SettingRow
    label="Shortcut"
    hint="Your computer manages this shortcut. Change it in your keyboard settings."
    {info}
    child
  >
    <span class="set-value">{keyStatus.shortcut || current}</span>
  </SettingRow>
{:else}
  <SettingRow
    label="Shortcut"
    hint={asking
      ? 'Confirm it in the box your computer shows.'
      : recording
        ? 'Press the new shortcut. Esc cancels.'
        : keyStatus.asksDesktop
          ? `${hint} Your computer asks first.`
          : hint}
    {info}
    child
  >
    {#if typing}
      <form
        class="set-inline"
        onsubmit={(e) => {
          e.preventDefault()
          void use()
        }}
      >
        <input
          class="field"
          bind:this={field}
          aria-label={name}
          {placeholder}
          spellcheck="false"
          autocomplete="off"
          disabled={asking}
          bind:value={draft}
        />
        <button
          class="btn btn-outline"
          type="submit"
          disabled={busy || asking || !draft.trim() || draft.trim() === inForce}
        >
          Use this shortcut
        </button>
        <button class="link" type="button" disabled={asking} onclick={() => typeIt(false)}>
          Press it instead
        </button>
      </form>
    {:else}
      <div class="set-inline">
        <button
          class="btn btn-outline keys"
          class:recording
          type="button"
          bind:this={box}
          aria-label={recording
            ? `${name}: press the new shortcut`
            : `${name}: ${shown || 'none'}. Record another`}
          disabled={busy || asking}
          onclick={() => (recording ? stop() : record())}
          onblur={left}
          onmousedown={(e) => {
            // It keeps the keyboard, which WebKit would take from it: the click
            // is then what ends this, rather than what begins it again.
            if (recording) e.preventDefault()
          }}
        >
          {recording ? held || 'Press the keys' : shown || 'Choose a shortcut'}
        </button>
        <button class="link" type="button" disabled={asking} onclick={() => typeIt(true)}>
          Type it
        </button>
      </div>
    {/if}
  </SettingRow>
  {#if refused ?? problem}
    <p class="set-pad set-problem" role="alert">{refused ?? problem}</p>
  {/if}
{/if}

<style>
  form {
    flex-wrap: wrap;
  }
  .set-inline > .field {
    flex: 1 1 9rem;
    width: 11rem;
  }
  /* One width whatever it says, so nothing moves as keys go down. */
  .keys {
    min-width: 9.5rem;
    justify-content: center;
    font-variant-numeric: tabular-nums;
  }
  .keys.recording {
    border-color: var(--accent);
    color: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in oklab, var(--accent) 18%, transparent);
  }
  .link {
    font-size: var(--text-sm);
    color: var(--accent);
  }
  .link:disabled {
    opacity: 0.5;
  }
</style>

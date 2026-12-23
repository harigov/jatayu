<script lang="ts">
  // Where an answer is written or spoken: a box that grows with what is in
  // it, and the microphone. What is heard is added to what was typed, as it
  // is heard, so the words on the screen are always the words that would be
  // sent.

  import { onDestroy, untrack } from 'svelte'
  import { dictation } from '../../lib/dictation.svelte'
  import { focusOnMount } from '../../lib/focus'
  import { phone } from '../../lib/phone.svelte'
  import { app, handle } from '../../lib/state.svelte'
  import { voice } from '../../lib/voice.svelte'
  import Icon from '../Icon.svelte'

  let {
    value = $bindable(),
    label,
    placeholder = '',
    rows = 3,
    disabled = false,
    autofocus = false,
    sendOnEnter = false,
    onsubmit,
  }: {
    value: string
    /** What the box is for, read out. */
    label: string
    placeholder?: string
    rows?: number
    /** Waiting on what was sent: the words stay, and cannot be changed. */
    disabled?: boolean
    autofocus?: boolean
    /** Enter sends, as in a conversation. Without it only Ctrl or Command and
     *  Enter does. */
    sendOnEnter?: boolean
    onsubmit?: () => unknown
  } = $props()

  const owner = `practice-answer-${Math.random().toString(36).slice(2)}`
  const dictating = $derived(dictation.active && dictation.owner === owner)
  /** The microphone is another's: voice mode, or a field being dictated into. */
  const micBusy = $derived(
    voice.active || app.screen !== 'main' || (dictation.active && !dictating),
  )

  let box = $state<HTMLTextAreaElement | null>(null)
  /** What was in the box when the microphone was pressed. */
  let typed = ''
  let reported = false

  function joined(heard: string): string {
    const said = heard.trim()
    if (!said) return typed
    return typed.trim() ? `${typed.trimEnd()} ${said}` : said
  }

  function report() {
    if (!dictation.error || reported) return
    reported = true
    void handle(new Error(dictation.error))
  }

  function talk() {
    if (dictating) return dictation.stop()
    if (micBusy || disabled) return
    typed = value
    reported = false
    // Nothing awaited before it starts: this is inside the tap.
    void dictation
      .start(owner, (text, reason) => {
        value = joined(text)
        if (reason === 'failed') report()
      })
      .then(() => {
        if (!dictation.active) report()
      })
  }

  $effect(() => {
    if (!dictating) return
    const heard = dictation.text
    untrack(() => (value = joined(heard)))
  })

  // Sent while still listening: what was on the screen is what went.
  $effect(() => {
    if (disabled && untrack(() => dictating)) dictation.cancel()
  })

  onDestroy(() => {
    if (dictating) dictation.cancel()
  })

  // As tall as what is in it, up to the height the styles allow.
  $effect(() => {
    void value
    if (!box) return
    box.style.height = 'auto'
    box.style.height = `${box.scrollHeight + 2}px`
  })

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && dictating) {
      e.preventDefault()
      e.stopPropagation()
      dictation.cancel()
      value = typed
      return
    }
    if (e.key !== 'Enter' || e.isComposing) return
    // As the assistant's box: on a phone Enter breaks the line, and only a
    // keyboard attached to it sends.
    const chord = e.ctrlKey || e.metaKey
    if (!chord && !(sendOnEnter && !phone.on && !e.shiftKey)) return
    e.preventDefault()
    if (!disabled && !dictating) void onsubmit?.()
  }
</script>

<div class="answer-box">
  <textarea
    bind:this={box}
    bind:value
    class="field"
    class:with-mic={dictation.available}
    {rows}
    {placeholder}
    aria-label={label}
    aria-disabled={disabled}
    readonly={disabled || dictating}
    use:focusOnMount={autofocus}
    {onkeydown}
  ></textarea>
  {#if dictation.available}
    <button
      type="button"
      class="mic"
      class:listening={dictating}
      aria-label={dictating ? 'Stop listening' : 'Speak your words'}
      aria-pressed={dictating}
      title={dictating ? 'Stop listening' : 'Speak your words'}
      disabled={micBusy || disabled}
      onclick={talk}
    >
      <Icon name="mic" size={18} />
    </button>
  {/if}
  <span class="sr-only" role="status">{dictating ? 'Listening' : ''}</span>
</div>

<style>
  .answer-box {
    position: relative;
  }
  textarea {
    display: block;
    resize: none;
    max-height: 40vh;
    overflow-y: auto;
    line-height: var(--leading-normal);
  }
  textarea.with-mic {
    padding-right: 48px;
  }
  textarea[aria-disabled='true'] {
    color: var(--fg-muted);
  }
  .mic {
    position: absolute;
    right: var(--sp-1);
    bottom: var(--sp-1);
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    color: var(--fg-muted);
  }
  .mic:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--fg);
  }
  .mic:disabled {
    opacity: 0.4;
  }
  .mic.listening {
    background: var(--accent);
    color: var(--fg-on-accent);
    animation: pulse 1.4s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.65;
    }
  }
  :global([data-phone]) .mic {
    width: 40px;
    height: 40px;
  }
</style>

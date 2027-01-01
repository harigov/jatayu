<script lang="ts" module>
  // The sheets that are open, oldest first. Escape closes the top one only:
  // each sheet listens on the window, so without this a confirmation raised
  // over a dialog went down with it on the one key press.
  const open: object[] = []
</script>

<script lang="ts">
  // Every dialog in the application: a scrim that closes it when pressed, and
  // a sheet that traps focus, closes on Escape and, on a phone, is put away by
  // the back button.
  //
  // Given a `title` it draws the frame of one as well -- the heading with the
  // close button beside it, a middle that scrolls, a `footer` that does not --
  // so no two dialogs differ in where the way out is or what the heading looks
  // like. Without one it is the two elements and nothing in them, which is what
  // `ConfirmDialog` and `ChoiceDialog`, a question and its answers, are drawn
  // in. Styles are in `app.css` (`.sheet`), since what goes inside is the
  // dialog's own and keeps the dialog's scope.
  //
  // Sizes and wording: docs/plans/consistency.md, "Dialogs".

  import type { Snippet } from 'svelte'
  import { trapFocus } from '../../lib/ui/focus'
  import { closesOnBack } from '../../lib/phone/phone.svelte'
  import { dragToClose } from '../../lib/ui/drag-close'
  import { outOfSidebar } from '../../lib/ui/portal'
  import IconButton from './IconButton.svelte'

  let {
    title,
    label = title ?? '',
    size = 'small',
    onclose,
    onsubmit,
    role = 'dialog',
    sheetClass = '',
    backWhen = () => true,
    scrimCloses = true,
    locked = false,
    footer,
    children,
  }: {
    /** The heading, and with it the frame. */
    title?: string
    /** The accessible name, where it is not the heading. */
    label?: string
    /** 420 for a question or one line, 560 for a form, 760 for a form with
     *  something beside it. */
    size?: 'small' | 'medium' | 'large'
    /** The scrim, Escape, the close button and (on a phone) back all run this. */
    onclose: () => unknown
    /** Ctrl/Cmd Enter, from any field in it: what the main button does. The
     *  dialog checks for itself whether it is ready to. */
    onsubmit?: () => unknown
    role?: 'dialog' | 'alertdialog'
    /** Classes of the dialog's own on the sheet. Its scoped styles reach them
     *  only through `:global`. */
    sheetClass?: string
    /** Whether a phone's back button closes it; shown for as long as it exists by default. */
    backWhen?: () => boolean
    /** False where a stray press beside it would throw away a long form, or
     *  something under way: the other three ways out still work. */
    scrimCloses?: boolean
    /** While something is under way that must not be lost to a stray press:
     *  the scrim, Escape and back do nothing, and only the buttons close it. */
    locked?: boolean
    /** The buttons: `<span class="spacer"></span>`, Cancel, the main one. */
    footer?: Snippet
    children: Snippet
  } = $props()

  closesOnBack(
    () => backWhen() && !locked,
    () => void onclose(),
  )

  /** A question: over whatever sheet it is about. */
  const asks = $derived(role === 'alertdialog')

  let scrim = $state<HTMLElement | null>(null)

  const me = {}
  const top = () => open[open.length - 1] === me
  $effect(() => {
    open.push(me)
    return () => {
      const at = open.indexOf(me)
      if (at >= 0) open.splice(at, 1)
    }
  })
</script>

<svelte:window
  onkeydown={(e: KeyboardEvent) => {
    if (e.defaultPrevented || !top()) return
    if (e.key === 'Escape') {
      if (!locked) void onclose()
    } else if (onsubmit && e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !e.repeat) {
      e.preventDefault()
      void onsubmit()
    }
  }}
/>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div
  bind:this={scrim}
  class={['scrim', asks && 'asks']}
  onclick={() => scrimCloses && !locked && void onclose()}
  use:outOfSidebar
></div>
<div
  class={['sheet', size !== 'small' && size, title && 'framed', asks && 'asks', sheetClass]}
  {role}
  aria-modal="true"
  aria-label={label}
  use:outOfSidebar
  use:trapFocus
  use:dragToClose={{
    close: () => onclose(),
    // What a stray press beside it may not close, a stray drag may not.
    disabled: locked || !scrimCloses,
    behind: () => scrim,
  }}
>
  {#if title}
    <header class="sheet-head">
      <h2>{title}</h2>
      <IconButton icon="close" label="Close" onclick={() => void onclose()} />
    </header>
    <div class="sheet-body">{@render children()}</div>
    {#if footer}<footer class="sheet-foot">{@render footer()}</footer>{/if}
  {:else}
    {@render children()}
  {/if}
</div>

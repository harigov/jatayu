<script lang="ts">
  // One sitting of "Log a meal": say it or show it, then put it right. The state
  // is `MealDraft`'s; this is the dialog round it, with Save in every stage.
  //
  // A picture can be pasted or dropped anywhere while it is open, and Escape and
  // a phone's back put away what is open inside before the dialog.

  import { onDestroy, untrack } from 'svelte'
  import { agent } from '../../lib/assistant/agent.svelte'
  import { clipboardPicture, mayBePicture } from '../../lib/editor/clipboard-picture'
  import { isHeic } from '../../lib/files/heic'
  import { health } from '../../lib/health/health.svelte'
  import { MealDraft } from '../../lib/health/meal-draft.svelte'
  import { models } from '../../lib/models/models.svelte'
  import { closesOnBack, phone } from '../../lib/phone/phone.svelte'
  import type { Meal } from '../../lib/types'
  import { menu } from '../../lib/ui/menu.svelte'
  import IconButton from '../ui/IconButton.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import MealAsk from './MealAsk.svelte'
  import MealCheck from './MealCheck.svelte'

  interface Props {
    meal: Meal
    /** It is in the vault already. */
    stored: boolean
  }

  const { meal, stored }: Props = $props()

  // Read once: the sheet is made anew for another meal (`MealHost`).
  const draft = untrack(() => new MealDraft($state.snapshot(meal), stored))

  // Whether Jatayu can estimate, and where that sends things.
  void agent.loadSettings()
  void models.load()

  onDestroy(() => draft.dispose())

  /** A photo waits to be estimated, which is then the thing to press. */
  const toEstimate = $derived(draft.stage === 'ask' && !!draft.picture && draft.canEstimate)

  function close() {
    if (health.editingMeal?.id === draft.base.id) health.editingMeal = null
  }

  async function save() {
    if (draft.adding || !draft.savable) return
    if (await draft.save()) close()
  }

  function back() {
    draft.cancel()
    draft.adding = false
  }

  closesOnBack(
    () => phone.on && draft.adding,
    () => back(),
  )

  const isPicture = (file: File) => file.type.startsWith('image/') || isHeic(file)

  function show(file: File) {
    if (!draft.adding) void draft.show(file)
  }

  function onpaste(e: ClipboardEvent) {
    if (e.defaultPrevented) return
    const file = [...(e.clipboardData?.files ?? [])].find(isPicture)
    if (file) {
      e.preventDefault()
      show(file)
    } else if (mayBePicture(e)) {
      // Linux's webview keeps a pasted picture from the page (`clipboard-picture`).
      void clipboardPicture().then((picture) => picture && show(picture))
    }
  }

  const bringsFiles = (e: DragEvent) => e.dataTransfer?.types.includes('Files') ?? false

  function ondrop(e: DragEvent) {
    if (!bringsFiles(e)) return
    // Without this the window would open the file in place of the app.
    e.preventDefault()
    const file = [...(e.dataTransfer?.files ?? [])].find(isPicture)
    if (file) show(file)
  }

  function more(e: MouseEvent) {
    if (menu.at) return menu.close()
    menu.show(e, [
      { label: 'Delete', icon: 'trash', danger: true, run: () => health.deleteMeal(draft.base) },
    ])
  }
</script>

<svelte:window
  {onpaste}
  {ondrop}
  ondragover={(e: DragEvent) => {
    if (bringsFiles(e)) e.preventDefault()
  }}
  onkeydowncapture={(e: KeyboardEvent) => {
    if (e.key !== 'Escape' || health.question || menu.at || !draft.adding) return
    // A form or a picker open inside closes itself first.
    if (e.target instanceof Element && e.target.closest('[data-escape]')) return
    e.preventDefault()
    back()
  }}
/>

<Sheet
  title={stored ? 'Edit this meal' : 'Log a meal'}
  size="medium"
  sheetClass="meal"
  scrimCloses={!stored && !draft.savable}
  onclose={close}
  onsubmit={() => {
    // In a form inside this one, it is that form's.
    const inner = document.activeElement?.closest('form')
    if (inner) return inner.requestSubmit()
    // A field kept on leaving it is left first, as a press on the button would.
    ;(document.activeElement as HTMLElement | null)?.blur()
    void save()
  }}
>
  {#if draft.stage === 'check' && !draft.adding}
    <MealCheck {draft} />
  {:else}
    <MealAsk {draft} onsave={() => void save()} onlogged={close} />
  {/if}

  {#snippet footer()}
    {#if stored && !draft.adding}
      <IconButton icon="more" label="More" menu onclick={more} />
    {/if}
    <span class="spacer"></span>
    {#if draft.adding}
      <button type="button" class="btn" onclick={back}>Back</button>
    {:else}
      <button
        type="button"
        class="btn"
        onclick={() => (draft.stage === 'looking' ? draft.cancel() : close())}>Cancel</button
      >
      <button
        type="button"
        class={['btn', toEstimate ? 'btn-outline' : 'btn-primary']}
        disabled={!draft.savable || draft.saving}
        onclick={() => void save()}
      >
        {draft.saving ? 'Saving…' : draft.stage === 'looking' ? 'Save now' : 'Save'}
      </button>
    {/if}
  {/snippet}
</Sheet>

<style>
  /* One height whatever is in it, so that the box doesn't move from under what
     is being typed as rows come and go. */
  :global(:root:not([data-phone]) .sheet.meal) {
    height: min(40rem, calc(100dvh - var(--sp-10)));
  }
</style>

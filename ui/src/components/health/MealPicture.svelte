<script lang="ts">
  // The meal's photo, small: the one just chosen, or the card of the one in
  // Files already. A format this webview can't draw is said by its name. It
  // holds the two file inputs, and over a list of foods it offers to add a
  // photo, and then the foods in it.

  import { api } from '../../lib/api'
  import type { MealDraft } from '../../lib/health/meal-draft.svelte'
  import { phone } from '../../lib/phone/phone.svelte'
  import type { FileEntry } from '../../lib/types'
  import FileCard from '../files/FileCard.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'

  interface Props {
    draft: MealDraft
    /** Shown only: nothing is taken off while it is being looked at. */
    fixed?: boolean
    /** Over a list of foods: offer a photo where there is none. */
    offer?: boolean
  }

  const { draft, fixed = false, offer = false }: Props = $props()

  let camera = $state<HTMLInputElement | null>(null)
  let library = $state<HTMLInputElement | null>(null)

  /** Ask for a photo. To be called from a press, or no picker opens. */
  export function pick(from: 'camera' | 'library') {
    const input = from === 'camera' ? camera : library
    input?.click()
  }

  function chosen(e: Event & { currentTarget: HTMLInputElement }) {
    const file = e.currentTarget.files?.[0]
    e.currentTarget.value = ''
    if (file) void draft.show(file)
  }

  const picture = $derived(draft.picture)
  /** The address that would not draw. */
  let broken = $state('')

  /** The entry of a photo that is only known by its id. */
  let entry = $state.raw<FileEntry | null>(null)
  const kept = $derived(picture && !picture.file ? picture.id : null)

  $effect(() => {
    const id = kept
    entry = null
    if (!id) return
    let gone = false
    api.getFile(id).then(
      (detail) => {
        if (!gone) entry = detail.file
      },
      () => {},
    )
    return () => {
      gone = true
    }
  })

  const remove = () => draft.removePicture()
</script>

<input class="hidden" type="file" accept="image/*" bind:this={library} onchange={chosen} />
<input
  class="hidden"
  type="file"
  accept="image/*"
  capture="environment"
  bind:this={camera}
  onchange={chosen}
/>

{#if picture}
  <div class="picture">
    {#if entry}
      <div class="card-wrap">
        <FileCard file={entry} onremove={fixed ? undefined : remove} />
      </div>
    {:else}
      {#if picture.url && picture.url !== broken}
        <img src={picture.url} alt="The meal" onerror={() => (broken = picture.url)} />
      {:else}
        <span class="named">
          <Icon name="image" size={16} />
          {picture.file?.name ?? 'A photo is kept with this meal.'}
        </span>
      {/if}
      {#if !fixed}
        <IconButton
          icon="close"
          label="Remove the photo"
          disabled={draft.saving}
          onclick={remove}
        />
      {/if}
    {/if}
  </div>
  {#if offer && picture.unread && draft.canEstimate}
    <div class="foods">
      <button
        type="button"
        class="btn btn-outline btn-sm"
        disabled={draft.revising || draft.saving}
        onclick={() => void draft.lookAtPicture()}
      >
        Add the foods in it
      </button>
      <span class="quiet">{draft.sends}</span>
    </div>
  {/if}
{:else if offer}
  {#if phone.on}
    <div class="photos">
      <button type="button" class="btn btn-outline" onclick={() => pick('camera')}>
        <Icon name="scan" size={15} /> Take a photo
      </button>
      <button type="button" class="btn btn-outline" onclick={() => pick('library')}>
        <Icon name="image" size={15} /> Choose a photo
      </button>
    </div>
  {:else}
    <button type="button" class="btn btn-outline btn-sm add" onclick={() => pick('library')}>
      <Icon name="image" size={14} /> Add a photo
    </button>
  {/if}
{/if}

<style>
  .hidden {
    display: none;
  }
  .add {
    align-self: flex-start;
  }
  .photos {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-2);
  }
  .foods {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .quiet {
    font-size: var(--text-xs);
    color: var(--fg-subtle);
  }
  .picture {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-2);
    min-width: 0;
  }
  img {
    display: block;
    max-width: 60%;
    max-height: 120px;
    border-radius: var(--radius);
  }
  .card-wrap {
    min-width: 0;
  }
  .named {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    overflow-wrap: anywhere;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  :global([data-phone]) .btn {
    min-height: 44px;
  }
</style>

<script lang="ts">
  // The meal's photo, small: the one just chosen, or the card of the one in
  // Files already. A format this webview can't draw is said by its name.

  import { api } from '../../lib/api'
  import type { MealDraft } from '../../lib/health/meal-draft.svelte'
  import type { FileEntry } from '../../lib/types'
  import FileCard from '../files/FileCard.svelte'
  import Icon from '../ui/Icon.svelte'
  import IconButton from '../ui/IconButton.svelte'

  interface Props {
    draft: MealDraft
    /** Shown only: nothing is taken off while it is being looked at. */
    fixed?: boolean
  }

  const { draft, fixed = false }: Props = $props()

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
{/if}

<style>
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
</style>

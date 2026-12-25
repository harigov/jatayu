<script lang="ts">
  // The videos a plain text links to, played under it: a task's notes, an
  // event's description, a goal's. Nothing at all when it links to none.
  //
  // `ask` is false for words somebody else wrote. An invitation should not
  // decide what YouTube is asked for before anybody has pressed Play.
  import { videosIn } from '../../lib/video/youtube'
  import VideoLink from './VideoLink.svelte'

  let { text, ask = true }: { text: string | null | undefined; ask?: boolean } = $props()

  const found = $derived(videosIn(text))
</script>

{#if found.length}
  <div class="videos">
    {#each found as at (at.id)}
      <VideoLink {at} {ask} alone={found.length === 1} />
    {/each}
  </div>
{/if}

<style>
  .videos {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr));
    align-items: start;
    gap: var(--sp-3);
    max-width: 720px;
    margin-top: var(--sp-2);
  }
</style>

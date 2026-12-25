<script lang="ts">
  // The player for a video somebody linked to. It asks what the video is the
  // first time it is drawn (`videoCards`); until that is known, or where
  // `ask` says not to, it is named by the words of the link.
  import { videoCards } from '../../lib/video/cards.svelte'
  import type { VideoAt } from '../../lib/video/youtube'
  import VideoCard from './VideoCard.svelte'

  let {
    at,
    title = '',
    ask = true,
    alone = true,
  }: { at: VideoAt; title?: string; ask?: boolean; alone?: boolean } = $props()

  const link = $derived(videoCards.of(at, title))

  $effect(() => {
    if (ask) void videoCards.ask(at)
  })
</script>

{#if link}<VideoCard {link} {alone} />{/if}

<script lang="ts">
  let { error }: { error: string | null | undefined } = $props()
</script>

{#if error}<p class="set-pad set-problem">The download failed: {error}</p>{/if}

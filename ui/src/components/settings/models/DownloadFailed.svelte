<script lang="ts">
  let { error }: { error: string | null | undefined } = $props()
</script>

{#if error}<p class="set-pad set-problem">Download failed. Try again. {error}</p>{/if}

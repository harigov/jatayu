<script module lang="ts">
  export { serverBadge }
</script>

{#snippet serverBadge()}<span class="server-badge">From your server</span>{/snippet}

<style>
  /* Whose the model is, when it is the server's: said next to the title, and
     the person's own choice below it overrides it. */
  .server-badge {
    font-size: var(--text-xs);
    font-weight: 400;
    color: var(--fg-subtle);
  }
</style>

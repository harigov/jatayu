<script module lang="ts">
  export { serverBadge }
</script>

{#snippet serverBadge()}<span class="server-badge">The server’s</span>{/snippet}

<style>
  /* Whose the model is, when it is the server's: said next to the title, and
     the person's own choice below it overrides it. */
  .server-badge {
    padding: 1px 7px;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
</style>

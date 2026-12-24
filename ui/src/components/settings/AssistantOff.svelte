<script lang="ts">
  // Said once at the top of what only works with the assistant on, while it is
  // switched off. Draws nothing otherwise.

  import { agent } from '../../lib/assistant/agent.svelte'
  import LinkRow from './LinkRow.svelte'
</script>

{#if agent.settings && !agent.settings.enabled}
  <div class="set-card set-notice">
    <LinkRow
      label="Assistant is off"
      hint="These settings take effect when you turn it on."
      tab="assistant"
    />
  </div>
{/if}

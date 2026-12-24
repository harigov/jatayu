<script lang="ts">
  // Said once at the top of what only works with the assistant on, while it is
  // switched off. Draws nothing otherwise.

  import { agent } from '../../lib/assistant/agent.svelte'
  import LinkRow from './LinkRow.svelte'
</script>

{#if agent.settings && !agent.settings.enabled}
  <div class="set-card set-notice">
    <LinkRow
      label="The assistant is off"
      hint="What is chosen here starts to matter once it is on."
      tab="assistant"
    />
  </div>
{/if}

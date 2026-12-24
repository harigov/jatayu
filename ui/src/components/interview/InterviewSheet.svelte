<script lang="ts">
  // "Help me write this", over the Assistant's settings: the interview and its
  // review in a sheet, with only the soul ticked, so a person who came for the
  // soul changes nothing else. What the sheet saved is told to `onapplied`, so
  // the panel behind can take it in rather than send a stale record over it.

  import Sheet from '../ui/Sheet.svelte'
  import type { Applied } from './apply'
  import InterviewFlow from './InterviewFlow.svelte'

  let {
    onclose,
    onapplied,
  }: {
    onclose: () => void
    onapplied: (results: Applied[]) => void
  } = $props()
</script>

<Sheet title="Help me write my assistant's soul" size="medium" {onclose} sheetClass="soul">
  <InterviewFlow mode="settings" {onapplied} ondone={onclose} oncancel={onclose} />
</Sheet>

<style>
  /* The action row stays in reach at the foot of a phone's screen, over what
     scrolls under it. */
  :global([data-phone] .soul .save-row) {
    position: sticky;
    bottom: calc(var(--sp-4) * -1);
    padding-block: var(--sp-2);
    background: var(--float);
  }
</style>

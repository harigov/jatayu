<script lang="ts">
  // The interview and its review in a sheet. From Jatayu's own settings only
  // the way it speaks is ticked, so a person who came for that changes nothing
  // else; from Home ("Tell Jatayu more about you") everything is. What the
  // sheet saved is told to `onapplied`, so the panel behind can take it in
  // rather than send a stale record over it.

  import { phone } from '../../lib/phone/phone.svelte'
  import Sheet from '../ui/Sheet.svelte'
  import type { Applied } from './apply'
  import InterviewFlow from './InterviewFlow.svelte'

  let {
    mode = 'settings',
    onclose,
    onapplied,
  }: {
    mode?: 'wizard' | 'settings'
    onclose: () => void
    onapplied: (results: Applied[]) => void
  } = $props()
</script>

<Sheet
  title={mode === 'wizard' ? 'Tell Jatayu more about you' : 'How Jatayu should be with you'}
  size="medium"
  {onclose}
  sheetClass="soul"
  scrimCloses={!phone.on}
>
  <InterviewFlow {mode} {onapplied} ondone={onclose} oncancel={onclose} />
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

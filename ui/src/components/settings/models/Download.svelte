<!-- What a model on this computer can be told to do: fetch it, stop, time it,
     throw it away. -->
<script lang="ts">
  import { humanBytes } from '../../../lib/format'
  import type { ModelsDraft } from '../../../lib/models/models-draft.svelte'
  import type { LocalModelInfo } from '../../../lib/types'
  import Meter from '../../ui/Meter.svelte'

  let {
    form,
    info,
    cancel,
    remove,
    get,
    check,
  }: {
    form: ModelsDraft
    info: LocalModelInfo | undefined
    cancel: () => Promise<void>
    remove: () => Promise<void>
    get: () => Promise<void>
    check?: { busy: boolean; run: () => Promise<void> }
  } = $props()
</script>

{#if info?.progress}
  <div class="progress">
    <Meter
      label="Downloading"
      value={info.progress.done / info.progress.total}
      note={`${humanBytes(info.progress.done)} of ${humanBytes(info.progress.total)}`}
    />
    <button class="btn btn-sm" onclick={() => void form.onLocal(cancel)}>Cancel</button>
  </div>
{:else if info?.installed}
  {#if check}
    <button class="btn btn-sm" disabled={check.busy} onclick={() => void check.run()}>
      {check.busy ? 'Checking…' : 'Check speed'}
    </button>
  {/if}
  <button class="btn btn-sm btn-ghost-danger" onclick={() => void form.onLocal(remove)}
    >Delete</button
  >
{:else}
  <button class="btn btn-sm btn-outline" onclick={() => void form.onLocal(get)}>Download</button>
{/if}

<style>
  .progress {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 14rem;
  }
</style>

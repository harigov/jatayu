<!-- The kit, wherever speech is chosen: for the vault, or for this device alone. -->
<script lang="ts">
  import { humanBytes } from '../../../lib/format'
  import type { ModelsDraft } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import SettingRow from '../SettingRow.svelte'
  import Download from './Download.svelte'
  import DownloadFailed from './DownloadFailed.svelte'

  let { form }: { form: ModelsDraft } = $props()

  const speechKit = $derived(models.speech.find((m) => m.id === 'speechKit'))
</script>

{#if speechKit}
  {@const kit = speechKit}
  <div>
    <SettingRow
      label="Speech kit"
      hint={`${kit.description} · ${humanBytes(kit.bytes)}`}
      info="Needed for any speech model. It finds the talking in a recording and tells voices apart."
    >
      <Download
        {form}
        info={kit}
        cancel={() => models.cancelSpeech(kit.id)}
        remove={() => models.deleteSpeech(kit.id)}
        get={() => models.downloadSpeech(kit.id)}
      />
    </SettingRow>
    <DownloadFailed error={kit.error} />
  </div>
{/if}

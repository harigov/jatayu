<script lang="ts">
  // A restore left files out of this vault, so no backup is made until the
  // person has seen which: later copies would not hold them, and the older
  // ones that do are deleted in time.

  import { errorMessage } from '../../../lib/errors'
  import { sentence } from '../../../lib/settings/backup'
  import { backup } from '../../../lib/settings/backup.svelte'
  import type { RestoredProblem } from '../../../lib/types'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import LeftOut from './LeftOut.svelte'

  let { files }: { files: RestoredProblem[] } = $props()

  let busy = $state(false)
  let problem = $state<string | null>(null)

  async function carryOn() {
    busy = true
    problem = null
    try {
      await backup.carryOn()
    } catch (e) {
      problem = sentence(errorMessage(e))
    } finally {
      busy = false
    }
  }
</script>

<SettingsSection title="Files not restored">
  <div class="set-pad"><LeftOut skipped={files} /></div>
  <SettingRow
    label="Backups are waiting"
    hint="New copies won’t hold these files, and older copies are deleted in time. If you need one, restore an older copy first."
  />
  <div class="set-pad">
    <button type="button" class="btn btn-outline" disabled={busy} onclick={() => void carryOn()}
      >Carry on backing up</button
    >
  </div>
  {#if problem}<p class="set-pad set-problem">{problem}</p>{/if}
</SettingsSection>

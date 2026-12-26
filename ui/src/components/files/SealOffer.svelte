<script lang="ts">
  // For the journal and the notes of a vault with a password that left their
  // photos and files as ordinary files in the folder: offered once, until it
  // is taken up or put away.

  import { files } from '../../lib/files/files.svelte'
  import { LEAVES_FOLDER, stillPlain } from '../../lib/files/offers'
  import { onboarding } from '../../lib/onboarding/onboarding.svelte'
  import { app } from '../../lib/state.svelte'
  import FilesOffer from './FilesOffer.svelte'

  let { origin }: { origin: 'journal' | 'notes' } = $props()

  void files.refreshStatus()

  const id = $derived(`seal-${origin}`)
  const count = $derived(files.status?.plain?.[origin].present ?? 0)
  const show = $derived(
    app.status?.encrypted === true &&
      !files.sealsEverything &&
      files.settings !== null &&
      !files.settings.encrypted.includes(origin) &&
      count > 0 &&
      !onboarding.progress.done.includes(id),
  )

  async function encrypt() {
    await files.sealOrigins([origin])
    // Kept only when it took: a folder that couldn’t be reached is asked
    // about again.
    if (files.settings?.encrypted.includes(origin)) await onboarding.tookUp(id)
  }
</script>

{#if show}
  <FilesOffer
    title={stillPlain(count, origin)}
    text={LEAVES_FOLDER}
    yes="Encrypt them"
    onyes={encrypt}
    onno={() => onboarding.tookUp(id)}
  />
{/if}

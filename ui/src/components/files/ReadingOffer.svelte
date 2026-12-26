<script lang="ts">
  // Files asks once whether pictures and recordings should be read, in a vault
  // that was made with both off. Either answer is kept
  // (`FilesSettings.readingAsked`), so it is not asked again.

  import { mobileShell } from '../../lib/api'
  import { files } from '../../lib/files/files.svelte'
  import { readingOffer, whereHere } from '../../lib/files/offers'
  import { app } from '../../lib/state.svelte'
  import FilesOffer from './FilesOffer.svelte'

  const offer = $derived(
    files.settings && !files.settings.readingAsked
      ? readingOffer(
          files.status?.readers,
          files.status?.unread,
          whereHere(mobileShell && !app.remote, files.local),
        )
      : null,
  )

  /** `on` switches on what something is set up to read, and no more. */
  function answer(on: boolean) {
    const settings = files.settings
    if (!settings || !offer) return
    void files.saveSettings({
      ...$state.snapshot(settings),
      readingAsked: true,
      ...(on && offer.pictures ? { describePictures: true } : {}),
      ...(on && offer.recordings ? { transcribeRecordings: true } : {}),
    })
  }
</script>

{#if offer}
  <FilesOffer
    title="Find pictures and recordings by what is in them?"
    text={offer.body}
    yes="Turn on"
    onyes={() => answer(true)}
    onno={() => answer(false)}
  />
{/if}

<script lang="ts">
  // Names and words the speech model is to spell right. Kept with the meeting
  // settings, which is where they were first asked for, but read by anything
  // that listens, so they are edited under Speech.

  import { api } from '../../../lib/api'
  import { errorMessage, handle, isLocked } from '../../../lib/errors'
  import { meetings } from '../../../lib/meetings/meetings.svelte'
  import { app } from '../../../lib/state.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import TextRow from '../TextRow.svelte'

  const shown = $derived(meetings.supported && app.canShow('notes'))
  $effect(() => {
    if (shown) void meetings.reload()
  })

  const text = $derived(meetings.view?.settings.vocabulary.join('\n'))
  let said = $state<string | null>(null)
  let error = $state<string | null>(null)
  /** One write after another, so an older one cannot land last. */
  let queue: Promise<void> = Promise.resolve()

  function save(typed: string) {
    said = null
    error = null
    queue = queue.then(async () => {
      try {
        // Read again first: only this field is being changed, and the rest
        // may have been changed elsewhere since the page was opened.
        const { settings } = await api.meetingSettings()
        await meetings.save({ ...settings, vocabulary: typed.split('\n') })
        said = 'Saved.'
      } catch (e) {
        if (isLocked(e)) await handle(e)
        else error = errorMessage(e)
      }
    })
  }
</script>

{#if shown && text !== undefined}
  <SettingsSection
    title="Words to spell right"
    info="Told to the speech model and the note writer in every meeting, with the names on the invite, and used to correct near misses. Talking to the assistant and voice typing use them too."
  >
    <TextRow
      label="Names and words to spell right"
      hint="One per line. They are sent to whichever model listens or writes the notes."
      lines={4}
      value={text}
      placeholder="One per line: product names, acronyms, people"
      onchange={save}
    />
    {#if said}<p class="set-pad" role="status">{said}</p>{/if}
    {#if error}<p class="set-pad set-problem" role="alert">{error}</p>{/if}
  </SettingsSection>
{/if}

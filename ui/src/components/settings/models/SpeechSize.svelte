<!-- One press for a speech model and a voice that go together, and one for
     whatever they still need. The rules are `lib/models/speech-size.ts`. -->
<script lang="ts">
  import { humanBytes } from '../../../lib/format'
  import { LOCAL_RECOGNISERS } from '../../../lib/meetings/meetings-format'
  import { LOCAL_VOICES, speaksLanguage } from '../../../lib/models/local-voices'
  import type { ModelsDraft } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import {
    atSize,
    sizeOf,
    sizesFor,
    stillToDownload,
    type SpeechSize,
  } from '../../../lib/models/speech-size'
  import { app } from '../../../lib/state.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import DownloadFailed from './DownloadFailed.svelte'

  let { form }: { form: ModelsDraft } = $props()
  // The pane draws a tab only once there is a draft.
  const draft = $derived(form.draft!)

  /** The computer a model "here" runs on: the one with the vault. */
  const computer = $derived(models.runsOn(app.elsewhere ?? 'this computer'))

  const offered = $derived(sizesFor(draft.speech?.language, models.speech, models.voiceModels))
  const size = $derived(sizeOf(offered, draft))
  const missing = $derived(size ? stillToDownload(draft, models.speech, models.voiceModels) : [])
  const voiceMissing = $derived(
    missing.filter((m) => models.voiceModels.some((v) => v.id === m.id)),
  )

  const hint = $derived.by(() => {
    const s = draft.voice?.synthesiser
    if (!size || s?.type !== 'local') {
      return `One press picks a speech model and a voice for ${computer}.`
    }
    const hears = LOCAL_RECOGNISERS.find((m) => m.id === size.hears)?.name
    const voice = LOCAL_VOICES[s.voice].name
    const mute = speaksLanguage(s.voice, draft.speech?.language)
      ? ''
      : ` ${voice} can’t speak your speech language.`
    return `${hears} and ${voice}. ${size.needs}${mute}`
  })

  /** "Speech kit, Cohere Transcribe and Maya2 · 1.5 GB" */
  const needed = $derived.by(() => {
    // A TinyASR pack is named by its languages alone.
    const names = missing.map((m) => (m.languageCodes ? `TinyASR for ${m.name}` : m.name))
    const last = names.pop()
    const said = names.length ? `${names.join(', ')} and ${last}` : last
    return `${said} · ${humanBytes(missing.reduce((sum, m) => sum + m.bytes, 0))}`
  })

  const downloading = $derived(missing.every((m) => m.progress))

  function pick(id: SpeechSize) {
    const next = atSize(
      offered.find((s) => s.id === id)!,
      draft,
    )
    draft.speech = next.speech
    draft.voice = next.voice
  }

  async function download() {
    // Read now: the list changes as each one starts.
    const wanted = missing.filter((m) => !m.progress)
    const voices = new Set(models.voiceModels.map((m) => m.id))
    await form.onLocal(async () => {
      for (const m of wanted) {
        if (voices.has(m.id)) await models.downloadVoice(m.id)
        else await models.downloadSpeech(m.id)
      }
    })
  }
</script>

{#if models.localSpeech && models.localVoice && offered.length > 1}
  <SettingsSection title="Speech and voice together">
    <ChoiceRow
      label="Size"
      {hint}
      info="Medium and Large want a graphics card or a Mac with an Apple chip. You can change either one below, or under Voice."
      value={size?.id ?? null}
      disabled={!form.canMove}
      options={offered.map((s) => ({ value: s.id, label: s.label }))}
      onchange={(v: SpeechSize | null) => v && pick(v)}
    />
    {#if missing.length > 0}
      <ActionRow
        label="What it needs"
        hint={needed}
        button={downloading ? 'Downloading…' : 'Download'}
        busy={downloading}
        onclick={download}
      />
      <!-- The speech model's own failures show on its rows below. -->
      {#each voiceMissing as m (m.id)}<DownloadFailed error={m.error} />{/each}
    {/if}
  </SettingsSection>
{/if}

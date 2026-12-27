<script lang="ts">
  // The microphone: hearing only the person's voice, taking other voices out
  // of it, and the stronger noise filter -- this computer's, kept by the
  // shell. The two filters' models download here rather than under Models:
  // they are this tab's and nothing else's, and they run on this computer
  // whichever one holds the vault, so the shell fetches them.
  //
  // Mounted whether or not its tab is open, so that a recording under way is
  // still known about on coming back to it.

  import { api } from '../../../lib/api'
  import { errorMessage } from '../../../lib/errors'
  import { humanBytes } from '../../../lib/format'
  import type { LocalModelInfo, MicrophoneSettings, VoiceCheck } from '../../../lib/types'
  import Meter from '../../ui/Meter.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  let {
    shown,
    there = $bindable(false),
  }: {
    /** Its tab is the one open. */
    shown: boolean
    /** Said back to the page: there is a shell that answers for the microphone. */
    there?: boolean
  } = $props()

  type Card = 'voice' | 'noise'

  let mic = $state<MicrophoneSettings | null>(null)
  /** What last happened, said in the card it happened in. */
  let notice = $state<{ card: Card; text: string } | null>(null)
  let busy = $state(false)
  let recordingVoice = $state(false)

  void api
    .microphoneSettings()
    .then((s) => {
      mic = s
      there = true
    })
    .catch(() => (mic = null))

  const VOICE_CHECKS: { value: VoiceCheck; label: string }[] = [
    { value: 'lenient', label: 'Lenient' },
    { value: 'balanced', label: 'Balanced' },
    { value: 'strict', label: 'Strict' },
  ]

  const isolationModel = $derived(mic?.models.find((m) => m.id === 'voiceIsolation'))
  const noiseModel = $derived(mic?.models.find((m) => m.id === 'noiseFilter'))

  // Nothing says how far a download has got but asking again.
  const downloading = $derived(!!mic?.models.some((m) => m.progress))
  $effect(() => {
    if (!downloading) return
    const timer = setInterval(() => {
      void api
        .microphoneSettings()
        .then((s) => (mic = s))
        .catch(() => {})
    }, 1000)
    return () => clearInterval(timer)
  })

  async function model(card: Card, id: string, action: 'download' | 'cancel' | 'delete') {
    try {
      mic = await api.microphoneModel(id, action)
    } catch (e) {
      notice = { card, text: errorMessage(e) }
    }
  }

  async function saveMic(
    card: Card,
    change: {
      onlyMyVoice?: boolean
      strictness?: VoiceCheck
      isolateVoice?: boolean
      strongNoiseFilter?: boolean
    },
  ) {
    notice = null
    busy = true
    try {
      mic = await api.setMicrophoneSettings(
        change.onlyMyVoice ?? null,
        change.strictness ?? null,
        change.isolateVoice ?? null,
        change.strongNoiseFilter ?? null,
      )
    } catch (e) {
      notice = { card, text: errorMessage(e) }
    } finally {
      busy = false
    }
  }

  /** Record twenty seconds of the person: their voiceprint, and the sample
   *  of their voice that taking other voices out needs. */
  async function recordVoice() {
    notice = null
    recordingVoice = true
    try {
      await api.voiceEnrol(20)
      mic = await api.microphoneSettings()
      notice = { card: 'voice', text: 'Recorded.' }
    } catch (e) {
      notice = { card: 'voice', text: errorMessage(e) }
    } finally {
      recordingVoice = false
    }
  }

  /** What the voice row says about the recording there is. */
  function voiceStatus(m: MicrophoneSettings): string {
    if (!m.voiceRecorded) {
      return 'Not recorded yet. Talk for 20 seconds, alone, into your usual microphone.'
    }
    if (!m.voiceSample) {
      return 'Record your voice again to use Remove other voices.'
    }
    return 'Recorded. Record again if you change microphones or rooms.'
  }

  /** Why a filter that is ticked is not running, if anything is missing. */
  function isolationMissing(
    m: MicrophoneSettings,
    model: LocalModelInfo | undefined,
  ): string | null {
    if (!m.isolateVoice) return null
    if (!m.voiceSample) return 'Waiting for a recording of your voice.'
    if (!model?.installed) return 'Waiting for the download below.'
    return null
  }
</script>

{#snippet modelRow(card: Card, m: LocalModelInfo)}
  <SettingRow
    label={m.name.replace(/\s*\(.*\)$/, '')}
    hint={`${humanBytes(m.bytes)} · ${m.installed ? 'Downloaded' : 'Not downloaded'}`}
    child
  >
    {#if m.progress}
      <div class="progress">
        <Meter
          label="Downloading"
          value={m.progress.done / m.progress.total}
          note={`${humanBytes(m.progress.done)} of ${humanBytes(m.progress.total)}`}
        />
      </div>
      <button class="btn btn-outline" onclick={() => void model(card, m.id, 'cancel')}>
        Cancel
      </button>
    {:else if m.installed}
      <button class="btn btn-outline" onclick={() => void model(card, m.id, 'delete')}>
        Delete
      </button>
    {:else}
      <button class="btn btn-outline" onclick={() => void model(card, m.id, 'download')}>
        Download
      </button>
    {/if}
  </SettingRow>
  {#if m.error}<p class="set-pad set-problem">Download failed. Try again. {m.error}</p>{/if}
{/snippet}

{#snippet said(card: Card)}
  {#if notice?.card === card}<p class="set-pad" role="status">{notice.text}</p>{/if}
{/snippet}

{#if shown && mic}
  <SettingsSection
    title="Your voice"
    info="These filters affect voice typing, dictation and talking to Jatayu. Meeting recordings keep every voice."
  >
    <ActionRow
      label="Voice recording"
      hint={voiceStatus(mic)}
      button={recordingVoice
        ? 'Recording… keep talking'
        : mic.voiceRecorded
          ? 'Record again (20s)'
          : 'Record my voice (20s)'}
      disabled={recordingVoice || busy}
      onclick={recordVoice}
    />
    <SwitchRow
      label="Only listen to my voice"
      hint={mic.onlyMyVoice && !mic.voiceRecorded
        ? 'Waiting for a recording of your voice.'
        : 'Leaves out other people and the television.'}
      info="Compares what it hears with your voice first. Very short words like “yes” always get through."
      checked={mic.onlyMyVoice}
      disabled={busy || (!mic.voiceRecorded && !mic.onlyMyVoice)}
      onchange={(on: boolean) => saveMic('voice', { onlyMyVoice: on })}
    />
    {#if mic.onlyMyVoice}
      <ChoiceRow
        label="How strict"
        hint="Lenient if it misses you; strict if others get through."
        value={mic.strictness}
        options={VOICE_CHECKS}
        disabled={busy}
        child
        onchange={(strictness: VoiceCheck) => saveMic('voice', { strictness })}
      />
    {/if}
    <SwitchRow
      label="Remove other voices"
      hint={isolationMissing(mic, isolationModel) ??
        'Removes people talking over you. Runs on this computer.'}
      info="For TV or chatter while you’re quiet, also turn on “Only listen to my voice”. This can change the odd word."
      checked={mic.isolateVoice}
      disabled={busy}
      onchange={(on: boolean) => saveMic('voice', { isolateVoice: on })}
    />
    {#if isolationModel}
      {@render modelRow('voice', isolationModel)}
    {/if}
    {@render said('voice')}
  </SettingsSection>

  <SettingsSection title="Background noise">
    <SwitchRow
      label="Stronger noise filter"
      hint={mic.strongNoiseFilter && !noiseModel?.installed
        ? 'Waiting for the download below.'
        : 'For noisy rooms. In a quiet one it can change the odd word.'}
      info="Removes changing noise, like dishes or typing."
      checked={mic.strongNoiseFilter}
      disabled={busy}
      onchange={(on: boolean) => saveMic('noise', { strongNoiseFilter: on })}
    />
    {#if noiseModel}
      {@render modelRow('noise', noiseModel)}
    {/if}
    {#if mic.problem}<p class="set-pad set-problem">{mic.problem}</p>{/if}
    {@render said('noise')}
  </SettingsSection>
{/if}

<style>
  .progress {
    width: 12rem;
    max-width: 100%;
  }
</style>

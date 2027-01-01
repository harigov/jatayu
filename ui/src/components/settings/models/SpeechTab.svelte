<script lang="ts">
  import { speechEndpointOf, speechProviderLabel } from '../../../lib/accounts/accounts'
  import { HOME_NETWORK_NOTE, isHomeHttp, needsNoKey } from '../../../lib/models/address'
  import { humanBytes } from '../../../lib/format'
  import { LOCAL_RECOGNISERS } from '../../../lib/meetings/meetings-format'
  import {
    namesAt,
    onDevice,
    sharedNote,
    type ModelsDraft,
  } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import { packsToShow, tinyLanguages } from '../../../lib/models/tiny-asr'
  import { app } from '../../../lib/state.svelte'
  import type { LocalModelInfo, TranscriberConfig } from '../../../lib/types'
  import DeviceSpeechCard from '../parts/DeviceSpeechCard.svelte'
  import SpeechWords from '../parts/SpeechWords.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import PickRow from '../PickRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import TextRow from '../TextRow.svelte'
  import CardKey from './CardKey.svelte'
  import Download from './Download.svelte'
  import DownloadFailed from './DownloadFailed.svelte'
  import NameRow from './NameRow.svelte'
  import { serverBadge } from './ServerBadge.svelte'
  import SpeechKitRow from './SpeechKitRow.svelte'
  import SpeechSize from './SpeechSize.svelte'

  let { form }: { form: ModelsDraft } = $props()
  // The pane draws a tab only once there is a draft.
  const draft = $derived(form.draft!)
  const speechTiming = $derived(form.speechTiming)
  const speechTimed = $derived(form.speechTimed)
  const testingSpeech = $derived(form.testingSpeech)
  const device = $derived(app.vaultPlaceShort)
  const speechTested = $derived(form.speechTested)

  /** The computer a model "here" runs on: the one with the vault. */
  const computer = $derived(app.elsewhere ?? 'this computer')
  /** Where a downloaded model runs: there, or on a model server. */
  const local = $derived(models.runsOn(computer))

  /**
   * Turning the speech model on and off. On starts at a recogniser on this
   * computer where this copy can run one -- nothing is downloaded until
   * somebody presses Download, and nothing is sent anywhere -- and at OpenAI
   * where it cannot, with the model left for somebody to name: the model
   * field offers names, it does not pick one.
   */
  function toggleSpeech(on: boolean) {
    if (!draft) return
    draft.speech = !on
      ? null
      : {
          transcriber: models.localSpeech
            ? { type: 'local', model: 'parakeetV3' }
            : { type: 'openAi', model: '' },
          language: null,
        }
  }

  /** Choosing where speech becomes text. The language stays: it is about
   *  what is said, not who listens. Choosing the one already chosen keeps
   *  what was typed under it. */
  function chooseTranscriber(kind: Exclude<TranscriberConfig['type'], 'builtin'>) {
    if (!draft?.speech || draft.speech.transcriber.type === kind) return
    draft.speech.transcriber =
      kind === 'local'
        ? { type: 'local', model: 'parakeetV3' }
        : kind === 'compatible'
          ? { type: 'compatible', baseUrl: '', model: '' }
          : { type: kind, model: '' }
  }

  const SPEECH_CHOICES: { kind: Exclude<TranscriberConfig['type'], 'builtin'>; label: string }[] = [
    { kind: 'openAi', label: 'OpenAI' },
    { kind: 'google', label: 'Google' },
    { kind: 'compatible', label: 'Compatible server' },
  ]

  function speechInfo(id: string): LocalModelInfo | undefined {
    return models.speech.find((m) => m.id === id)
  }

  /** Where the speech card points as saved -- what its key commands act on. */
  const savedSpeechEndpoint = $derived(
    models.settings?.speech ? speechEndpointOf(models.settings.speech.transcriber) : null,
  )

  /** The speech card as drafted differs from what is saved -- and Test tries
   *  what is saved. */
  const speechUnsaved = $derived(
    JSON.stringify(draft?.speech ?? null) !== JSON.stringify(models.settings?.speech ?? null),
  )
</script>

<!-- The kit is for a recogniser of Jatayu's own, which this copy may not run. -->
{#snippet speechKitRow()}
  {#if models.localSpeech}<SpeechKitRow {form} />{/if}
{/snippet}

<SpeechSize {form} />

<SettingsSection
  title="Speech to text"
  info="Meeting notes, voice typing and talking to Jatayu all use this. Silence is cut from a recorded call on {app.vaultPlace} before it’s transcribed."
  aside={models.serverOwns('speech') ? serverBadge : undefined}
>
  <SwitchRow
    label="Use a speech model"
    disabled={!form.canMove}
    hint={draft.speech
      ? null
      : app.vaultOnThisPhone
        ? 'Until you choose, this phone’s own speech is used.'
        : 'Off: nothing turns speech into text, so meeting notes can’t be turned on.'}
    checked={draft.speech != null}
    onchange={(on: boolean) => toggleSpeech(on)}
  />
  {#if draft.speech}
    {@const speech = draft.speech}
    {@const t = speech.transcriber}
    {@const endpoint = speechEndpointOf(t)}
    {@const keyed = endpoint != null && models.hasKeyAt(endpoint)}
    {@const shared = form.cardsAt(endpoint, 'Speech')}
    {@const needsKey =
      t.type === 'openAi' ||
      t.type === 'google' ||
      (t.type === 'compatible' && !!endpoint && !needsNoKey(endpoint))}
    {@const home = t.type === 'compatible' && isHomeHttp(endpoint)}

    {@render speechKitRow()}

    <ChoiceRow
      label="Where your speech is turned into text"
      hint={t.type === 'local'
        ? models.onModelServer
          ? 'Audio from calls and voice typing is sent to your model server and nowhere else.'
          : app.elsewhere
            ? `Runs on ${app.elsewhere}.`
            : `Runs on ${device}, so a call never leaves it.`
        : needsKey
          ? `Audio from calls and voice typing is sent to ${speechProviderLabel(t, device)}.`
          : home
            ? HOME_NETWORK_NOTE
            : endpoint
              ? `Audio stays on ${computer}, because the server runs ${app.elsewhere ? 'there' : 'here'}.`
              : null}
      value={t.type}
      disabled={!form.canMove}
      options={[
        ...(models.localSpeech || t.type === 'local'
          ? [{ value: 'local' as const, label: `On ${local}` }]
          : []),
        ...SPEECH_CHOICES.map((c) => ({ value: c.kind, label: c.label })),
      ]}
      onchange={(v: TranscriberConfig['type']) => v !== 'builtin' && chooseTranscriber(v)}
    />

    {#if t.type === 'local'}
      {#if !models.localSpeech}
        <p class="set-pad">
          This version of Jatayu can’t transcribe on {local}. Choose a provider above.
        </p>
      {/if}
      <div role="radiogroup" aria-label="Speech model on {local}" class="set-rows">
        {#each LOCAL_RECOGNISERS.filter((m) => !m.llama || models.localDecisions || t.model === m.id) as m (m.id)}
          {@const info = speechInfo(m.id)}
          <div>
            <PickRow
              group="speech-model"
              label={m.name}
              hint={`${m.blurb}${info ? ` · ${humanBytes(info.bytes)}` : ''}${speechTimed[m.id] ? `. ${speechTimed[m.id]}` : ''}`}
              picked={t.model === m.id}
              onpick={() => (speech.transcriber = { type: 'local', model: m.id })}
            >
              <!-- TinyASR is downloaded by the language, under the menu below. -->
              {#if m.id !== 'tinyAsr'}
                <Download
                  {form}
                  {info}
                  cancel={() => models.cancelSpeech(m.id)}
                  remove={() => models.deleteSpeech(m.id)}
                  get={() => models.downloadSpeech(m.id)}
                  check={{ busy: speechTiming === m.id, run: () => form.checkSpeechSpeed(m.id) }}
                />
              {/if}
            </PickRow>
            <DownloadFailed error={info?.error} />
          </div>
        {/each}
      </div>
      <p class="set-pad">Download both the model and the speech kit to start.</p>
    {:else if t.type === 'openAi'}
      <NameRow
        id="model-speech"
        value={t.model}
        placeholder="gpt-4o-transcribe-diarize"
        names={namesAt('transcription', endpoint, [
          'gpt-4o-transcribe-diarize',
          'gpt-4o-transcribe',
        ])}
        set={(v: string) => (t.model = v)}
      />
    {:else if t.type === 'google'}
      <NameRow
        id="model-speech"
        value={t.model}
        placeholder="gemini-2.5-flash"
        names={namesAt('transcription', endpoint, ['gemini-2.5-flash'])}
        set={(v: string) => (t.model = v)}
      />
    {:else if t.type === 'compatible'}
      <NameRow
        id="model-speech"
        value={t.model}
        placeholder="whisper-1"
        names={namesAt('transcription', endpoint)}
        set={(v: string) => (t.model = v)}
      />
    {/if}

    {#if t.type !== 'local'}
      <CardKey
        {form}
        card="speech"
        address={endpoint}
        hint={!keyed && needsKey && shared.length
          ? `One key serves Speech and ${shared.join(' and ')}.`
          : null}
        stored={keyed}
        storedNote={sharedNote(speechProviderLabel(t, device), shared)}
        placeholder={needsKey
          ? 'Paste your API key'
          : home
            ? 'Only if your server asks for one'
            : `Not needed for a server on ${computer}`}
        removable={savedSpeechEndpoint === endpoint}
      />
    {/if}

    {#if t.type === 'local' && t.model === 'tinyAsr'}
      <ChoiceRow
        label="Language"
        hint="TinyASR hears one language at a time."
        value={speech.language ?? ''}
        options={tinyLanguages(models.speech, speech.language)}
        onchange={(v: string) => (speech.language = v || null)}
      />
      {#each packsToShow(models.speech, speech.language) as pack (pack.id)}
        <div>
          <SettingRow label={pack.name} hint={humanBytes(pack.bytes)}>
            <Download
              {form}
              info={pack}
              cancel={() => models.cancelSpeech(pack.id)}
              remove={() => models.deleteSpeech(pack.id)}
              get={() => models.downloadSpeech(pack.id)}
            />
          </SettingRow>
          <DownloadFailed error={pack.error} />
        </div>
      {:else}
        <p class="set-pad">
          {speech.language
            ? 'TinyASR doesn’t know this language. Choose another, or another speech model.'
            : 'Choose a language to download it.'}
        </p>
      {/each}
    {:else}
      <TextRow
        label="Language"
        hint="A code such as en or de. Leave empty to detect it."
        value={speech.language ?? ''}
        placeholder="Detect automatically"
        oninput={(v: string) => (speech.language = v.trim() || null)}
      />
    {/if}

    <SettingRow label="Test the speech model" hint="Uses your saved settings.">
      <button
        class="btn btn-sm btn-outline"
        disabled={testingSpeech || !models.settings?.speech}
        onclick={() => void form.testSpeech()}
      >
        {testingSpeech ? 'Testing…' : 'Test'}
      </button>
    </SettingRow>
    {#if speechTested}
      <p class="set-pad" role="status">{speechTested}</p>
    {:else if speechUnsaved}
      <p class="set-pad" role="status">Save first, then test.</p>
    {/if}
    {#if t.type === 'compatible'}
      <Advanced open>
        <TextRow
          label="Server address"
          hint="A server that works like OpenAI’s transcription."
          info="For example whisper.cpp’s server, Speaches, or OpenRouter. Through OpenRouter, Jatayu can’t ask for providers that don’t collect your data."
          value={t.baseUrl}
          disabled={!form.canMove}
          placeholder="http://localhost:8000/v1"
          oninput={(v: string) => (t.baseUrl = v.trim())}
        />
      </Advanced>
    {/if}
  {/if}
</SettingsSection>
{#if onDevice}
  <DeviceSpeechCard kind="speech" kit={draft.speech ? undefined : speechKitRow} />
{/if}
<SpeechWords />

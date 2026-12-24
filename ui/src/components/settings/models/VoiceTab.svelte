<script lang="ts">
  import { voiceEndpointOf, voiceProviderLabel } from '../../../lib/accounts/accounts'
  import { isLoopback } from '../../../lib/assistant/agent'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { humanBytes } from '../../../lib/format'
  import { GOOGLE_VOICES, LOCAL_VOICES } from '../../../lib/models/local-voices'
  import {
    namesAt,
    onDevice,
    sharedNote,
    voicesAt,
    type ModelsDraft,
  } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import type { LocalVoice, SynthesiserConfig } from '../../../lib/types'
  import DeviceSpeechCard from '../parts/DeviceSpeechCard.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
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

  let {
    form,
    onspeech,
  }: {
    form: ModelsDraft
    /** Show the Speech tab. */
    onspeech: () => void
  } = $props()
  // The pane draws a tab only once there is a draft.
  const draft = $derived(form.draft!)
  const tryingVoice = $derived(form.tryingVoice)
  const voiceTried = $derived(form.voiceTried)
  const sayBusy = $derived(form.sayBusy)
  const sayError = $derived(form.sayError)

  /**
   * Turning the voice on and off. On starts at Phonon on this computer
   * where this copy can run it -- nothing is downloaded until somebody presses
   * Download -- and at OpenAI where it cannot.
   */
  function toggleVoice(on: boolean) {
    if (!draft) return
    draft.voice = !on
      ? null
      : {
          synthesiser: models.localVoice
            ? localVoice('phonon')
            : { type: 'openAi', model: 'gpt-4o-mini-tts', voice: 'alloy' },
          speed: 1,
        }
  }

  /** A voice on this computer, at the speaker it starts at --
   *  `LocalVoice::default_speaker`. */
  function localVoice(voice: LocalVoice): SynthesiserConfig {
    return { type: 'local', voice, speaker: LOCAL_VOICES[voice].defaultSpeaker }
  }

  /** Choosing where the voice is made. The speed stays: it is about how it
   *  is heard, not who makes it. Choosing the one already chosen keeps what
   *  was typed under it. */
  function chooseSynthesiser(kind: Exclude<SynthesiserConfig['type'], 'builtin'>) {
    if (!draft?.voice || draft.voice.synthesiser.type === kind) return
    draft.voice.synthesiser =
      kind === 'local'
        ? localVoice('phonon')
        : kind === 'compatible'
          ? { type: 'compatible', baseUrl: '', model: '', voice: '' }
          : kind === 'google'
            ? { type: 'google', model: 'gemini-3.8-flash-tts', voice: 'Kore' }
            : { type: 'openAi', model: 'gpt-4o-mini-tts', voice: 'alloy' }
  }

  const VOICE_CHOICES: { kind: Exclude<SynthesiserConfig['type'], 'builtin'>; label: string }[] = [
    { kind: 'openAi', label: 'OpenAI' },
    { kind: 'google', label: 'Google' },
    { kind: 'compatible', label: 'Compatible server' },
  ]

  /** Whether the speech model is told a language other than English -- one
   *  the built-in voice, which speaks only English, would read wrongly. */
  function speaksOtherThanEnglish(language: string | null | undefined): boolean {
    const code = (language ?? '').trim().toLowerCase()
    return code !== '' && !code.startsWith('en')
  }

  /** Where the voice card points as saved -- what its key commands act on. */
  const savedVoiceEndpoint = $derived(
    models.settings?.voice ? voiceEndpointOf(models.settings.voice.synthesiser) : null,
  )

  // ── Pronunciations ───────────────────────────────────────────────────
  //
  // How every voice says a word it would say wrong. Kept with the
  // assistant's settings, not in this pane's draft: the list changes on its
  // own -- the assistant saves one when you tell it a word is said
  // differently -- so what is drawn is what the store last heard, and each
  // button saves at once, as the safe websites do in the assistant's pane.
  const pronunciations = $derived(agent.settings?.pronunciations ?? [])

  /** The voice card as drafted differs from what is saved -- and Try it
   *  uses what is saved. */
  const voiceUnsaved = $derived(
    JSON.stringify(draft?.voice ?? null) !== JSON.stringify(models.settings?.voice ?? null),
  )
</script>

<SettingsSection
  title="Voice"
  info="What the assistant sounds like when you talk to it, with the microphone beside the message box. It is set here once, with its own key."
  aside={models.serverOwns('voice') ? serverBadge : undefined}
>
  <SwitchRow
    label="Use a voice model"
    hint={draft.voice ? null : 'Off: the assistant has no voice, so it cannot be talked to.'}
    checked={draft.voice != null}
    onchange={(on: boolean) => toggleVoice(on)}
  />
  {#if draft.voice}
    {@const voice = draft.voice}
    {@const t = voice.synthesiser}
    {@const endpoint = voiceEndpointOf(t)}
    {@const keyed = endpoint != null && models.hasKeyAt(endpoint)}
    {@const shared = form.cardsAt(endpoint, 'Voice')}
    {@const needsKey =
      t.type === 'openAi' ||
      t.type === 'google' ||
      (t.type === 'compatible' && !!endpoint && !isLoopback(endpoint))}

    <LinkRow
      label="Speech model"
      hint="Talking also needs it, and its speech kit: they are how you are heard."
      onclick={onspeech}
    />

    <ChoiceRow
      label="Where the voice is made"
      hint={t.type === 'local'
        ? 'Runs here, so what the assistant says is never sent anywhere.'
        : needsKey
          ? `What the assistant says is sent to ${voiceProviderLabel(t)}, a sentence at a time.`
          : endpoint
            ? 'What the assistant says never leaves this computer: the server runs here.'
            : null}
      value={t.type}
      options={[
        ...(models.localVoice || t.type === 'local'
          ? [{ value: 'local' as const, label: 'On this computer' }]
          : []),
        ...VOICE_CHOICES.map((c) => ({ value: c.kind, label: c.label })),
      ]}
      onchange={(v: SynthesiserConfig['type']) => v !== 'builtin' && chooseSynthesiser(v)}
    />

    {#if t.type === 'local'}
      {#if !models.localVoice}
        <p class="set-pad">
          This copy of Jatayu cannot make a voice itself. Choose a provider above.
        </p>
      {/if}
      <div role="radiogroup" aria-label="Voice on this computer" class="set-rows">
        {#each Object.entries(LOCAL_VOICES) as [id, v] (id)}
          {@const m = models.voiceModels.find((m) => m.id === id)}
          <div>
            <PickRow
              group="voice-model"
              label={v.name}
              hint={m ? `${m.description} · ${humanBytes(m.bytes)}` : null}
              picked={t.voice === id}
              onpick={() => {
                if (draft?.voice && t.voice !== id)
                  draft.voice.synthesiser = localVoice(id as LocalVoice)
              }}
            >
              {#if m}
                <Download
                  {form}
                  info={m}
                  cancel={() => models.cancelVoice(m.id)}
                  remove={() => models.deleteVoice(m.id)}
                  get={() => models.downloadVoice(m.id)}
                />
              {/if}
            </PickRow>
            <DownloadFailed error={m?.error} />
          </div>
        {/each}
      </div>
      <p class="set-pad">English only. Nothing is spoken until the voice is downloaded.</p>
      {@const speakers = LOCAL_VOICES[t.voice].speakers}
      <SettingRow label="Speaker" for="voice-speaker">
        <select
          id="voice-speaker"
          class="field set-select"
          value={t.speaker}
          onchange={(e) => (t.speaker = Number(e.currentTarget.value))}
        >
          {#each ['American', 'British'] as accent (accent)}
            <optgroup label={accent}>
              {#each speakers.filter((s) => s.accent === accent) as speaker (speaker.value)}
                <option value={speaker.value}>{speaker.label}</option>
              {/each}
            </optgroup>
          {/each}
        </select>
      </SettingRow>
      {#if speaksOtherThanEnglish(draft.speech?.language)}
        <p class="set-pad">
          The speech model is set to “{draft.speech?.language}”, but this voice speaks only English,
          so replies in another language will sound wrong. OpenAI or a compatible server above can
          speak it.
        </p>
      {/if}
    {:else if t.type !== 'builtin'}
      {@const voices = voicesAt(
        endpoint,
        'model' in t ? t.model : '',
        t.type === 'google' ? GOOGLE_VOICES : [],
      )}
      <NameRow
        id="model-voice"
        value={'model' in t ? t.model : ''}
        placeholder={t.type === 'openAi'
          ? 'gpt-4o-mini-tts'
          : t.type === 'google'
            ? 'gemini-3.8-flash-tts'
            : 'kokoro'}
        names={namesAt('speech', endpoint, t.type === 'google' ? ['gemini-3.8-flash-tts'] : [])}
        set={(v: string) => 'model' in t && (t.model = v)}
      />
      {#if t.type === 'google'}
        <ChoiceRow
          label="Voice"
          value={t.voice}
          options={[
            // A saved voice the list does not name is kept, not dropped.
            ...(t.voice && !voices.includes(t.voice) ? [t.voice] : []),
            ...voices,
          ].map((name) => ({ value: name, label: name }))}
          onchange={(v: string) => (t.voice = v)}
        />
      {:else}
        <NameRow
          id="voice-voice"
          value={t.voice}
          placeholder={t.type === 'openAi' ? 'alloy' : 'af_heart'}
          names={voices}
          set={(v: string) => (t.voice = v)}
          label="Voice"
        />
      {/if}
      <CardKey
        {form}
        card="voice"
        address={endpoint}
        hint={!keyed && needsKey && shared.length
          ? `One key serves Voice and ${shared.join(' and ')}.`
          : null}
        stored={keyed}
        storedNote={sharedNote(voiceProviderLabel(t), shared)}
        placeholder={needsKey ? 'Its API key' : 'Not needed for a server on this machine'}
        removable={savedVoiceEndpoint === endpoint}
      />
    {/if}

    <SettingRow label="Speed" for="voice-speed">
      <span class="set-value">{Number(voice.speed.toFixed(2))}×</span>
      <input
        id="voice-speed"
        type="range"
        min="0.5"
        max="2"
        step="0.05"
        value={voice.speed}
        oninput={(e) => (voice.speed = Number(e.currentTarget.value))}
      />
    </SettingRow>

    <SettingRow label="Hear it" hint="Plays what is saved.">
      <button
        class="btn btn-sm btn-outline"
        disabled={tryingVoice || !models.settings?.voice || voiceUnsaved}
        onclick={() => void form.tryVoice()}
      >
        {tryingVoice ? 'Playing…' : 'Try it'}
      </button>
    </SettingRow>
    {#if voiceTried}
      <p class="set-pad" role="status">{voiceTried}</p>
    {:else if voiceUnsaved}
      <p class="set-pad" role="status">Try it plays what is saved, so save first.</p>
    {/if}
    {#if t.type === 'compatible'}
      <Advanced open>
        <TextRow
          label="Server address"
          hint="Any server that speaks OpenAI’s speech API. Its address ends in /v1."
          info="For example Kokoro-FastAPI or OpenRouter."
          value={t.baseUrl}
          placeholder="http://localhost:8880/v1"
          oninput={(v: string) => (t.baseUrl = v.trim())}
        />
      </Advanced>
    {/if}
  {/if}
</SettingsSection>
{#if onDevice}<DeviceSpeechCard kind="voice" />{/if}

<SettingsSection
  title="Pronunciations"
  note="Words every voice says your way. Saved as you add or remove one."
  info="Spell how each sounds in plain letters, hyphens between syllables and the stressed one in capitals, like “shiv-AWN” for Siobhan. You can also tell the assistant, while you talk, that it said something wrong."
>
  {#if pronunciations.length > 0}
    <ul class="set-list" aria-label="Pronunciations">
      {#each pronunciations as p (p.word)}
        <li>
          <span class="set-item"><b>{p.word}</b> <span class="said">{p.say}</span></span>
          <button
            class="btn btn-sm btn-ghost-danger"
            aria-label="Stop saying {p.word} as {p.say}"
            disabled={sayBusy}
            onclick={() => void form.removePronunciation(p.word)}
          >
            Remove
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="set-pad set-empty">None yet.</p>
  {/if}
  <div class="set-pad set-inline">
    <input
      class="field"
      bind:value={form.sayWord}
      placeholder="Siobhan"
      aria-label="The word, as it is written"
      autocomplete="off"
      spellcheck="false"
    />
    <input
      class="field"
      bind:value={form.saySound}
      placeholder="shiv-AWN"
      aria-label="How it sounds"
      autocomplete="off"
      spellcheck="false"
      onkeydown={(e) => {
        if (e.key !== 'Enter' || e.isComposing) return
        e.preventDefault()
        void form.addPronunciation()
      }}
    />
    <button
      class="btn btn-outline"
      disabled={sayBusy || !form.sayWord.trim() || !form.saySound.trim()}
      onclick={() => void form.addPronunciation()}
    >
      Add
    </button>
  </div>
  {#if sayError}<p class="set-pad set-problem" role="alert">{sayError}</p>{/if}
</SettingsSection>

<style>
  .said {
    margin-left: var(--sp-2);
    color: var(--fg-muted);
  }
  input[type='range'] {
    width: min(14rem, 40vw);
    accent-color: var(--accent);
  }
</style>

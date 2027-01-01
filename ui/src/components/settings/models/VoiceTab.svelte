<script lang="ts">
  import { voiceEndpointOf, voiceProviderLabel } from '../../../lib/accounts/accounts'
  import { HOME_NETWORK_NOTE, isHomeHttp, needsNoKey } from '../../../lib/models/address'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { humanBytes } from '../../../lib/format'
  import {
    GOOGLE_VOICES,
    LOCAL_VOICES,
    speakersByGroup,
    speaksLanguage,
    startingSpeaker,
  } from '../../../lib/models/local-voices'
  import {
    namesAt,
    onDevice,
    sharedNote,
    voicesAt,
    type ModelsDraft,
  } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import { app } from '../../../lib/state.svelte'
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
  const device = $derived(app.vaultPlaceShort)
  const voiceTried = $derived(form.voiceTried)
  const sayBusy = $derived(form.sayBusy)
  const sayError = $derived(form.sayError)

  /** The computer a voice "here" is made on: the one with the vault. */
  const computer = $derived(app.elsewhere ?? 'this computer')
  /** Where a downloaded voice runs: there, or on a model server. */
  const local = $derived(models.runsOn(computer))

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

  /** A voice on this computer, at the speaker it starts at. */
  function localVoice(voice: LocalVoice): SynthesiserConfig {
    return { type: 'local', voice, speaker: startingSpeaker(voice, draft.speech?.language) }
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

  /** The voices to list: those this copy offers, and the one already chosen.
   *  The service leaves out what this build cannot run and what cannot be
   *  downloaded yet. */
  function voicesToList(chosen: LocalVoice): LocalVoice[] {
    return (Object.keys(LOCAL_VOICES) as LocalVoice[]).filter(
      (id) => id === chosen || models.voiceModels.some((m) => m.id === id),
    )
  }

  /** The voices on this computer that speak `language`, by name. */
  function speakersOf(language: string | null | undefined): string {
    return models.voiceModels
      .filter((m) => m.id in LOCAL_VOICES && speaksLanguage(m.id as LocalVoice, language))
      .map((m) => m.name)
      .join(' or ')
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
  info="How Jatayu sounds when you talk with it, using the microphone beside the message box."
  aside={models.serverOwns('voice') ? serverBadge : undefined}
>
  <SwitchRow
    label="Use a voice model"
    disabled={!form.canMove}
    hint={draft.voice
      ? null
      : app.vaultOnThisPhone
        ? 'Until you choose, this phone’s own voice is used.'
        : 'Off: Jatayu has no voice, so you can’t talk with it.'}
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
      (t.type === 'compatible' && !!endpoint && !needsNoKey(endpoint))}
    {@const home = t.type === 'compatible' && isHomeHttp(endpoint)}

    <LinkRow
      label="Speech model"
      hint="Talking also needs a speech model, so Jatayu can hear you."
      onclick={onspeech}
    />

    <ChoiceRow
      label="Where the voice is made"
      hint={t.type === 'local'
        ? models.onModelServer
          ? 'What Jatayu says is sent to your model server and nowhere else.'
          : app.elsewhere
            ? `Runs on ${app.elsewhere}.`
            : `Runs on ${device}, so nothing Jatayu says is sent anywhere.`
        : needsKey
          ? `What Jatayu says is sent to ${voiceProviderLabel(t, device)}, a sentence at a time.`
          : home
            ? HOME_NETWORK_NOTE
            : endpoint
              ? `What Jatayu says stays on ${computer}, because the server runs ${app.elsewhere ? 'there' : 'here'}.`
              : null}
      value={t.type}
      disabled={!form.canMove}
      options={[
        ...(models.localVoice || t.type === 'local'
          ? [{ value: 'local' as const, label: `On ${local}` }]
          : []),
        ...VOICE_CHOICES.map((c) => ({ value: c.kind, label: c.label })),
      ]}
      onchange={(v: SynthesiserConfig['type']) => v !== 'builtin' && chooseSynthesiser(v)}
    />

    {#if t.type === 'local'}
      {#if !models.localVoice}
        <p class="set-pad">
          This version of Jatayu can’t make a voice on {local}. Choose a provider above.
        </p>
      {/if}
      <div role="radiogroup" aria-label="Voice on {local}" class="set-rows">
        {#each voicesToList(t.voice) as id (id)}
          {@const v = LOCAL_VOICES[id]}
          {@const m = models.voiceModels.find((m) => m.id === id)}
          <div>
            <PickRow
              group="voice-model"
              label={v.name}
              hint={m ? `${m.description} · ${humanBytes(m.bytes)}` : null}
              picked={t.voice === id}
              onpick={() => {
                if (draft?.voice && t.voice !== id) draft.voice.synthesiser = localVoice(id)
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
      {@const chosen = LOCAL_VOICES[t.voice]}
      <p class="set-pad">{chosen.languages}. Nothing is spoken until the voice is downloaded.</p>
      {#if chosen.speakers.length > 1}
        <SettingRow label="Voice" for="voice-speaker">
          <select
            id="voice-speaker"
            class="field set-select"
            value={t.speaker}
            onchange={(e) => (t.speaker = Number(e.currentTarget.value))}
          >
            {#each speakersByGroup(chosen.speakers) as group (group.group)}
              {#if group.group}
                <optgroup label={group.group}>
                  {#each group.speakers as speaker (speaker.value)}
                    <option value={speaker.value}>{speaker.label}</option>
                  {/each}
                </optgroup>
              {:else}
                {#each group.speakers as speaker (speaker.value)}
                  <option value={speaker.value}>{speaker.label}</option>
                {/each}
              {/if}
            {/each}
          </select>
        </SettingRow>
      {/if}
      {#if !speaksLanguage(t.voice, draft.speech?.language)}
        <p class="set-pad">
          Your speech language is “{draft.speech?.language}”, but {chosen.name} can’t speak it. Choose
          {speakersOf(draft.speech?.language) || 'OpenAI or a compatible server'} above.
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
        storedNote={sharedNote(voiceProviderLabel(t, device), shared)}
        placeholder={needsKey
          ? 'Paste your API key'
          : home
            ? 'Only if your server asks for one'
            : `Not needed for a server on ${computer}`}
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

    <SettingRow label="Hear it" hint="Plays your saved voice.">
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
      <p class="set-pad" role="status">Save first, then try it.</p>
    {/if}
    {#if t.type === 'compatible'}
      <Advanced open>
        <TextRow
          label="Server address"
          hint="A server that works like OpenAI’s speech. The address ends in /v1."
          info="For example Kokoro-FastAPI or OpenRouter."
          value={t.baseUrl}
          disabled={!form.canMove}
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
  note="Teach Jatayu to say names and words. Changes save right away."
  info="Spell the sound in plain letters, with the stressed part in capitals: “shiv-AWN” for Siobhan. You can also correct Jatayu while you talk."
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
    <p class="set-pad set-empty">No pronunciations yet. Add a name Jatayu gets wrong.</p>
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

<script module lang="ts">
  // One view for both cards: each save sends the whole choice, so a card
  // holding an older copy would undo what the other just did.
  import { api, mobileShell } from '../../../lib/api'
  import type { DeviceSpeech, DeviceSpeechView } from '../../../lib/types'

  let shared = $state<{ view: DeviceSpeechView | null; loading: boolean }>({
    view: null,
    loading: false,
  })

  async function load() {
    if (shared.view || shared.loading) return
    shared.loading = true
    try {
      shared.view = await api.deviceSpeech()
    } catch {
      // No shell to ask: the card stays out.
    } finally {
      shared.loading = false
    }
  }

  async function save(choice: DeviceSpeech) {
    // A plain copy: what was not picked again is still the view's own.
    shared.view = await api.setDeviceSpeech($state.snapshot(choice))
  }
</script>

<script lang="ts">
  // What this device hears or speaks with, if not what the vault chose above.
  // It is the device's own setting, so it saves at once when something is
  // picked and is no part of the Models page's Save.

  import type { Snippet } from 'svelte'
  import {
    SAME,
    pickBuiltinVoice,
    pickSpeech,
    pickSpeed,
    pickVoice,
    reasonHint,
    speechOptions,
    speechValue,
    voiceOptions,
    voiceValue,
    voicesByLanguage,
    worthShowing,
  } from '../../../lib/models/device-speech'
  import { errorMessage, handle, isLocked } from '../../../lib/errors'
  import { models } from '../../../lib/models/models.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'

  let {
    kind,
    kit,
  }: {
    kind: 'speech' | 'voice'
    /** The speech kit and its download, when the card above is off and does
     *  not show it: listening needs it whatever turns speech into text. */
    kit?: Snippet
  } = $props()

  const view = $derived(shared.view)
  const device = $derived(view?.device ?? 'device')
  const show = $derived(worthShowing(view, kind))
  const runsOn = (computer: string) => models.runsOn(computer)
  const options = $derived(
    !view
      ? []
      : kind === 'speech'
        ? speechOptions(view, models.speech, runsOn)
        : voiceOptions(view, models.voiceModels, runsOn),
  )
  const value = $derived(
    !view
      ? SAME
      : kind === 'speech'
        ? speechValue(view.choice.speech)
        : voiceValue(view.choice.voice),
  )
  const unavailable = $derived(
    !view ? null : reasonHint(kind === 'speech' ? view.hearing : view.speaking),
  )
  const voice = $derived(view?.choice.voice ?? null)
  const synth = $derived(voice?.synthesiser ?? null)
  const builtinVoice = $derived(synth?.type === 'builtin' ? synth.voice : null)
  const groups = $derived(voicesByLanguage(view?.voices ?? []))

  let error = $state<string | null>(null)
  let saving = $state(false)
  let speed = $derived(voice?.speed ?? 1)
  let trying = $state(false)
  let tried = $state<string | null>(null)

  $effect(() => {
    void load()
    if (kind === 'speech') void models.refreshSpeech().catch(() => {})
    else void models.refreshVoice().catch(() => {})
  })

  /** How many saves were refused, to draw the menu again at what is saved. */
  let refused = $state(0)

  /** Save `choice`. A refusal is shown here and the menu goes back to what
   *  is saved. */
  async function put(choice: DeviceSpeech, back?: HTMLSelectElement) {
    saving = true
    error = null
    try {
      await save(choice)
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else error = errorMessage(e)
      if (back) back.value = builtinVoice ?? ''
      else refused += 1
    } finally {
      saving = false
    }
  }

  function pick(next: string) {
    if (!view) return
    void put(kind === 'speech' ? pickSpeech(view.choice, next) : pickVoice(view.choice, next))
  }

  function pickBuiltin(e: Event & { currentTarget: HTMLSelectElement }) {
    if (!view) return
    const id = e.currentTarget.value || null
    void put(pickBuiltinVoice(view.choice, id), e.currentTarget)
  }

  function setSpeed() {
    if (!view) return
    void put(pickSpeed(view.choice, speed))
  }

  /** Say a sentence in the voice this device would use, and wait until it
   *  has been said. */
  async function tryIt() {
    trying = true
    tried = null
    try {
      const url = await models.sampleDeviceVoice(builtinVoice, speed)
      try {
        const audio = new Audio(url)
        await new Promise<void>((resolve, reject) => {
          audio.onended = () => resolve()
          audio.onerror = () => reject(new Error('Can’t play the sample.'))
          audio.play().catch(reject)
        })
      } finally {
        URL.revokeObjectURL(url)
      }
    } catch (e) {
      tried = e instanceof Error ? e.message : String(e)
    } finally {
      trying = false
    }
  }
</script>

{#if view && show}
  <SettingsSection
    title="On this {device}"
    info={mobileShell
      ? `Used when you talk to Jatayu on this ${device}.`
      : view.remote
        ? `Used when you talk to Jatayu, dictate or listen on this ${device}.`
        : `Meeting notes, dictation, voice mode and Listen on this ${device} use it.`}
  >
    {#key refused}
      <ChoiceRow
        label="{kind === 'speech' ? 'Speech' : 'Voice'} on this {device}"
        hint={value === 'builtin' && kind === 'speech'
          ? `Nothing leaves this ${device}.`
          : `Only if this ${device} should differ from the choice above.`}
        {value}
        {options}
        disabled={saving}
        onchange={pick}
      />
    {/key}
    {#if unavailable && view.ownSpeech}
      <p class="set-pad">{unavailable}</p>
    {/if}

    {#if value !== SAME}
      {#if kind === 'speech'}
        {@render kit?.()}
      {:else}
        {#if synth?.type === 'builtin'}
          <SettingRow label="Voice" for="device-voice" hint="Nothing leaves this {device}.">
            <select
              id="device-voice"
              class="field set-select"
              value={builtinVoice ?? ''}
              disabled={saving}
              onchange={pickBuiltin}
            >
              <option value="">This {device}’s usual voice</option>
              {#each groups as g (g.language)}
                <optgroup label={g.language}>
                  {#each g.voices as v (v.id)}
                    <option value={v.id}>{v.name}{v.natural ? ' · natural sounding' : ''}</option>
                  {/each}
                </optgroup>
              {/each}
            </select>
          </SettingRow>
        {/if}
        <SettingRow label="Speed" for="device-speed">
          <span class="set-value">{Number(speed.toFixed(2))}×</span>
          <input
            id="device-speed"
            type="range"
            min="0.5"
            max="2"
            step="0.05"
            value={speed}
            disabled={saving}
            oninput={(e) => (speed = Number(e.currentTarget.value))}
            onchange={setSpeed}
          />
        </SettingRow>
        <SettingRow label="Hear it">
          <button
            class="btn btn-sm btn-outline"
            disabled={trying || saving}
            onclick={() => void tryIt()}
          >
            {trying ? 'Playing…' : 'Try it'}
          </button>
        </SettingRow>
        {#if tried}<p class="set-pad" role="status">{tried}</p>{/if}
      {/if}
    {/if}
    {#if error}<p class="set-pad set-problem" role="alert">{error}</p>{/if}
  </SettingsSection>
{/if}

<style>
  input[type='range'] {
    width: min(14rem, 40vw);
    accent-color: var(--accent);
  }
</style>

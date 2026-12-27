<!--
  Settings → Meetings → Speaking score: whether to score how well the person puts
  things, which model judges, and the check that says whether the scores mean
  anything. The switch and the model ride the page's draft and its Save; the
  check acts on what is saved, so it waits while the two differ.
-->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { endpointOf, KNOWN_LLM_ENDPOINTS, providerLabel } from '../../../lib/accounts/accounts'
  import { isLoopback } from '../../../lib/assistant/agent'
  import { HOME_NETWORK_NOTE, isHomeHttp, needsNoKey } from '../../../lib/models/address'
  import { api } from '../../../lib/api'
  import { sentence } from '../../../lib/settings/backup'
  import { meetings } from '../../../lib/meetings/meetings.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import {
    checkCost,
    checkProgress,
    reportLines,
    trustBlocked,
  } from '../../../lib/meetings/speaking-format'
  import { errorMessage } from '../../../lib/state.svelte'
  import type { EloquenceCheckView, EloquenceSettings, LLMConfig, NoteId } from '../../../lib/types'
  import EloquenceCheckDialog from './EloquenceCheckDialog.svelte'
  import ActionRow from '../ActionRow.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'

  let {
    value,
    unsaved,
    onchange,
  }: {
    /** The draft's choices. */
    value: EloquenceSettings
    /** The switch or the model differs from what is stored. */
    unsaved: boolean
    onchange: (next: EloquenceSettings) => void
  } = $props()

  void models.load()

  const id = $props.id()
  /** How often the check is read again while it is being scored. */
  const POLL_MS = 3000

  let check = $state<EloquenceCheckView | null>(null)
  let problem = $state<string | null>(null)
  let busy = $state(false)
  let showMeetings = $state(false)

  async function read() {
    try {
      check = await api.eloquenceCheck()
    } catch (e) {
      problem = errorMessage(e)
    }
  }

  // Read when scoring is on, and again once a change of model has been saved.
  const stored = $derived(meetings.view?.settings.eloquence)
  const storedKey = $derived(
    `${stored?.enabled}|${stored?.model?.baseUrl ?? ''}|${stored?.model?.model ?? ''}`,
  )
  $effect(() => {
    void storedKey
    void meetings.transcriptRevision
    if (value.enabled && stored?.enabled) void read()
  })

  let poll: ReturnType<typeof setInterval> | null = null
  function stopPolling() {
    if (poll) clearInterval(poll)
    poll = null
  }
  $effect(() => {
    if (check?.running) poll ??= setInterval(() => void read(), POLL_MS)
    else stopPolling()
  })
  onDestroy(stopPolling)

  async function act(run: () => Promise<EloquenceCheckView>) {
    busy = true
    problem = null
    try {
      check = await run()
    } catch (e) {
      problem = errorMessage(e)
    } finally {
      busy = false
    }
  }

  const start = () => act(api.startEloquenceCheck)

  async function trust(on: boolean) {
    await act(() => api.trustEloquence(on))
    // The note says whether its score has been checked from the settings.
    await meetings.reload()
  }

  // ── The model ────────────────────────────────────────────────────────

  const ASSISTANT = 'assistant'

  const chosen = $derived(value.model ?? null)
  const url = $derived(chosen?.baseUrl ?? '')

  /** Providers a model can be asked at with no key to type here: those with a
   *  key stored, those on this computer or the home network, and whichever is
   *  chosen already. */
  const providers = $derived.by(() => {
    const keyed = models.view?.keyed ?? []
    const usable = (u: string) => keyed.includes(endpointOf(u)) || needsNoKey(u)
    const listed = KNOWN_LLM_ENDPOINTS.filter((p) => usable(p.url)).map((p) => ({
      value: p.url,
      label: p.label,
    }))
    const known = new Set(KNOWN_LLM_ENDPOINTS.map((p) => endpointOf(p.url)))
    for (const u of keyed.filter((k) => !known.has(k))) {
      listed.push({ value: u, label: providerLabel(u) })
    }
    if (chosen && !listed.some((p) => p.value === url)) {
      listed.push({ value: url, label: providerLabel(url || null) })
    }
    return [{ value: ASSISTANT, label: 'Everyday model' }, ...listed]
  })

  function pickProvider(next: string) {
    if (next === ASSISTANT) return onchange({ ...value, model: null })
    const baseUrl = next || null
    // A model already named at this address is the likely one.
    const tiers = [models.settings?.medium, models.settings?.large, models.settings?.small]
    const named = tiers.find((t) => t && endpointOf(t.baseUrl) === endpointOf(baseUrl))
    const model: LLMConfig = {
      provider: 'openAi',
      baseUrl,
      model: named?.model ?? '',
      temperature: null,
      maxTokens: null,
      reasoningEffort: null,
    }
    onchange({ ...value, model })
  }

  $effect(() => {
    if (chosen) void models.ensureChoices('chat', endpointOf(chosen.baseUrl))
  })
  const names = $derived(
    chosen ? models.choicesFor('chat', endpointOf(chosen.baseUrl)).map((m) => m.id) : [],
  )

  // Named before the switch is pressed, so it is known where the words would go.
  const judge = $derived(chosen ?? models.settings?.medium ?? null)
  const local = $derived(isLoopback(judge?.baseUrl ?? null))
  const home = $derived(isHomeHttp(judge?.baseUrl))
  const judgeName = $derived(
    judge?.model.trim()
      ? `${judge.model.trim()} (${providerLabel(judge.baseUrl ?? null)})`
      : chosen
        ? 'the model named below'
        : 'the Everyday model',
  )
  const blocked = $derived(check ? trustBlocked(check) : null)
</script>

<SettingsSection
  title="Speaking score"
  info="Your AI rates clarity, concision, structure and word choice from 1 to 10. Only you see it, and Jatayu won’t raise it unasked."
>
  <SwitchRow
    label="Score how well you put things"
    hint={local
      ? `Scored on this computer by ${judgeName}.`
      : `Sends up to 800 of your words per meeting, with what led to them, to ${judgeName}.${
          home ? ` ${HOME_NETWORK_NOTE}` : ''
        }`}
    checked={value.enabled}
    onchange={(on: boolean) => onchange({ ...value, enabled: on })}
  />
  {#if value.enabled}
    <ChoiceRow
      child
      label="Model"
      hint="Changing it starts a new line in your charts."
      info="Providers you have a key for under Models, or that run on this computer."
      value={chosen ? url : ASSISTANT}
      options={providers}
      onchange={pickProvider}
    />
    {#if chosen}
      <SettingRow child label="Model name" for="{id}-model" stack>
        <input
          id="{id}-model"
          class="field"
          list="{id}-names"
          value={chosen.model}
          autocomplete="off"
          spellcheck="false"
          oninput={(e) =>
            onchange({ ...value, model: { ...chosen, model: e.currentTarget.value } })}
        />
        <datalist id="{id}-names">
          {#each names as name (name)}<option value={name}></option>{/each}
        </datalist>
      </SettingRow>
    {/if}

    <p class="set-pad">
      The check scores past meetings twice and compares that with your own ratings, to see whether
      the scores are steady enough to chart.
    </p>
    {#if unsaved || !stored?.enabled}
      <p class="set-pad">Save first, then check.</p>
    {:else if check}
      {#if check.method && check.meetings.length === 0}
        <p class="set-pad">No past meeting has enough of your words yet.</p>
      {:else}
        <ActionRow
          child
          label="Check on past meetings"
          hint={check.method ? checkCost(check) : 'Set up a model under Models first.'}
          button={check.running ? 'Checking…' : 'Check'}
          busy={check.running || busy}
          disabled={!check.method || check.meetings.every((m) => m.scored)}
          onclick={start}
        />
      {/if}
      {#if check.meetings.length > 0}
        <ActionRow
          child
          label="Your ratings"
          hint={checkProgress(check)}
          button="Rate meetings"
          onclick={() => (showMeetings = true)}
        />
      {/if}
      {#if check.problem}
        <p class="set-pad set-problem" role="alert">{sentence(check.problem)}</p>
      {/if}
      {#if check.report}
        <div class="set-pad" aria-label="What the check found">
          {#each reportLines(check.report) as line (line)}<p>{line}</p>{/each}
        </div>
      {/if}
      <SwitchRow
        child
        label="Use the scores in charts"
        hint={blocked ?? 'Offers trackers and charts for the scores.'}
        checked={check.trusted}
        disabled={busy || blocked !== null}
        onchange={trust}
      />
    {/if}
    {#if problem}
      <p class="set-pad set-problem" role="alert">{sentence(problem)}</p>
    {/if}
  {/if}
</SettingsSection>

{#if showMeetings && check}
  <EloquenceCheckDialog
    meetings={check.meetings}
    onrate={(noteId: NoteId, rating: number | null) => act(() => api.rateEloquence(noteId, rating))}
    {problem}
    onclose={() => (showMeetings = false)}
  />
{/if}

<style>
  .set-pad p {
    margin: 0;
  }
</style>

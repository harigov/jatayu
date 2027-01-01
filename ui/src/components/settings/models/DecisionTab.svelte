<script lang="ts">
  import {
    KNOWN_DECISION_ENDPOINTS,
    LOCAL_DECISION_MODEL,
    decisionEndpointOf,
    decisionProviderLabel,
    endpointOf,
  } from '../../../lib/accounts/accounts'
  import { isLoopback } from '../../../lib/assistant/agent'
  import { HOME_NETWORK_NOTE, isHomeHttp } from '../../../lib/models/address'
  import { humanBytes } from '../../../lib/format'
  import { namesAt, type ModelsDraft } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import { app } from '../../../lib/state.svelte'
  import type { DecisionApi, DecisionConfig } from '../../../lib/types'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import PickRow from '../PickRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import TextRow from '../TextRow.svelte'
  import CardKey from './CardKey.svelte'
  import Download from './Download.svelte'
  import DownloadFailed from './DownloadFailed.svelte'
  import NameRow from './NameRow.svelte'
  import { serverBadge } from './ServerBadge.svelte'

  let { form }: { form: ModelsDraft } = $props()
  // The pane draws a tab only once there is a draft.
  const draft = $derived(form.draft!)
  const timing = $derived(form.timing)
  const timed = $derived(form.timed)

  /**
   * The decision model: off, or -- to start with -- d3-nano on this
   * computer, where this copy of the app can run one, and Jev from TypeSafe
   * where it cannot. Not a tier -- there is no temperature
   * or effort to set, and at a provider its address is the full URL a
   * request is posted to, because the places that serve one do not agree on
   * a path.
   */
  function toggleDecision(on: boolean) {
    if (!draft) return
    const first = KNOWN_DECISION_ENDPOINTS[0]!
    draft.decision = !on
      ? null
      : models.localDecisions
        ? { api: 'local', url: null, model: LOCAL_DECISION_MODEL }
        : { api: first.api, url: first.url, model: first.model }
  }

  function pickDecision(d: DecisionConfig, preset: (typeof KNOWN_DECISION_ENDPOINTS)[number]) {
    d.api = preset.api
    d.url = preset.url
    // A model name typed for another provider means nothing at this one.
    d.model = preset.model
  }

  /** "A language model" at the Small tier's address, its model too: the
   *  likeliest answer to "which one", and one key already stored. */
  function pickLlm(d: DecisionConfig) {
    if (d.api === 'llm') return
    const small = draft?.small
    d.api = 'llm'
    d.url = small ? endpointOf(small.baseUrl) : null
    d.model = small?.model ?? ''
  }

  /** The request format changed in the select: the address and model typed
   *  for the old one mean nothing to the new. */
  function setDecisionApi(d: DecisionConfig, api: DecisionApi) {
    if (d.api === api) return
    if (api === 'llm') return pickLlm(d)
    const preset = KNOWN_DECISION_ENDPOINTS.find((k) => k.api === api)
    d.api = api
    d.url = preset?.url ?? null
    d.model = preset?.model ?? ''
  }

  function pickLocal(d: DecisionConfig) {
    // Choosing what is already chosen keeps the model picked under it.
    if (d.api === 'local') return
    d.api = 'local'
    d.url = null
    d.model = LOCAL_DECISION_MODEL
  }

  /** The request formats a provider takes; a model here takes none. */
  const DECISION_APIS: { value: DecisionApi; label: string }[] = [
    { value: 'typeSafe', label: 'TypeSafe (Jev)' },
    { value: 'openAi', label: 'OpenAI Decisions' },
    { value: 'google', label: 'Gemini Decisions' },
    { value: 'llm', label: 'A language model' },
  ]

  /** Where the decision model runs, as one of the choices offered for it. */
  function decisionWhere(d: DecisionConfig): string {
    if (d.api === 'local' || d.api === 'llm') return d.api
    const preset = KNOWN_DECISION_ENDPOINTS.find(
      (k) => k.api === d.api && decisionEndpointOf(d) === k.url,
    )
    return preset?.label ?? 'custom'
  }

  function chooseDecision(d: DecisionConfig, where: string) {
    if (where === 'local') return pickLocal(d)
    if (where === 'llm') return pickLlm(d)
    const preset = KNOWN_DECISION_ENDPOINTS.find((k) => k.label === where)
    if (preset) pickDecision(d, preset)
  }

  const device = $derived(app.vaultPlaceShort)
  /** Where a downloaded model runs. */
  const local = $derived(models.runsOn(device))
</script>

<SettingsSection
  title="Sorting model"
  info="It doesn’t write. It picks one of your categories for each message, quickly and cheaply. On {app.vaultPlace} it’s free and takes a few seconds."
  aside={models.serverOwns('decision') ? serverBadge : undefined}
>
  <SwitchRow
    label="Use a sorting model"
    disabled={!form.canMove}
    hint={draft.decision
      ? 'Sorts mail into your own categories.'
      : 'Off: your Fast model uses the standard categories, and your own stay empty.'}
    checked={draft.decision != null}
    onchange={(on: boolean) => toggleDecision(on)}
  />
  <LinkRow
    label="Mail sorting"
    hint="The categories it chooses from."
    tab="sorting"
    part="categories"
  />
  {#if draft.decision}
    {@const decision = draft.decision}
    {@const here = decision.api === 'local'}
    {@const where = decisionWhere(decision)}
    <ChoiceRow
      label="Where it runs"
      hint={here
        ? models.onModelServer
          ? 'Mail being sorted is sent to your model server and nowhere else.'
          : `Runs on ${device}, so your mail goes nowhere.`
        : isHomeHttp(decision.url)
          ? HOME_NETWORK_NOTE
          : 'Mail being sorted is sent to this provider.'}
      value={where}
      disabled={!form.canMove}
      options={[
        ...(models.localDecisions || here ? [{ value: 'local', label: `On ${local}` }] : []),
        ...KNOWN_DECISION_ENDPOINTS.map((k) => ({ value: k.label, label: k.label })),
        { value: 'llm', label: 'A language model' },
        ...(where === 'custom' ? [{ value: 'custom', label: 'Custom' }] : []),
      ]}
      onchange={(v: string) => chooseDecision(decision, v)}
    />

    {#if here}
      {#if !models.localDecisions}
        <p class="set-pad">
          This version of Jatayu can’t run a sorting model on {device}. Choose a provider above.
        </p>
      {/if}
      <div role="radiogroup" aria-label="Sorting model on {local}" class="set-rows">
        {#each models.local as m (m.id)}
          <div>
            <PickRow
              group="decision-model"
              label={m.name}
              hint={`${m.description} · ${humanBytes(m.bytes)}${timed[m.id] ? `. ${timed[m.id]}` : ''}`}
              picked={decision.model === m.id}
              onpick={() => (decision.model = m.id)}
            >
              <Download
                {form}
                info={m}
                cancel={() => models.cancelLocal(m.id)}
                remove={() => models.deleteLocal(m.id)}
                get={() => models.downloadLocal(m.id)}
                check={{ busy: timing === m.id, run: () => form.checkSpeed(m.id) }}
              />
            </PickRow>
            <DownloadFailed error={m.error} />
          </div>
        {/each}
      </div>
      <p class="set-pad">
        No “I understand” is needed. Turn on sorting in AI features. It starts once the model is
        downloaded.
      </p>
    {:else}
      {@const endpoint = decisionEndpointOf(decision) ?? ''}
      {@const loopback = isLoopback(decision.url)}
      {@const home = isHomeHttp(decision.url)}
      {@const keyed = models.hasKeyAt(endpoint)}
      <NameRow
        id="model-decision"
        value={decision.model}
        placeholder={decision.api === 'llm'
          ? (draft.small?.model ?? 'gpt-6-luna')
          : KNOWN_DECISION_ENDPOINTS.find((k) => k.api === decision.api)?.model}
        names={namesAt(decision.api === 'llm' ? 'chat' : 'decision', endpoint)}
        set={(v: string) => (decision.model = v)}
      />
      <CardKey
        {form}
        card="decision"
        address={endpoint}
        stored={keyed}
        storedNote={`For ${decisionProviderLabel(decision, device)}${decision.api === 'llm' ? ', shared with your language models' : ''}`}
        placeholder={loopback
          ? `Not needed for a model on ${device}`
          : home
            ? 'Only if your server asks for one'
            : 'Paste your API key'}
        removable={models.settings?.decision != null &&
          decisionEndpointOf(models.settings.decision) === endpoint}
      />
      <p class="set-pad">
        After you turn this on or change provider, check “I understand” again for each account under
        Accounts. Sorting waits until you do.
      </p>
      <Advanced open={where === 'llm' || where === 'custom'}>
        <ChoiceRow
          label="API type"
          value={decision.api}
          options={DECISION_APIS}
          disabled={!form.canMove}
          onchange={(v: DecisionApi) => setDecisionApi(decision, v)}
        />
        <TextRow
          label="Server address"
          hint={decision.api === 'llm'
            ? 'An OpenAI-compatible server’s address, ending in /v1.'
            : 'The full web address, including the path.'}
          info={decision.api === 'llm'
            ? 'Uses the same API key as your other models at that address.'
            : null}
          value={decision.url ?? ''}
          disabled={!form.canMove}
          placeholder={decisionEndpointOf({ api: decision.api, url: null }) ?? ''}
          oninput={(v: string) => (decision.url = v.trim() || null)}
        />
      </Advanced>
    {/if}
  {/if}
</SettingsSection>

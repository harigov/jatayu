<script lang="ts">
  import {
    KNOWN_DECISION_ENDPOINTS,
    LOCAL_DECISION_MODEL,
    decisionEndpointOf,
    decisionProviderLabel,
    endpointOf,
  } from '../../../lib/accounts/accounts'
  import { isLoopback } from '../../../lib/assistant/agent'
  import { humanBytes } from '../../../lib/format'
  import { namesAt, type ModelsDraft } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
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
    { value: 'typeSafe', label: 'TypeSafe System One (Jev, and Jev on OpenRouter)' },
    { value: 'openAi', label: 'OpenAI Decisions' },
    { value: 'google', label: 'Gemini Decisions' },
    { value: 'llm', label: 'A language model (any OpenAI-compatible chat address)' },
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
</script>

<SettingsSection
  title="Decision model"
  info="It does not write: it is shown a message and your categories, and picks one. At a provider it takes under a second and costs little beside a chat model. On this computer it is free and takes a second or a few."
  aside={models.serverOwns('decision') ? serverBadge : undefined}
>
  <SwitchRow
    label="Use a decision model"
    hint={draft.decision
      ? 'It sorts mail into your own categories.'
      : 'Off: mail is sorted on the Small model, into the five inbox tabs.'}
    checked={draft.decision != null}
    onchange={(on: boolean) => toggleDecision(on)}
  />
  <LinkRow
    label="Mail sorting"
    hint="The categories it picks from."
    tab="sorting"
    part="categories"
  />
  {#if draft.decision}
    {@const decision = draft.decision}
    {@const here = decision.api === 'local'}
    {@const where = decisionWhere(decision)}
    <ChoiceRow
      label="Where the decision model runs"
      hint={here
        ? 'Runs here, so your mail goes nowhere.'
        : 'Mail being sorted is sent to this provider.'}
      value={where}
      options={[
        ...(models.localDecisions || here ? [{ value: 'local', label: 'On this computer' }] : []),
        ...KNOWN_DECISION_ENDPOINTS.map((k) => ({ value: k.label, label: k.label })),
        { value: 'llm', label: 'A language model' },
        ...(where === 'custom' ? [{ value: 'custom', label: 'Custom' }] : []),
      ]}
      onchange={(v: string) => chooseDecision(decision, v)}
    />

    {#if here}
      {#if !models.localDecisions}
        <p class="set-pad">
          This copy of Jatayu cannot run a decision model itself. Choose a provider above.
        </p>
      {/if}
      <div role="radiogroup" aria-label="Decision model on this computer" class="set-rows">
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
        No account’s “I understand” is needed, only sorting switched on under AI features. Nothing
        is sorted until the model is downloaded. It is let go of after 15 minutes unused.
      </p>
    {:else}
      {@const endpoint = decisionEndpointOf(decision) ?? ''}
      {@const local = isLoopback(decision.url)}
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
        storedNote={`For ${decisionProviderLabel(decision)}${decision.api === 'llm' ? ', shared with the language models there' : ''}`}
        placeholder={local ? 'Not needed for a model on this machine' : 'Its API key'}
        removable={models.settings?.decision != null &&
          decisionEndpointOf(models.settings.decision) === endpoint}
      />
      <p class="set-pad">
        Switching it on or changing provider changes where mail may go: tick each account’s “I
        understand” under Accounts again before anything is sorted.
      </p>
      <Advanced open={where === 'llm' || where === 'custom'}>
        <ChoiceRow
          label="Request format"
          value={decision.api}
          options={DECISION_APIS}
          onchange={(v: DecisionApi) => setDecisionApi(decision, v)}
        />
        <TextRow
          label="Server address"
          hint={decision.api === 'llm'
            ? 'The chat address of an OpenAI-compatible provider, ending in /v1.'
            : 'The whole address requests are posted to, path and all.'}
          info={decision.api === 'llm'
            ? 'It is asked to choose among your categories like any other decision model, and uses the key stored for that address: the one the language models there use.'
            : null}
          value={decision.url ?? ''}
          placeholder={decisionEndpointOf({ api: decision.api, url: null }) ?? ''}
          oninput={(v: string) => (decision.url = v.trim() || null)}
        />
      </Advanced>
    {/if}
  {/if}
</SettingsSection>

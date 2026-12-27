<script lang="ts">
  import { endpointOf, KNOWN_LLM_ENDPOINTS, providerLabel } from '../../../lib/accounts/accounts'
  import { isLoopback } from '../../../lib/assistant/agent'
  import { HOME_NETWORK_NOTE, isHomeHttp } from '../../../lib/models/address'
  import { CARDS, type Card, type LangTier } from '../../../lib/models/language-cards'
  import {
    atOpenRouter,
    namesAt,
    sharedNote,
    type ModelsDraft,
  } from '../../../lib/models/models-draft.svelte'
  import { models } from '../../../lib/models/models.svelte'
  import {
    OPENROUTER_CREDITS_URL,
    OPENROUTER_PRIVACY,
    openRouterModelRefusal,
  } from '../../../lib/models/openrouter'
  import { connectRouterKey } from '../../../lib/models/connect'
  import { openExternal } from '../../../lib/shell/open-external'
  import { app } from '../../../lib/state.svelte'
  import type { OpenRouterAccount, ReasoningEffort } from '../../../lib/types'
  import OpenRouterSignIn from '../../models/OpenRouterSignIn.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import TextRow from '../TextRow.svelte'
  import CardKey from './CardKey.svelte'
  import NameRow from './NameRow.svelte'
  import { serverBadge } from './ServerBadge.svelte'

  let { form }: { form: ModelsDraft } = $props()
  // The pane draws a tab only once there is a draft.
  const draft = $derived(form.draft!)
  const routerKeyed = $derived(form.routerKeyed)
  const account = $derived(form.account)
  const accountError = $derived(form.accountError)
  const routerBusy = $derived(form.routerBusy)
  const canConnect = $derived(form.canConnect)

  /** What is left to spend: the key's own limit, else the account's credit. */
  function creditLeft(a: OpenRouterAccount): number | null {
    if (a.limitRemaining != null) return a.limitRemaining
    if (a.totalCredits != null && a.totalUsage != null) return a.totalCredits - a.totalUsage
    return null
  }

  /** Sign-in has been pressed, so the other ways to connect are offered. */
  let tried = $state(false)

  function signIn() {
    tried = true
    void form.connectRouter()
  }

  /** Connect by another way, saying so when it worked. */
  function connectBy(how: () => Promise<unknown>) {
    return form.routerDo(async () => {
      await how()
      tried = false
      return 'OpenRouter is connected.'
    })
  }

  function dollars(amount: number): string {
    return `$${Math.max(0, amount).toFixed(2)}`
  }

  async function addCredit() {
    if (!(await openExternal(OPENROUTER_CREDITS_URL))) {
      form.say(`Add credit at ${OPENROUTER_CREDITS_URL}.`)
    }
  }

  /**
   * Turning Large or Small on and off.
   *
   * Off writes `null` rather than an empty model name, because those mean
   * different things: null is "do not do this work on a model of its own"
   * (Large falls back to Medium; Small's work is simply not done), and an
   * empty name is a configuration that fails at the endpoint. On starts at
   * Medium's address, so it shares the key that is already there.
   */
  function toggle(card: Card, on: boolean) {
    const tier = card.tier
    if (!draft || !card.fresh || tier === 'medium') return
    if (tier === 'voiceMode') {
      draft.voiceMode = on
        ? {
            provider: 'openAi',
            baseUrl: draft.medium.baseUrl,
            ...card.fresh,
            model: draft.medium.model || card.fresh.model,
          }
        : null
      return
    }
    draft[tier] = on ? { provider: 'openAi', baseUrl: draft.medium.baseUrl, ...card.fresh } : null
  }

  /** Where the tier points as saved -- what a key command acts on. */
  function savedEndpoint(tier: LangTier): string | null {
    const saved = models.settings?.[tier]
    return saved ? endpointOf(saved.baseUrl) : null
  }

  /** The other cards at the same address as this tier, which share its key. */
  function sharing(card: Card): string[] {
    const mine = form.configOf(card.tier)
    return mine ? form.cardsAt(endpointOf(mine.baseUrl), card.title) : []
  }

  /** The providers a language model can be at, and "Custom" for an address
   *  typed under Advanced, so that the row never stands empty. */
  function providersFor(url: string) {
    const known = KNOWN_LLM_ENDPOINTS.map((p) => ({ value: p.url, label: p.label }))
    return known.some((p) => p.value === url) ? known : [...known, { value: url, label: 'Custom' }]
  }

  const device = $derived(app.vaultPlaceShort)

  /** Everyday first: it is the one to set up, and the others are optional. */
  const ordered = [...CARDS].sort(
    (a, b) => Number(b.tier === 'medium') - Number(a.tier === 'medium'),
  )
</script>

{#if routerKeyed || (canConnect && form.canMove)}
  <SettingsSection title="OpenRouter">
    {#if routerKeyed}
      {@const left = account ? creditLeft(account) : null}
      <SettingRow
        label={account && left == null ? 'Credit used' : 'Credit left'}
        hint={account
          ? [
              account.label ? `On the key “${account.label}”.` : '',
              account.isFreeTier ? 'This is a free account.' : '',
            ]
              .join(' ')
              .trim()
          : accountError
            ? `Can’t check your OpenRouter account. ${accountError}`
            : 'Checking your account…'}
      >
        {#if account}
          <span class="set-value">{dollars(left ?? account.usage)}</span>
        {/if}
        <button class="btn btn-sm btn-outline" onclick={() => void addCredit()}>Add credit</button>
      </SettingRow>
      {#if form.canMove}
        <SettingRow
          label="Use OpenRouter for text and pictures"
          hint="Deep, Everyday, Fast and Image will send what you ask to OpenRouter. Saves now."
        >
          <button
            class="btn btn-sm btn-outline"
            disabled={routerBusy}
            onclick={() => (form.confirmEverywhere = true)}>Use OpenRouter</button
          >
        </SettingRow>
        {#if canConnect}
          <SettingRow label="OpenRouter sign-in">
            <button class="btn btn-sm btn-outline" disabled={routerBusy} onclick={signIn}>
              {routerBusy ? 'Waiting for OpenRouter…' : 'Reconnect'}
            </button>
          </SettingRow>
        {/if}
      {/if}
    {:else if canConnect}
      <SettingRow label="One account for every model" hint="Sign in once, with no API key to copy.">
        <button class="btn btn-outline" disabled={routerBusy} onclick={signIn}>
          {routerBusy ? 'Waiting for OpenRouter…' : 'Connect OpenRouter'}
        </button>
      </SettingRow>
    {/if}
    {#if tried && canConnect && form.canMove}
      <div class="set-pad">
        <OpenRouterSignIn
          busy={routerBusy}
          keyNote={routerKeyed
            ? 'Saves now. It replaces the OpenRouter key you have.'
            : 'Saves now. Models OpenRouter can run will send what you ask to it.'}
          onsignin={(finish: () => Promise<unknown>) => connectBy(finish)}
          onkey={(key: string) => connectBy(() => connectRouterKey(key))}
        />
      </div>
    {/if}
    <p class="set-pad">{OPENROUTER_PRIVACY}</p>
  </SettingsSection>
{/if}

<p class="intro">A model is the AI that does the work. Only Everyday is needed.</p>

{#each ordered as card (card.tier)}
  {@const config = form.configOf(card.tier)}
  <SettingsSection
    title={card.title}
    note={card.note}
    info={card.info}
    aside={models.serverOwns(card.tier) ? serverBadge : undefined}
  >
    {#if card.fresh}
      <SwitchRow
        label="Use its own model"
        disabled={!form.canMove}
        hint={config ? null : card.off}
        checked={config != null}
        onchange={(on: boolean) => toggle(card, on)}
      />
    {/if}
    {#if config}
      {@const local = isLoopback(config.baseUrl)}
      {@const home = isHomeHttp(config.baseUrl)}
      {@const keyed = models.hasKey(config)}
      {@const shared = sharing(card)}
      {@const url = config.baseUrl ?? ''}
      <ChoiceRow
        label="Provider"
        hint={local
          ? `Runs on ${device}, so nothing is sent.`
          : home
            ? HOME_NETWORK_NOTE
            : 'What you ask is sent to this provider.'}
        value={url}
        options={providersFor(url)}
        disabled={!form.canMove}
        onchange={(v: string) => (config.baseUrl = v || null)}
      />
      <NameRow
        id={`model-${card.tier}`}
        value={config.model}
        placeholder={card.placeholder}
        names={namesAt('chat', endpointOf(config.baseUrl))}
        set={(v: string) => (config.model = v)}
      />
      {#if atOpenRouter(config.baseUrl) && openRouterModelRefusal(config.model)}
        <p class="set-pad set-problem" role="alert">{openRouterModelRefusal(config.model)}</p>
      {/if}
      <CardKey
        {form}
        card={card.tier}
        address={url}
        hint={!keyed && !local && !home && shared.length
          ? `One key serves ${card.title} and ${shared.join(' and ')}.`
          : null}
        stored={keyed}
        storedNote={sharedNote(providerLabel(config.baseUrl), shared)}
        placeholder={local
          ? `Not needed for a model on ${device}`
          : home
            ? 'Only if your server asks for one'
            : 'sk-…'}
        removable={savedEndpoint(card.tier) === endpointOf(config.baseUrl)}
      />
    {/if}
    {#if card.tier === 'small'}
      <LinkRow
        label="What uses the Fast model"
        hint="Choose in AI features, one app at a time."
        tab="ai"
      />
    {/if}
    {#if config}
      <!-- Rarely changed, so folded away -- but open when the card
             already points somewhere custom or has an effort set, so a
             custom endpoint is never hidden from the person who made it. -->
      <Advanced
        open={config.reasoningEffort != null ||
          !KNOWN_LLM_ENDPOINTS.some((p) => p.url === (config.baseUrl ?? ''))}
      >
        <TextRow
          label="Server address"
          hint="For a server that works like OpenAI’s. Leave empty for OpenAI."
          info="Most AI servers work, including Ollama and LM Studio. Choosing a provider above fills in its address."
          value={config.baseUrl ?? ''}
          disabled={!form.canMove}
          placeholder="https://api.openai.com/v1"
          oninput={(v: string) => (config.baseUrl = v.trim() || null)}
        />
        <ChoiceRow
          label="Thinking time"
          hint="Higher is slower and costs more."
          info={`${card.effortHint} With Provider’s usual, it may not think at all.`}
          value={config.reasoningEffort ?? ''}
          options={[{ value: '', label: 'Provider’s usual' }, ...card.efforts]}
          onchange={(v: string) => (config.reasoningEffort = (v || null) as ReasoningEffort | null)}
        />
      </Advanced>
    {/if}
  </SettingsSection>
{/each}

<style>
  .intro {
    margin-bottom: var(--sp-6);
    font-size: var(--text-sm);
    color: var(--fg-subtle);
  }
</style>

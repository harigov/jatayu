<script lang="ts">
  // Settings → Models: which model each size of work runs on, and where.
  //
  // Application settings rather than the assistant's -- the assistant is one
  // of three things here that ask a model, and its own tab is about who it is
  // and how it behaves. A tab for each kind of model, because one column of
  // eight cards was taller than any window and the Save ended up a long
  // scroll from the card being changed. Language holds three sizes and the
  // Voice mode card, each opening with what it is used for, because that is what
  // decides which model belongs in it; then the decision model, speech, the
  // voice and the image model, one tab each -- platform choices too, made
  // here once rather than inside the first feature that needed them. The
  // draft is this component's, so moving between tabs keeps what was typed,
  // and the one Save at the foot saves every tab.
  //
  // Which features use a model is not here any more. The small model's quick
  // asks used to be a column of switches inside its card; they are under
  // Settings → AI features now, with the mail and writing switches, because
  // "what may ask a model" is a different decision from "which model answers"
  // and the second page was burying the first.
  //
  // A key belongs to an endpoint, not to a card: two cards at one address
  // share one key, and the card says so. Moving a card to another address
  // does not take its key along -- which is the point, since the other
  // address belongs to somebody else. Within a card the order is the order
  // the decisions get made: where, which model, then the credential. Pasting
  // a key before choosing an endpoint is how people end up sending an OpenAI
  // key to somebody else's gateway.

  import { onDestroy } from 'svelte'
  import {
    KNOWN_DECISION_ENDPOINTS,
    KNOWN_LLM_ENDPOINTS,
    LOCAL_DECISION_MODEL,
    decisionEndpointOf,
    decisionProviderLabel,
    endpointOf,
    providerLabel,
    imageEndpointOf,
    speechEndpointOf,
    speechProviderLabel,
    voiceEndpointOf,
  } from '../../../lib/accounts/accounts'
  import { isLoopback } from '../../../lib/assistant/agent'
  import { agent } from '../../../lib/assistant/agent.svelte'
  import { api, hasShell, isMock } from '../../../lib/api'
  import { errorMessage, handle, isLocked } from '../../../lib/errors'
  import { humanBytes } from '../../../lib/format'
  import { meetings } from '../../../lib/meetings/meetings.svelte'
  import {
    LOCAL_RECOGNISERS,
    formatRealtimeFactor,
    isTooSlow,
  } from '../../../lib/meetings/meetings-format'
  import { models } from '../../../lib/models/models.svelte'
  import { openExternal } from '../../../lib/shell/open-external'
  import {
    OPENROUTER_CREDITS_URL,
    OPENROUTER_PRIVACY,
    canConnectOpenRouter,
    connectOpenRouter,
    openRouterModelRefusal,
  } from '../../../lib/models/openrouter'
  import { OPENROUTER_URL } from '../../../lib/models/providers'
  import { settingsParts } from '../../../lib/settings/settings-map'
  import { takesPart } from '../../../lib/settings/settings-part.svelte'
  import { app, quietly } from '../../../lib/state.svelte'
  import type {
    DecisionApi,
    DecisionConfig,
    LLMConfig,
    LocalModelInfo,
    ImageGeneratorConfig,
    LocalImageModel,
    LocalVoice,
    ModelChoice,
    ModelKind,
    ModelSettings,
    ModelSlot,
    ModelTier,
    OpenRouterAccount,
    ReasoningEffort,
    SynthesiserConfig,
    TranscriberConfig,
  } from '../../../lib/types'
  import { GOOGLE_IMAGE_MODELS, OPENAI_IMAGE_MODELS } from '../../../lib/types'
  import DeviceSpeechCard from '../parts/DeviceSpeechCard.svelte'
  import ConfirmDialog from '../../ui/ConfirmDialog.svelte'
  import Loading from '../../ui/Loading.svelte'
  import Meter from '../../ui/Meter.svelte'
  import SpeechWords from '../parts/SpeechWords.svelte'
  import SubTabs from '../../ui/SubTabs.svelte'
  import UsageCard from '../parts/UsageCard.svelte'
  import Advanced from '../Advanced.svelte'
  import ChoiceRow from '../ChoiceRow.svelte'
  import LinkRow from '../LinkRow.svelte'
  import PickRow from '../PickRow.svelte'
  import SaveBar from '../SaveBar.svelte'
  import SecretRow from '../SecretRow.svelte'
  import SettingRow from '../SettingRow.svelte'
  import SettingsSection from '../SettingsSection.svelte'
  import SwitchRow from '../SwitchRow.svelte'
  import TextRow from '../TextRow.svelte'

  /** Only an app shell knows what this device can hear and speak with; the
   *  browser preview stands in for one. */
  const onDevice = hasShell || isMock

  // ── OpenRouter ───────────────────────────────────────────────────
  //
  // One account for every model. The card is there once OpenRouter's address
  // has a key (however it got there), and says what is left to spend; before
  // that, in the apps that can catch a redirect, it is the one-tap way in.

  const openRouterAddress = endpointOf(OPENROUTER_URL)
  /** Whether this shell can catch OpenRouter's redirect: the apps, not a browser. */
  let canConnect = $state(false)
  void canConnectOpenRouter()
    .then((ok) => (canConnect = ok))
    .catch(quietly)
  const routerKeyed = $derived(models.hasKeyAt(openRouterAddress))
  let account = $state<OpenRouterAccount | null>(null)
  let accountError = $state<string | null>(null)
  let routerBusy = $state(false)

  async function loadAccount() {
    try {
      account = await api.openrouterAccount()
      accountError = null
    } catch (e) {
      account = null
      accountError = errorMessage(e)
    }
  }

  $effect(() => {
    if (routerKeyed) void loadAccount()
    else account = null
  })

  /** What is left to spend: the key's own limit, else the account's credit. */
  function creditLeft(a: OpenRouterAccount): number | null {
    if (a.limitRemaining != null) return a.limitRemaining
    if (a.totalCredits != null && a.totalUsage != null) return a.totalCredits - a.totalUsage
    return null
  }

  function dollars(amount: number): string {
    return `$${Math.max(0, amount).toFixed(2)}`
  }

  /** The vault's settings changed under the draft (the service filled models):
   *  read them again and start the draft from them. */
  async function settingsChangedBehindUs() {
    if (await models.refresh()) {
      if (models.settings) draft = structuredClone($state.snapshot(models.settings))
      keys = { ...NO_KEYS }
      saves += 1
    }
    speechChanged()
  }

  async function routerDo(work: () => Promise<string>) {
    if (routerBusy) return
    clearNotice()
    routerBusy = true
    try {
      const said = await work()
      await settingsChangedBehindUs()
      say(said)
    } catch (e) {
      problem = errorMessage(e)
    } finally {
      routerBusy = false
    }
  }

  const connectRouter = () =>
    routerDo(async () => {
      await connectOpenRouter()
      return 'OpenRouter is connected.'
    })

  /** It rewrites every model and saves at once, so it is asked first. */
  let confirmEverywhere = $state(false)

  const routerEverywhere = () =>
    routerDo(async () => {
      await api.openrouterUseEverywhere()
      return 'Large, Medium, Small and pictures now use OpenRouter.'
    })

  async function addCredit() {
    if (!(await openExternal(OPENROUTER_CREDITS_URL))) {
      say(`Add credit at ${OPENROUTER_CREDITS_URL}.`)
    }
  }

  /** Whether `baseUrl` is OpenRouter's. */
  function atOpenRouter(baseUrl: string | null | undefined): boolean {
    return endpointOf(baseUrl) === openRouterAddress
  }

  /**
   * Why the draft cannot be saved because of an OpenRouter model name, or
   * `null`. The service refuses these too; this says it before the Save.
   */
  function openRouterRefused(d: ModelSettings): string | null {
    const named: (string | null | undefined)[] = []
    for (const tier of ['large', 'medium', 'small', 'voiceMode'] as const) {
      const c = d[tier]
      if (c && atOpenRouter(c.baseUrl)) named.push(c.model)
    }
    if (d.decision) {
      const at = decisionEndpointOf(d.decision)
      if (at && at.startsWith('https://openrouter.ai')) named.push(d.decision.model)
    }
    const t = d.speech?.transcriber
    if (t && t.type === 'compatible' && atOpenRouter(t.baseUrl)) named.push(t.model)
    const v = d.voice?.synthesiser
    if (v && v.type === 'compatible' && atOpenRouter(v.baseUrl)) named.push(v.model)
    const g = d.image?.generator
    if (g && g.type === 'compatible' && atOpenRouter(g.baseUrl)) named.push(g.model)
    for (const model of named) {
      const refused = model ? openRouterModelRefusal(model) : null
      if (refused) return refused
    }
    return null
  }

  // Edited on a copy. The pane has a Save, so a half-typed base URL must not
  // be what the next message is sent to.
  let draft = $state<ModelSettings | null>(null)
  const NO_KEYS: Record<ModelSlot, string> = {
    large: '',
    medium: '',
    small: '',
    voiceMode: '',
    decision: '',
    speech: '',
    voice: '',
    image: '',
  }
  let keys = $state<Record<ModelSlot, string>>({ ...NO_KEYS })
  let notice = $state<string | null>(null)
  /** What went wrong, which the foot of the page says as an alert. */
  let problem = $state<string | null>(null)
  let saving = $state(false)
  /** Goes up when the draft is started again, so that a key box opened to
   *  replace a key closes. */
  let saves = $state(0)
  // Nothing to save until the draft differs from what the vault holds, or a
  // key has been typed. A key stored or removed with its own button goes
  // straight to the vault and does not count.
  const dirty = $derived(
    !!draft &&
      !!models.settings &&
      (JSON.stringify($state.snapshot(draft)) !==
        JSON.stringify($state.snapshot(models.settings)) ||
        Object.values(keys).some((k) => k.trim() !== '')),
  )
  /** Clears "Saved." after a moment, and only that -- see `AgentPanel`. */
  let noticeTimer: ReturnType<typeof setTimeout> | null = null
  function say(message: string) {
    notice = message
    problem = null
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = setTimeout(() => {
      noticeTimer = null
      notice = null
    }, 4000)
  }
  function clearNotice() {
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = null
    notice = null
    problem = null
  }
  onDestroy(() => {
    if (noticeTimer) clearTimeout(noticeTimer)
  })

  // Fresh every time the tab opens, and the draft seeded from that read
  // rather than from whatever was loaded at startup: seeded from the cache,
  // a Save would write back settings another window has changed since, and
  // undo them -- clearing every account's acknowledgement on the way.
  void models.refresh().then((ok) => {
    if (ok && models.settings) draft = structuredClone($state.snapshot(models.settings))
  })
  void models.refreshLocal().catch(quietly)
  void models.refreshSpeech().catch(quietly)
  void models.refreshVoice().catch(quietly)
  void models.refreshImages().catch(quietly)

  type Sub = 'language' | 'decision' | 'speech' | 'voice' | 'image'
  const SUBS = settingsParts('models') as { id: Sub; label: string }[]
  let sub = $state<Sub>('language')
  takesPart(
    SUBS.map((s) => s.id),
    (id) => (sub = id),
  )

  // ── Names the providers offer ────────────────────────────────────
  //
  // Every model-name box suggests what its provider lists, once there is a key
  // at that address (or the address is this machine). The boxes stay free
  // text: a list is a convenience, and a provider that will not give one -- or
  // a model too new to be in it -- must not stop anyone typing a name.

  /** Every (kind, address) the draft's cards could ask a list of. */
  function listsWanted(d: ModelSettings): [ModelKind, string | null][] {
    const wanted: [ModelKind, string | null][] = []
    for (const tier of ['large', 'medium', 'small', 'voiceMode'] as const) {
      const c = d[tier]
      if (c) wanted.push(['chat', endpointOf(c.baseUrl)])
    }
    if (d.decision) {
      wanted.push([d.decision.api === 'llm' ? 'chat' : 'decision', decisionEndpointOf(d.decision)])
    }
    if (d.speech) wanted.push(['transcription', speechEndpointOf(d.speech.transcriber)])
    if (d.voice) wanted.push(['speech', voiceEndpointOf(d.voice.synthesiser)])
    if (d.image) wanted.push(['image', imageEndpointOf(d.image.generator)])
    return wanted
  }

  // A moment after the last change, so typing an address does not ask every
  // half-typed one; and again when a key is stored, which `models.view`'s
  // `keyed` carries.
  $effect(() => {
    if (!draft) return
    const wanted = listsWanted($state.snapshot(draft))
    void models.view?.keyed
    const timer = setTimeout(() => {
      for (const [kind, endpoint] of wanted) void models.ensureChoices(kind, endpoint)
    }, 400)
    return () => clearTimeout(timer)
  })

  /** The ids offered for `kind` at `endpoint`, or `fallback` when the list is not known. */
  function namesAt(kind: ModelKind, endpoint: string | null, fallback: readonly string[] = []) {
    const listed = models.choicesFor(kind, endpoint).map((m) => m.id)
    return listed.length > 0 ? listed : [...fallback]
  }

  /** The voices a speech model offers, when its provider's list says. */
  function voicesAt(endpoint: string | null, model: string, fallback: readonly string[] = []) {
    const choice: ModelChoice | undefined = models
      .choicesFor('speech', endpoint)
      .find((m) => m.id === model)
    return choice?.voices?.length ? choice.voices : [...fallback]
  }

  /** Gemini's prebuilt voices, for when its list does not name them. */
  const GOOGLE_VOICES = [
    'Zephyr',
    'Puck',
    'Charon',
    'Kore',
    'Fenrir',
    'Leda',
    'Orus',
    'Aoede',
    'Callirrhoe',
    'Autonoe',
    'Enceladus',
    'Iapetus',
    'Umbriel',
    'Algieba',
    'Despina',
    'Erinome',
    'Algenib',
    'Rasalgethi',
    'Laomedeia',
    'Achernar',
    'Alnilam',
    'Schedar',
    'Gacrux',
    'Pulcherrima',
    'Achird',
    'Zubenelgenubi',
    'Vindemiatrix',
    'Sadachbia',
    'Sadaltager',
    'Sulafat',
  ]

  type LangTier = ModelTier | 'voiceMode'

  type Card = {
    tier: LangTier
    title: string
    /** What it is used for -- the first thing a card says. */
    note: string
    /** The rest of it, behind the (i). */
    info: string
    /** What a card switched on starts as. `null` for Medium, which is never off. */
    fresh: Omit<LLMConfig, 'provider' | 'baseUrl'> | null
    /** What happens while it is off. */
    off?: string
    placeholder: string
    /** Behind the reasoning effort's (i): what to weigh for this work. */
    effortHint: string
    /** The levels this card offers. */
    efforts: { value: ReasoningEffort; label: string }[]
  }

  /**
   * Every level any endpoint takes, in order. No per-model list: model names
   * are free text, and one that does not take a level says so when it is
   * next asked -- see `ReasoningEffort` in `crates/jatayu-core/src/llm.rs`.
   */
  const EFFORTS: { value: ReasoningEffort; label: string }[] = [
    { value: 'none', label: 'None' },
    { value: 'minimal', label: 'Minimal' },
    { value: 'low', label: 'Low' },
    { value: 'medium', label: 'Medium' },
    { value: 'high', label: 'High' },
    { value: 'xhigh', label: 'Extra high' },
    { value: 'max', label: 'Max' },
  ]

  /**
   * Small's levels: Low and below. The save refuses more
   * (`SMALL_MAX_EFFORT` in `crates/jatayu-core/src/llm.rs`), because a quick
   * ask spends its few tokens and seconds thinking and never answers.
   */
  const SMALL_EFFORTS = EFFORTS.filter((e) => ['none', 'minimal', 'low'].includes(e.value))

  const CARDS: Card[] = [
    {
      tier: 'large',
      title: 'Large',
      note: 'Deep research: jobs the assistant goes away to work on.',
      info: 'It reads pages and writes up what it found as a note.',
      fresh: { model: 'gpt-5.1', temperature: null, maxTokens: null, reasoningEffort: null },
      off: 'Off: research runs on the Medium model.',
      placeholder: 'gpt-5.1',
      effortHint:
        'How long it thinks before it acts. A research job runs unattended, so this is where High is worth what it costs.',
      efforts: EFFORTS,
    },
    {
      tier: 'medium',
      title: 'Medium',
      note: 'The assistant, meeting notes and mail writing.',
      info: 'Conversations, routines, dreams, meeting notes, and the mail features that write prose: summaries and drafts.',
      fresh: null,
      placeholder: 'gpt-5.1-mini',
      effortHint:
        'How long it thinks before it answers or reaches for a tool. Higher plans multi-step work better, and mail summaries and drafts wait for it too.',
      efforts: EFFORTS,
    },
    {
      tier: 'small',
      title: 'Small',
      note: 'Quick, one-shot work as you type.',
      info: 'Filling in fields and suggesting things as you type, sorting mail, and suggesting short replies. It never falls back to a bigger model: a bill at the assistant’s rates for every keystroke is not one anybody agreed to.',
      fresh: { model: 'gpt-5.1-nano', temperature: 0, maxTokens: 1024, reasoningEffort: null },
      off: 'Off: none of this is done. It never falls back to a bigger model.',
      placeholder: 'gpt-5.1-nano',
      effortHint:
        'Low at most: these run as you type, and thinking comes out of the few tokens and seconds a quick answer is given.',
      efforts: SMALL_EFFORTS,
    },
    {
      tier: 'voiceMode',
      title: 'Voice mode',
      note: 'Spoken turns: voice mode, calls and voice messages.',
      info: 'What answers when you talk rather than type.',
      fresh: { model: 'gpt-5.1-mini', temperature: null, maxTokens: null, reasoningEffort: 'low' },
      off: 'Off: spoken turns use the Medium model and its reasoning effort.',
      placeholder: 'gpt-5.1-mini',
      effortHint:
        'How long it thinks before it speaks. Low is enough to understand the request and its consequences without a long wait.',
      efforts: EFFORTS,
    },
  ]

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

  /** A decision model's own timing, by id: what "Check speed" last said. */
  let timing = $state<string | null>(null)
  let timed = $state<Record<string, string>>({})

  async function checkSpeed(id: string) {
    timing = id
    try {
      const b = await models.benchmarkLocal(id)
      const seconds = b.msPerMessage / 1000
      // A model on a graphics card takes a tenth of a second or so.
      const time =
        seconds < 1
          ? `${Math.max(10, Math.round(b.msPerMessage / 10) * 10)} ms`
          : `${seconds < 10 ? seconds.toFixed(1) : Math.round(seconds)} s`
      timed = {
        ...timed,
        [id]: `About ${time} a message on ${b.gpu ?? "this computer's processor"}.`,
      }
    } catch (e) {
      timed = { ...timed, [id]: e instanceof Error ? e.message : String(e) }
    } finally {
      timing = null
    }
  }

  async function onLocal(action: () => Promise<void>) {
    clearNotice()
    // The machine's engines and disk are the server's administrator's: the
    // server refuses these for a person too, and this says why before asking.
    if (app.onSharedServer) {
      problem = "Set by the server's administrator."
      return
    }
    try {
      await action()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    }
  }

  /** The request formats a provider takes; a model here takes none. */
  const DECISION_APIS: { value: DecisionApi; label: string }[] = [
    { value: 'typeSafe', label: 'TypeSafe System One (Jev, and Jev on OpenRouter)' },
    { value: 'openAi', label: 'OpenAI Decisions' },
    { value: 'google', label: 'Gemini Decisions' },
    { value: 'llm', label: 'A language model (any OpenAI-compatible chat address)' },
  ]

  function configOf(tier: LangTier): LLMConfig | null {
    return draft?.[tier] ?? null
  }

  /** Where the tier points as saved -- what a key command acts on. */
  function savedEndpoint(tier: LangTier): string | null {
    const saved = models.settings?.[tier]
    return saved ? endpointOf(saved.baseUrl) : null
  }

  /**
   * Every card in the draft pointing at `endpoint`, but `except` -- the cards
   * that share its key. The speech card is one: OpenAI speech is at the
   * address an OpenAI language model is, so the two have one key.
   */
  function cardsAt(endpoint: string | null, except: string): string[] {
    if (!endpoint || !draft) return []
    const at: string[] = []
    for (const c of CARDS) {
      const config = configOf(c.tier)
      if (config && endpointOf(config.baseUrl) === endpoint) at.push(c.title)
    }
    if (draft.decision && decisionEndpointOf(draft.decision) === endpoint) at.push('Decision')
    if (draft.speech && speechEndpointOf(draft.speech.transcriber) === endpoint) at.push('Speech')
    if (draft.voice && voiceEndpointOf(draft.voice.synthesiser) === endpoint) at.push('Voice')
    if (draft.image && imageEndpointOf(draft.image.generator) === endpoint) at.push('Image')
    return at.filter((title) => title !== except)
  }

  /** The other cards at the same address as this tier, which share its key. */
  function sharing(card: Card): string[] {
    const mine = configOf(card.tier)
    return mine ? cardsAt(endpointOf(mine.baseUrl), card.title) : []
  }

  // ── Speech ───────────────────────────────────────────────────────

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

  const speechKit = $derived(speechInfo('speechKit'))

  /** Where the speech card points as saved -- what its key commands act on. */
  const savedSpeechEndpoint = $derived(
    models.settings?.speech ? speechEndpointOf(models.settings.speech.transcriber) : null,
  )

  /** A recogniser's own timing, by id: what "Check speed" last said. */
  let speechTiming = $state<string | null>(null)
  let speechTimed = $state<Record<string, string>>({})

  async function checkSpeechSpeed(id: string) {
    speechTiming = id
    try {
      const b = await models.benchmarkSpeech(id)
      const slow = isTooSlow(b.realtimeFactor)
        ? ' — a provider will be faster on this machine.'
        : ''
      speechTimed = { ...speechTimed, [id]: formatRealtimeFactor(b.realtimeFactor, b.gpu) + slow }
    } catch (e) {
      speechTimed = { ...speechTimed, [id]: e instanceof Error ? e.message : String(e) }
    } finally {
      speechTiming = null
    }
  }

  let testingSpeech = $state(false)
  let speechTested = $state<string | null>(null)

  /** Ask the saved speech model to prove it works. */
  async function testSpeech() {
    testingSpeech = true
    speechTested = null
    try {
      await models.testSpeech()
      speechTested = 'Working.'
    } catch (e) {
      speechTested = e instanceof Error ? e.message : String(e)
    } finally {
      testingSpeech = false
    }
  }

  /**
   * Meeting notes say whether they could run from the speech model, in a view
   * of their own that the offer banner reads too. Read again once the speech
   * model may have changed, if anything has it loaded.
   */
  function speechChanged() {
    if (meetings.view) void meetings.reload()
  }

  /** The speech card as drafted differs from what is saved -- and Test tries
   *  what is saved. */
  const speechUnsaved = $derived(
    JSON.stringify(draft?.speech ?? null) !== JSON.stringify(models.settings?.speech ?? null),
  )

  // ── Voice ────────────────────────────────────────────────────────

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

  type Speaker = { value: number; accent: 'American' | 'British'; label: string }

  /** Phonon's speakers, as people see them: a name and how it sounds, listed
   *  under their accent. The order is
   *  `jatayu_core::speech::PHONON_SPEAKERS`'s -- a test in
   *  `jatayu-service` (`speech::synth::local`) holds this list to it --
   *  and `value` is the index the voice is asked for by. */
  const PHONON_SPEAKERS: Speaker[] = (
    [
      ['Harper', 'American', 'woman'],
      ['Everly', 'American', 'woman'],
      ['Hadley', 'American', 'woman'],
      ['Delia', 'American', 'woman'],
      ['Juniper', 'American', 'young woman'],
      ['Miles', 'American', 'young man'],
      ['Preston', 'American', 'man'],
      ['Trevor', 'American', 'man'],
      ['Easton', 'American', 'young man'],
      ['Micah', 'American', 'young man'],
      ['Zoey', 'American', 'upbeat woman'],
      ['Russell', 'American', 'energetic man'],
      ['Maeve', 'British', 'woman'],
      ['Bryony', 'British', 'woman'],
      ['Imogen', 'British', 'woman'],
      ['Pippa', 'British', 'woman'],
      ['Lottie', 'British', 'young woman'],
      ['Freya', 'British', 'young woman'],
      ['Elodie-Rose', 'British', 'young woman'],
      ['Edwin', 'British', 'man'],
      ['Hugh', 'British', 'man'],
      ['Spencer', 'British', 'man'],
      ['Toby', 'British', 'man'],
      ['Teddy', 'British', 'young man'],
      ['Alfie', 'British', 'young man'],
    ] as [string, 'American' | 'British', string][]
  ).map(([name, accent, sounds], value) => ({
    value,
    accent,
    label: `${name} · ${sounds}`,
  }))

  /** Kokoro's speakers, in `jatayu_core::speech::KOKORO_SPEAKERS`' order,
   *  which the same test holds this list to. The prefix of each name says who
   *  it is (`af` an American woman, `bm` a British man); the last column is
   *  hexgrad's own grade of how good each sounds, in words -- blank for the
   *  middling ones. */
  const KOKORO_SPEAKERS: Speaker[] = (
    [
      ['af_alloy', 'American', ''],
      ['af_aoede', 'American', ''],
      ['af_bella', 'American', 'very good'],
      ['af_heart', 'American', 'the best'],
      ['af_jessica', 'American', 'rough'],
      ['af_kore', 'American', ''],
      ['af_nicole', 'American', 'good, soft'],
      ['af_nova', 'American', ''],
      ['af_river', 'American', 'rough'],
      ['af_sarah', 'American', ''],
      ['af_sky', 'American', ''],
      ['am_adam', 'American', 'rough'],
      ['am_echo', 'American', 'rough'],
      ['am_eric', 'American', 'rough'],
      ['am_fenrir', 'American', ''],
      ['am_liam', 'American', 'rough'],
      ['am_michael', 'American', ''],
      ['am_onyx', 'American', 'rough'],
      ['am_puck', 'American', ''],
      ['am_santa', 'American', 'rough'],
      ['bf_alice', 'British', 'rough'],
      ['bf_emma', 'British', 'good'],
      ['bf_isabella', 'British', ''],
      ['bf_lily', 'British', 'rough'],
      ['bm_daniel', 'British', 'rough'],
      ['bm_fable', 'British', ''],
      ['bm_george', 'British', ''],
      ['bm_lewis', 'British', 'rough'],
    ] as [string, 'American' | 'British', string][]
  ).map(([id, accent, grade], value) => {
    const name = id.slice(3, 4).toUpperCase() + id.slice(4)
    const who = id[1] === 'f' ? 'woman' : 'man'
    return { value, accent, label: [name, who, grade].filter(Boolean).join(' · ') }
  })

  /** The voices on this computer, by `LocalVoice`: what the picker calls
   *  them, their speakers, and the one each starts at. */
  const LOCAL_VOICES: Record<
    LocalVoice,
    { name: string; speakers: Speaker[]; defaultSpeaker: number }
  > = {
    phonon: { name: 'Phonon 31M', speakers: PHONON_SPEAKERS, defaultSpeaker: 0 },
    kokoro: { name: 'Kokoro 82M', speakers: KOKORO_SPEAKERS, defaultSpeaker: 3 },
  }

  /** Whether the speech model is told a language other than English -- one
   *  the built-in voice, which speaks only English, would read wrongly. */
  function speaksOtherThanEnglish(language: string | null | undefined): boolean {
    const code = (language ?? '').trim().toLowerCase()
    return code !== '' && !code.startsWith('en')
  }

  /** What to call where the voice is made, in a sentence. */
  function voiceProviderLabel(t: SynthesiserConfig): string {
    if (t.type === 'local') return 'this computer'
    if (t.type === 'builtin') return 'this device'
    if (t.type === 'openAi') return 'OpenAI'
    if (t.type === 'google') return 'Google'
    const endpoint = voiceEndpointOf(t)
    return endpoint ? providerLabel(endpoint) : 'a compatible server'
  }

  /** Where the voice card points as saved -- what its key commands act on. */
  const savedVoiceEndpoint = $derived(
    models.settings?.voice ? voiceEndpointOf(models.settings.voice.synthesiser) : null,
  )

  let tryingVoice = $state(false)
  let voiceTried = $state<string | null>(null)

  // ── Pronunciations ───────────────────────────────────────────────────
  //
  // How every voice says a word it would say wrong. Kept with the
  // assistant's settings, not in this pane's draft: the list changes on its
  // own -- the assistant saves one when you tell it a word is said
  // differently -- so what is drawn is what the store last heard, and each
  // button saves at once, as the safe websites do in the assistant's pane.
  void agent.loadSettings()
  const pronunciations = $derived(agent.settings?.pronunciations ?? [])
  let sayWord = $state('')
  let saySound = $state('')
  let sayError = $state<string | null>(null)
  let sayBusy = $state(false)

  async function addPronunciation() {
    const word = sayWord.trim()
    const say = saySound.trim()
    if (!word || !say || sayBusy) return
    sayBusy = true
    sayError = null
    try {
      await agent.setPronunciation(word, say)
      sayWord = ''
      saySound = ''
    } catch (e) {
      // A locked vault goes to the lock screen; anything else is the
      // backend's own sentence, beside the boxes it is about, and what was
      // typed stays so it can be put right.
      if (isLocked(e)) await handle(e)
      else sayError = errorMessage(e)
    } finally {
      sayBusy = false
    }
  }

  async function removePronunciation(word: string) {
    if (sayBusy) return
    sayBusy = true
    sayError = null
    try {
      await agent.removePronunciation(word)
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else sayError = errorMessage(e)
    } finally {
      sayBusy = false
    }
  }

  /** Say a sentence in the saved voice, and wait until it has been said. */
  async function tryVoice() {
    tryingVoice = true
    voiceTried = null
    try {
      const url = await models.sampleVoice()
      try {
        const audio = new Audio(url)
        await new Promise<void>((resolve, reject) => {
          audio.onended = () => resolve()
          audio.onerror = () => reject(new Error('The sample could not be played.'))
          audio.play().catch(reject)
        })
      } finally {
        URL.revokeObjectURL(url)
      }
    } catch (e) {
      voiceTried = e instanceof Error ? e.message : String(e)
    } finally {
      tryingVoice = false
    }
  }

  /** The voice card as drafted differs from what is saved -- and Try it
   *  uses what is saved. */
  const voiceUnsaved = $derived(
    JSON.stringify(draft?.voice ?? null) !== JSON.stringify(models.settings?.voice ?? null),
  )

  // ── Image ────────────────────────────────────────────────────────

  type ImageChoice = 'openAi' | 'google' | 'compatible' | LocalImageModel

  const IMAGE_CHOICES: { kind: ImageChoice; label: string }[] = [
    { kind: 'openAi', label: 'OpenAI' },
    { kind: 'google', label: 'Google' },
    { kind: 'compatible', label: 'Compatible server' },
    { kind: 'flux2KleinQ4', label: 'FLUX.2 Klein' },
    { kind: 'zImageTurboQ4', label: 'Z-Image Turbo' },
  ]

  function toggleImage(on: boolean) {
    if (!draft) return
    draft.image = !on ? null : { generator: { type: 'local', model: 'flux2KleinQ4' } }
  }

  function chooseImage(kind: ImageChoice) {
    if (!draft?.image) return
    if (imageChoiceOn(draft.image.generator, kind)) return
    draft.image.generator =
      kind === 'openAi'
        ? { type: 'openAi', model: OPENAI_IMAGE_MODELS[0] }
        : kind === 'google'
          ? { type: 'google', model: GOOGLE_IMAGE_MODELS[0] }
          : kind === 'compatible'
            ? { type: 'compatible', baseUrl: '', model: '' }
            : { type: 'local', model: kind }
  }

  function imageChoiceOn(g: ImageGeneratorConfig, kind: ImageChoice): boolean {
    if (kind === 'openAi' || kind === 'google' || kind === 'compatible') return g.type === kind
    return g.type === 'local' && g.model === kind
  }

  /** What to call where the pictures are made, in a sentence. */
  function imageProviderLabel(g: ImageGeneratorConfig): string {
    if (g.type === 'local') return 'this computer'
    if (g.type === 'openAi') return 'OpenAI'
    if (g.type === 'google') return 'Google'
    const endpoint = imageEndpointOf(g)
    return endpoint ? providerLabel(endpoint) : 'a compatible server'
  }

  const savedImageEndpoint = $derived(
    models.settings?.image ? imageEndpointOf(models.settings.image.generator) : null,
  )

  let makingImage = $state(false)
  let imageTried = $state<string | null>(null)
  let imageUrl = $state<string | null>(null)
  let imagePrompt = $state('A red fox in an autumn forest')

  const imageUnsaved = $derived(
    JSON.stringify(draft?.image ?? null) !== JSON.stringify(models.settings?.image ?? null),
  )

  /** Set once the pane is gone, so a picture that arrives after is let go
   *  rather than kept for the life of the window. */
  let gone = false

  async function tryImage() {
    makingImage = true
    imageTried = null
    if (imageUrl) URL.revokeObjectURL(imageUrl)
    imageUrl = null
    try {
      const url = await models.generateImage(imagePrompt)
      if (gone) URL.revokeObjectURL(url)
      else imageUrl = url
    } catch (e) {
      imageTried = e instanceof Error ? e.message : String(e)
    } finally {
      makingImage = false
    }
  }

  onDestroy(() => {
    gone = true
    if (imageUrl) URL.revokeObjectURL(imageUrl)
  })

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

  /** The providers a language model can be at, and "Custom" for an address
   *  typed under Advanced, so that the row never stands empty. */
  function providersFor(url: string) {
    const known = KNOWN_LLM_ENDPOINTS.map((p) => ({ value: p.url, label: p.label }))
    return known.some((p) => p.value === url) ? known : [...known, { value: url, label: 'Custom' }]
  }

  function sharedNote(provider: string, shared: string[]): string {
    return `For ${provider}${shared.length ? `, shared with ${shared.join(' and ')}` : ''}`
  }

  async function save() {
    if (!draft) return
    clearNotice()
    const refused = openRouterRefused($state.snapshot(draft))
    if (refused) {
      problem = refused
      return
    }
    saving = true
    try {
      // The addresses first, then the keys: a key is stored for the address
      // its card points at *as saved*, so saving it first would file it under
      // the old one.
      await models.save($state.snapshot(draft))
      for (const card of CARDS) {
        const key = keys[card.tier].trim()
        if (key && draft[card.tier]) await models.setKey(card.tier, key)
      }
      if (keys.decision.trim() && draft.decision && draft.decision.api !== 'local') {
        await models.setKey('decision', keys.decision.trim())
      }
      if (keys.speech.trim() && draft.speech && speechEndpointOf(draft.speech.transcriber)) {
        await models.setKey('speech', keys.speech.trim())
      }
      if (keys.voice.trim() && draft.voice && voiceEndpointOf(draft.voice.synthesiser)) {
        await models.setKey('voice', keys.voice.trim())
      }
      if (keys.image.trim() && draft.image && imageEndpointOf(draft.image.generator)) {
        await models.setKey('image', keys.image.trim())
      }
      keys = { ...NO_KEYS }
      saves += 1
      draft = structuredClone($state.snapshot(models.settings!))
      speechChanged()
      say('Saved.')
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    } finally {
      saving = false
    }
  }

  async function removeKey(tier: ModelSlot) {
    clearNotice()
    try {
      await models.clearKey(tier)
      if (tier === 'speech') speechChanged()
    } catch (e) {
      problem = e instanceof Error ? e.message : String(e)
    }
  }
</script>

{#snippet serverBadge()}<span class="server-badge">The server’s</span>{/snippet}

<!-- What a model on this computer can be told to do: fetch it, stop, time it,
     throw it away. -->
{#snippet download(
  info: LocalModelInfo | undefined,
  cancel: () => Promise<void>,
  remove: () => Promise<void>,
  get: () => Promise<void>,
  check?: { busy: boolean; run: () => Promise<void> },
)}
  {#if info?.progress}
    <div class="progress">
      <Meter
        label="Downloading"
        value={info.progress.done / info.progress.total}
        note={`${humanBytes(info.progress.done)} of ${humanBytes(info.progress.total)}`}
      />
      <button class="btn btn-sm" onclick={() => void onLocal(cancel)}>Cancel</button>
    </div>
  {:else if info?.installed}
    {#if check}
      <button class="btn btn-sm" disabled={check.busy} onclick={() => void check.run()}>
        {check.busy ? 'Checking…' : 'Check speed'}
      </button>
    {/if}
    <button class="btn btn-sm btn-ghost-danger" onclick={() => void onLocal(remove)}>Delete</button>
  {:else}
    <button class="btn btn-sm btn-outline" onclick={() => void onLocal(get)}>Download</button>
  {/if}
{/snippet}

{#snippet failed(error: string | null | undefined)}
  {#if error}<p class="set-pad set-problem">The download failed: {error}</p>{/if}
{/snippet}

<!-- The kit, wherever speech is chosen: for the vault, or for this device alone. -->
{#snippet speechKitRow()}
  {#if speechKit}
    {@const kit = speechKit}
    <div>
      <SettingRow
        label="Speech kit"
        hint={`${kit.description} · ${humanBytes(kit.bytes)}`}
        info="Needed whichever way speech becomes text: it finds the speech in a call before anything is transcribed, and tells voices apart."
      >
        {@render download(
          kit,
          () => models.cancelSpeech(kit.id),
          () => models.deleteSpeech(kit.id),
          () => models.downloadSpeech(kit.id),
        )}
      </SettingRow>
      {@render failed(kit.error)}
    </div>
  {/if}
{/snippet}

<!-- A model's name: free text, with what the provider lists offered. -->
{#snippet nameRow(
  id: string,
  value: string,
  placeholder: string | undefined,
  names: string[],
  set: (v: string) => void,
  label = 'Model name',
)}
  <SettingRow {label} for={id} stack>
    <input
      {id}
      class="field"
      list="{id}-names"
      {value}
      {placeholder}
      autocomplete="off"
      spellcheck="false"
      oninput={(e) => set(e.currentTarget.value)}
    />
    <datalist id="{id}-names">
      {#each names as name (name)}<option value={name}></option>{/each}
    </datalist>
  </SettingRow>
{/snippet}

{#if !models.supported}
  <p class="hint">
    This vault's storage does not carry the assistant, so there is no model to configure. A SQLite
    or Postgres vault does.
  </p>
{:else if !draft && models.error}
  <p class="hint">Where the models are could not be read: {models.error}</p>
{:else if !draft}
  <Loading centred />
{:else}
  <SubTabs tabs={SUBS} bind:value={sub} label="Kinds of model" />

  <!-- Their month so far against what the administrator allows: counts only. -->
  {#if app.onSharedServer}
    <div class="above">
      <p class="hint">
        The administrator’s models answer for any you do not choose here. Downloading, deleting and
        timing models on the server’s computer is the administrator’s.
      </p>
      <UsageCard />
    </div>
  {/if}

  {#if sub === 'language'}
    <SettingsSection title="OpenRouter">
      {#if routerKeyed}
        {@const left = account ? creditLeft(account) : null}
        <SettingRow
          label={account && left == null ? 'Credit used' : 'Credit left'}
          hint={account
            ? [
                account.label ? `On the key “${account.label}”.` : '',
                account.isFreeTier ? 'This account is on the free tier.' : '',
              ]
                .join(' ')
                .trim()
            : accountError
              ? `The account could not be read: ${accountError}`
              : 'Reading the account…'}
        >
          {#if account}
            <span class="set-value">{dollars(left ?? account.usage)}</span>
          {/if}
          <button class="btn btn-sm btn-outline" onclick={() => void addCredit()}>Add credit</button
          >
        </SettingRow>
        <SettingRow
          label="Use OpenRouter for everything"
          hint="Large, Medium, Small and pictures will send your data there. Saves at once."
        >
          <button
            class="btn btn-sm btn-outline"
            disabled={routerBusy}
            onclick={() => (confirmEverywhere = true)}>Use everywhere</button
          >
        </SettingRow>
        {#if canConnect}
          <SettingRow label="Connection">
            <button
              class="btn btn-sm btn-outline"
              disabled={routerBusy}
              onclick={() => void connectRouter()}
            >
              {routerBusy ? 'Waiting for OpenRouter…' : 'Reconnect'}
            </button>
          </SettingRow>
        {/if}
      {:else if canConnect}
        <SettingRow label="One account for every model" hint="No key to copy.">
          <button
            class="btn btn-primary"
            disabled={routerBusy}
            onclick={() => void connectRouter()}
          >
            {routerBusy ? 'Waiting for OpenRouter…' : 'Connect OpenRouter'}
          </button>
        </SettingRow>
      {/if}
      <p class="set-pad">{OPENROUTER_PRIVACY}</p>
    </SettingsSection>

    {#each CARDS as card (card.tier)}
      {@const config = configOf(card.tier)}
      <SettingsSection
        title={card.title}
        note={card.note}
        info={card.info}
        aside={models.serverOwns(card.tier) ? serverBadge : undefined}
      >
        {#if card.fresh}
          <SwitchRow
            label="Use its own model"
            hint={config ? null : card.off}
            checked={config != null}
            onchange={(on: boolean) => toggle(card, on)}
          />
        {/if}
        {#if config}
          {@const local = isLoopback(config.baseUrl)}
          {@const keyed = models.hasKey(config)}
          {@const shared = sharing(card)}
          {@const url = config.baseUrl ?? ''}
          <ChoiceRow
            label="Provider"
            hint={local
              ? 'Runs on your own machine, so nothing is sent.'
              : 'What you ask it about is sent to this provider.'}
            value={url}
            options={providersFor(url)}
            onchange={(v: string) => (config.baseUrl = v || null)}
          />
          {@render nameRow(
            `model-${card.tier}`,
            config.model,
            card.placeholder,
            namesAt('chat', endpointOf(config.baseUrl)),
            (v) => (config.model = v),
          )}
          {#if atOpenRouter(config.baseUrl) && openRouterModelRefusal(config.model)}
            <p class="set-pad set-problem" role="alert">{openRouterModelRefusal(config.model)}</p>
          {/if}
          {#key `${saves} ${url}`}
            <SecretRow
              label="API key"
              hint={!keyed && !local && shared.length
                ? `One key serves ${card.title} and ${shared.join(' and ')}.`
                : null}
              stored={keyed}
              storedNote={sharedNote(providerLabel(config.baseUrl), shared)}
              placeholder={local ? 'Not needed for a model on this machine' : 'sk-…'}
              value={keys[card.tier]}
              oninput={(k: string) => (keys[card.tier] = k)}
              onremove={savedEndpoint(card.tier) === endpointOf(config.baseUrl)
                ? () => removeKey(card.tier)
                : undefined}
            />
          {/key}
        {/if}
        {#if card.tier === 'small'}
          <LinkRow
            label="What uses the Small model"
            hint="Chosen app by app in AI features, each switch saying what it sends."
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
              hint="Any OpenAI-compatible server. Empty means OpenAI itself."
              info="Anything that speaks the OpenAI chat API works. Google’s and Anthropic’s do, at the addresses their provider choice fills in."
              value={config.baseUrl ?? ''}
              placeholder="https://api.openai.com/v1"
              oninput={(v: string) => (config.baseUrl = v.trim() || null)}
            />
            <ChoiceRow
              label="Reasoning effort"
              hint="Higher is slower and costs more."
              info={`${card.effortHint} The provider’s default can be no thinking at all.`}
              value={config.reasoningEffort ?? ''}
              options={[{ value: '', label: 'Provider’s default' }, ...card.efforts]}
              onchange={(v: string) =>
                (config.reasoningEffort = (v || null) as ReasoningEffort | null)}
            />
          </Advanced>
        {/if}
      </SettingsSection>
    {/each}
  {/if}

  {#if sub === 'decision'}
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
            ...(models.localDecisions || here
              ? [{ value: 'local', label: 'On this computer' }]
              : []),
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
                  {@render download(
                    m,
                    () => models.cancelLocal(m.id),
                    () => models.deleteLocal(m.id),
                    () => models.downloadLocal(m.id),
                    { busy: timing === m.id, run: () => checkSpeed(m.id) },
                  )}
                </PickRow>
                {@render failed(m.error)}
              </div>
            {/each}
          </div>
          <p class="set-pad">
            No account’s “I understand” is needed, only sorting switched on under AI features.
            Nothing is sorted until the model is downloaded. It is let go of after 15 minutes
            unused.
          </p>
        {:else}
          {@const endpoint = decisionEndpointOf(decision) ?? ''}
          {@const local = isLoopback(decision.url)}
          {@const keyed = models.hasKeyAt(endpoint)}
          {@render nameRow(
            'model-decision',
            decision.model,
            decision.api === 'llm'
              ? (draft.small?.model ?? 'gpt-6-luna')
              : KNOWN_DECISION_ENDPOINTS.find((k) => k.api === decision.api)?.model,
            namesAt(decision.api === 'llm' ? 'chat' : 'decision', endpoint),
            (v) => (decision.model = v),
          )}
          {#key `${saves} ${endpoint}`}
            <SecretRow
              label="API key"
              stored={keyed}
              storedNote={`For ${decisionProviderLabel(decision)}${decision.api === 'llm' ? ', shared with the language models there' : ''}`}
              placeholder={local ? 'Not needed for a model on this machine' : 'Its API key'}
              value={keys.decision}
              oninput={(k: string) => (keys.decision = k)}
              onremove={models.settings?.decision &&
              decisionEndpointOf(models.settings.decision) === endpoint
                ? () => removeKey('decision')
                : undefined}
            />
          {/key}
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
  {/if}

  {#if sub === 'speech'}
    <SettingsSection
      title="Speech to text"
      info="Meeting notes, voice typing and anything else in Jatayu that listens use this one model and key. A recorded call has its silence cut on this computer first."
      aside={models.serverOwns('speech') ? serverBadge : undefined}
    >
      <SwitchRow
        label="Use a speech model"
        hint={draft.speech
          ? null
          : 'Off: nothing turns speech into text, so meeting notes cannot be switched on.'}
        checked={draft.speech != null}
        onchange={(on: boolean) => toggleSpeech(on)}
      />
      {#if draft.speech}
        {@const speech = draft.speech}
        {@const t = speech.transcriber}
        {@const endpoint = speechEndpointOf(t)}
        {@const keyed = endpoint != null && models.hasKeyAt(endpoint)}
        {@const shared = cardsAt(endpoint, 'Speech')}
        {@const needsKey =
          t.type === 'openAi' ||
          t.type === 'google' ||
          (t.type === 'compatible' && !!endpoint && !isLoopback(endpoint))}

        {@render speechKitRow()}

        <ChoiceRow
          label="Where speech becomes text"
          hint={t.type === 'local'
            ? 'Runs here, so a call never leaves this computer.'
            : needsKey
              ? `Calls, voice typing and anything else that listens send speech to ${speechProviderLabel(t)}.`
              : endpoint
                ? 'Audio never leaves this computer: the server runs here.'
                : null}
          value={t.type}
          options={[
            ...(models.localSpeech || t.type === 'local'
              ? [{ value: 'local' as const, label: 'On this computer' }]
              : []),
            ...SPEECH_CHOICES.map((c) => ({ value: c.kind, label: c.label })),
          ]}
          onchange={(v: TranscriberConfig['type']) => v !== 'builtin' && chooseTranscriber(v)}
        />

        {#if t.type === 'local'}
          {#if !models.localSpeech}
            <p class="set-pad">
              This copy of Jatayu cannot run a recogniser itself. Choose a provider above.
            </p>
          {/if}
          <div role="radiogroup" aria-label="Recogniser on this computer" class="set-rows">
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
                  {@render download(
                    info,
                    () => models.cancelSpeech(m.id),
                    () => models.deleteSpeech(m.id),
                    () => models.downloadSpeech(m.id),
                    { busy: speechTiming === m.id, run: () => checkSpeechSpeed(m.id) },
                  )}
                </PickRow>
                {@render failed(info?.error)}
              </div>
            {/each}
          </div>
          <p class="set-pad">
            Nothing is transcribed until the chosen model and the speech kit are both downloaded.
          </p>
        {:else if t.type === 'openAi'}
          {@render nameRow(
            'model-speech',
            t.model,
            'gpt-4o-transcribe-diarize',
            namesAt('transcription', endpoint, ['gpt-4o-transcribe-diarize', 'gpt-4o-transcribe']),
            (v) => (t.model = v),
          )}
        {:else if t.type === 'google'}
          {@render nameRow(
            'model-speech',
            t.model,
            'gemini-2.5-flash',
            namesAt('transcription', endpoint, ['gemini-2.5-flash']),
            (v) => (t.model = v),
          )}
        {:else if t.type === 'compatible'}
          {@render nameRow(
            'model-speech',
            t.model,
            'whisper-1',
            namesAt('transcription', endpoint),
            (v) => (t.model = v),
          )}
        {/if}

        {#if t.type !== 'local'}
          {#key `${saves} ${endpoint}`}
            <SecretRow
              label="API key"
              hint={!keyed && needsKey && shared.length
                ? `One key serves Speech and ${shared.join(' and ')}.`
                : null}
              stored={keyed}
              storedNote={sharedNote(speechProviderLabel(t), shared)}
              placeholder={needsKey ? 'Its API key' : 'Not needed for a server on this machine'}
              value={keys.speech}
              oninput={(k: string) => (keys.speech = k)}
              onremove={savedSpeechEndpoint === endpoint ? () => removeKey('speech') : undefined}
            />
          {/key}
        {/if}

        <TextRow
          label="Language"
          hint="A code such as en or de. Empty, the recogniser works out which is spoken."
          value={speech.language ?? ''}
          placeholder="Detect automatically"
          oninput={(v: string) => (speech.language = v.trim() || null)}
        />

        <SettingRow label="Test the speech model" hint="Tries what is saved.">
          <button
            class="btn btn-sm btn-outline"
            disabled={testingSpeech || !models.settings?.speech}
            onclick={() => void testSpeech()}
          >
            {testingSpeech ? 'Testing…' : 'Test'}
          </button>
        </SettingRow>
        {#if speechTested}
          <p class="set-pad" role="status">{speechTested}</p>
        {:else if speechUnsaved}
          <p class="set-pad" role="status">Test tries what is saved, so save first.</p>
        {/if}
        {#if t.type === 'compatible'}
          <Advanced open>
            <TextRow
              label="Server address"
              hint="Anything that speaks OpenAI’s transcription API."
              info="For example whisper.cpp’s server, Speaches, or OpenRouter."
              value={t.baseUrl}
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
  {/if}

  {#if sub === 'voice'}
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
        {@const shared = cardsAt(endpoint, 'Voice')}
        {@const needsKey =
          t.type === 'openAi' ||
          t.type === 'google' ||
          (t.type === 'compatible' && !!endpoint && !isLoopback(endpoint))}

        <LinkRow
          label="Speech model"
          hint="Talking also needs it, and its speech kit: they are how you are heard."
          onclick={() => (sub = 'speech')}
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
                    {@render download(
                      m,
                      () => models.cancelVoice(m.id),
                      () => models.deleteVoice(m.id),
                      () => models.downloadVoice(m.id),
                    )}
                  {/if}
                </PickRow>
                {@render failed(m?.error)}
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
              The speech model is set to “{draft.speech?.language}”, but this voice speaks only
              English, so replies in another language will sound wrong. OpenAI or a compatible
              server above can speak it.
            </p>
          {/if}
        {:else if t.type !== 'builtin'}
          {@const voices = voicesAt(
            endpoint,
            'model' in t ? t.model : '',
            t.type === 'google' ? GOOGLE_VOICES : [],
          )}
          {@render nameRow(
            'model-voice',
            'model' in t ? t.model : '',
            t.type === 'openAi'
              ? 'gpt-4o-mini-tts'
              : t.type === 'google'
                ? 'gemini-3.8-flash-tts'
                : 'kokoro',
            namesAt('speech', endpoint, t.type === 'google' ? ['gemini-3.8-flash-tts'] : []),
            (v) => 'model' in t && (t.model = v),
          )}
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
            {@render nameRow(
              'voice-voice',
              t.voice,
              t.type === 'openAi' ? 'alloy' : 'af_heart',
              voices,
              (v) => (t.voice = v),
              'Voice',
            )}
          {/if}
          {#key `${saves} ${endpoint}`}
            <SecretRow
              label="API key"
              hint={!keyed && needsKey && shared.length
                ? `One key serves Voice and ${shared.join(' and ')}.`
                : null}
              stored={keyed}
              storedNote={sharedNote(voiceProviderLabel(t), shared)}
              placeholder={needsKey ? 'Its API key' : 'Not needed for a server on this machine'}
              value={keys.voice}
              oninput={(k: string) => (keys.voice = k)}
              onremove={savedVoiceEndpoint === endpoint ? () => removeKey('voice') : undefined}
            />
          {/key}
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
            onclick={() => void tryVoice()}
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
                onclick={() => void removePronunciation(p.word)}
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
          bind:value={sayWord}
          placeholder="Siobhan"
          aria-label="The word, as it is written"
          autocomplete="off"
          spellcheck="false"
        />
        <input
          class="field"
          bind:value={saySound}
          placeholder="shiv-AWN"
          aria-label="How it sounds"
          autocomplete="off"
          spellcheck="false"
          onkeydown={(e) => {
            if (e.key !== 'Enter' || e.isComposing) return
            e.preventDefault()
            void addPronunciation()
          }}
        />
        <button
          class="btn btn-outline"
          disabled={sayBusy || !sayWord.trim() || !saySound.trim()}
          onclick={() => void addPronunciation()}
        >
          Add
        </button>
      </div>
      {#if sayError}<p class="set-pad set-problem" role="alert">{sayError}</p>{/if}
    </SettingsSection>
  {/if}

  {#if sub === 'image'}
    <SettingsSection
      title="Image"
      info="What makes a picture when one is asked for. It is set here once, the same way the voice is."
      aside={models.serverOwns('image') ? serverBadge : undefined}
    >
      <SwitchRow
        label="Use an image model"
        hint={draft.image ? null : 'Off: nothing can make a picture.'}
        checked={draft.image != null}
        onchange={(on: boolean) => toggleImage(on)}
      />
      {#if draft.image}
        {@const image = draft.image}
        {@const g = image.generator}
        {@const endpoint = imageEndpointOf(g)}
        {@const keyed = endpoint != null && models.hasKeyAt(endpoint)}
        {@const shared = cardsAt(endpoint, 'Image')}
        {@const needsKey =
          g.type !== 'local' && (g.type !== 'compatible' || (!!endpoint && !isLoopback(endpoint)))}
        <ChoiceRow
          label="Which image model"
          hint={g.type === 'local'
            ? 'Runs on this computer, so the prompt stays here.'
            : needsKey
              ? `The prompt is sent to ${imageProviderLabel(g)}, and the picture comes back.`
              : endpoint
                ? 'The prompt never leaves this computer: the server runs here.'
                : null}
          value={g.type === 'local' ? g.model : g.type}
          options={IMAGE_CHOICES.map((c) => ({ value: c.kind, label: c.label }))}
          onchange={(v: ImageChoice) => chooseImage(v)}
        />

        {#if g.type === 'local'}
          {#each models.imageModels.filter((m) => m.id === 'sdCli' || m.id === g.model) as m (m.id)}
            <div>
              <SettingRow label={m.name} hint={`${m.description} · ${humanBytes(m.bytes)}`}>
                {@render download(
                  m,
                  () => models.cancelImage(m.id),
                  () => models.deleteImage(m.id),
                  () => models.downloadImage(m.id),
                )}
              </SettingRow>
              {@render failed(m.error)}
            </div>
          {/each}
          <p class="set-pad">
            Download the engine and the model first. A picture at 512 pixels can take a few minutes.
          </p>
        {:else}
          {#if g.type === 'openAi'}
            <ChoiceRow
              label="Model name"
              value={g.model}
              options={OPENAI_IMAGE_MODELS.map((name) => ({ value: name, label: name }))}
              onchange={(v: string) => (g.model = v)}
            />
          {:else}
            {@render nameRow(
              'model-image',
              g.model,
              g.type === 'google' ? GOOGLE_IMAGE_MODELS[0] : 'a model name',
              namesAt('image', endpoint, g.type === 'google' ? GOOGLE_IMAGE_MODELS : []),
              (v) => (g.model = v),
            )}
          {/if}
          {#key `${saves} ${endpoint}`}
            <SecretRow
              label="API key"
              hint={!keyed && shared.length
                ? `One key serves Image and ${shared.join(' and ')}.`
                : null}
              stored={keyed}
              storedNote={sharedNote(imageProviderLabel(g), shared)}
              value={keys.image}
              oninput={(k: string) => (keys.image = k)}
              onremove={savedImageEndpoint === endpoint ? () => removeKey('image') : undefined}
            />
          {/key}
        {/if}

        <SettingRow label="Try a prompt" for="image-prompt" hint="Uses what is saved." stack>
          <div class="set-inline">
            <input id="image-prompt" class="field" bind:value={imagePrompt} spellcheck="true" />
            <button
              class="btn btn-outline"
              disabled={makingImage ||
                !models.settings?.image ||
                imageUnsaved ||
                !imagePrompt.trim()}
              onclick={() => void tryImage()}
            >
              {makingImage ? 'Making…' : 'Try it'}
            </button>
          </div>
        </SettingRow>
        {#if imageTried}
          <p class="set-pad" role="status">{imageTried}</p>
        {:else if imageUnsaved}
          <p class="set-pad" role="status">Try it uses what is saved, so save first.</p>
        {/if}
        {#if imageUrl}
          <div class="set-pad"><img class="picture" src={imageUrl} alt={imagePrompt} /></div>
        {/if}
        {#if g.type === 'compatible'}
          <Advanced open>
            <TextRow
              label="Server address"
              hint="Any server that speaks OpenAI’s images API."
              info="OpenRouter works here: its address is https://openrouter.ai/api/v1."
              value={g.baseUrl}
              placeholder="https://openrouter.ai/api/v1"
              oninput={(v: string) => (g.baseUrl = v.trim())}
            />
          </Advanced>
        {/if}
      {/if}
    </SettingsSection>
  {/if}

  <p class="hint foot">
    Keys are encrypted with your vault, and unusable while it is locked. Moving a model to another
    address leaves its key behind; a key no model points at is forgotten when you save.
  </p>

  {#if confirmEverywhere}
    <ConfirmDialog
      title="Use OpenRouter for everything?"
      detail="The Large, Medium, Small and picture models change to OpenRouter ones and are saved at once. What they are asked is then sent to OpenRouter and billed to your account there. Voice mode, speech, voice and decision models stay. Anything here you have not saved is dropped."
      confirmLabel="Use OpenRouter"
      danger={false}
      onconfirm={() => {
        confirmEverywhere = false
        void routerEverywhere()
      }}
      oncancel={() => (confirmEverywhere = false)}
    />
  {/if}

  <SaveBar {dirty} {saving} {notice} {problem} onsave={save} />
{/if}

<style>
  .above {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    margin-bottom: var(--sp-6);
  }
  .above p {
    margin: 0;
  }
  /* Whose the model is, when it is the server's: said next to the title, and
     the person's own choice below it overrides it. */
  .server-badge {
    padding: 1px 7px;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: var(--text-xs);
    color: var(--fg-muted);
  }
  .progress {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 14rem;
  }
  /* A picture at its own size up to the card's width: OpenAI's are 1024
     pixels across, wider than the card. */
  .picture {
    display: block;
    max-width: 100%;
    height: auto;
    border-radius: var(--radius);
  }
  .said {
    margin-left: var(--sp-2);
    color: var(--fg-muted);
  }
  input[type='range'] {
    width: min(14rem, 40vw);
    accent-color: var(--accent);
  }
  .foot {
    margin: var(--sp-6) 0 0;
  }
</style>

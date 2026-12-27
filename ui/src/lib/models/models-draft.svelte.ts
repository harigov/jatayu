// What Settings → Models holds while it is open: the draft, the keys typed and
// everything else a tab has on it. The pane makes one and hands it to the tab
// in front, so moving between tabs keeps what was typed, and the one Save at
// the foot saves every tab. What a single tab only reads or edits in place is
// in that tab's component.

import {
  decisionEndpointOf,
  endpointOf,
  imageEndpointOf,
  speechEndpointOf,
  voiceEndpointOf,
} from '../accounts/accounts'
import { api, hasShell, isMock } from '../api'
import { agent } from '../assistant/agent.svelte'
import { errorMessage, handle, isLocked } from '../errors'
import { meetings } from '../meetings/meetings.svelte'
import { formatRealtimeFactor, isTooSlow } from '../meetings/meetings-format'
import { app, quietly } from '../state.svelte'
import type {
  LLMConfig,
  ModelChoice,
  ModelKind,
  ModelSettings,
  ModelSlot,
  OpenRouterAccount,
} from '../types'
import { CARDS, type LangTier } from './language-cards'
import { models } from './models.svelte'
import { canConnectOpenRouter, connectOpenRouter, openRouterModelRefusal } from './openrouter'
import { OPENROUTER_URL } from './providers'

/** Only an app shell knows what this device can hear and speak with; the
 *  browser preview stands in for one. */
export const onDevice = hasShell || isMock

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

const openRouterAddress = endpointOf(OPENROUTER_URL)

/** Whether `baseUrl` is OpenRouter's. */
export function atOpenRouter(baseUrl: string | null | undefined): boolean {
  return endpointOf(baseUrl) === openRouterAddress
}

// ── Names the providers offer ────────────────────────────────────
//
// Every model-name box suggests what its provider lists, once there is a key
// at that address (or the address is this machine). The boxes stay free
// text: a list is a convenience, and a provider that will not give one -- or
// a model too new to be in it -- must not stop anyone typing a name.

/** The ids offered for `kind` at `endpoint`, or `fallback` when the list is not known. */
export function namesAt(
  kind: ModelKind,
  endpoint: string | null,
  fallback: readonly string[] = [],
) {
  const listed = models.choicesFor(kind, endpoint).map((m) => m.id)
  return listed.length > 0 ? listed : [...fallback]
}

/** The voices a speech model offers, when its provider's list says. */
export function voicesAt(endpoint: string | null, model: string, fallback: readonly string[] = []) {
  const choice: ModelChoice | undefined = models
    .choicesFor('speech', endpoint)
    .find((m) => m.id === model)
  return choice?.voices?.length ? choice.voices : [...fallback]
}

export function sharedNote(provider: string, shared: string[]): string {
  return `For ${provider}${shared.length ? `, shared with ${shared.join(' and ')}` : ''}`
}

export class ModelsDraft {
  // ── OpenRouter ───────────────────────────────────────────────────
  //
  // One account for every model. The card is there once OpenRouter's address
  // has a key (however it got there), and says what is left to spend; before
  // that, in the apps that can catch a redirect, it is the one-tap way in.

  /** Whether providers, addresses and keys can be changed from here. */
  get canMove(): boolean {
    return app.mayChangeDestinations
  }

  /** Whether this shell can catch OpenRouter's redirect: the apps, not a browser. */
  canConnect = $state(false)
  readonly routerKeyed = $derived(models.hasKeyAt(openRouterAddress))
  account = $state<OpenRouterAccount | null>(null)
  accountError = $state<string | null>(null)
  routerBusy = $state(false)
  /** It rewrites every model and saves at once, so it is asked first. */
  confirmEverywhere = $state(false)

  // ── The draft ────────────────────────────────────────────────────

  // Edited on a copy. The pane has a Save, so a half-typed base URL must not
  // be what the next message is sent to.
  draft = $state<ModelSettings | null>(null)
  keys = $state<Record<ModelSlot, string>>({ ...NO_KEYS })
  notice = $state<string | null>(null)
  /** What went wrong, which the foot of the page says as an alert. */
  problem = $state<string | null>(null)
  saving = $state(false)
  /** Goes up when the draft is started again, so that a key box opened to
   *  replace a key closes. */
  saves = $state(0)
  // Nothing to save until the draft differs from what the vault holds, or a
  // key has been typed. A key stored or removed with its own button goes
  // straight to the vault and does not count.
  readonly dirty = $derived(
    !!this.draft &&
      !!models.settings &&
      (JSON.stringify($state.snapshot(this.draft)) !==
        JSON.stringify($state.snapshot(models.settings)) ||
        Object.values(this.keys).some((k) => k.trim() !== '')),
  )
  /** Clears "Saved." after a moment, and only that -- see `AgentPanel`. */
  #noticeTimer: ReturnType<typeof setTimeout> | null = null

  // ── What the tabs have on them ───────────────────────────────────

  /** A decision model's own timing, by id: what "Check speed" last said. */
  timing = $state<string | null>(null)
  timed = $state<Record<string, string>>({})
  /** A recogniser's own timing, by id: what "Check speed" last said. */
  speechTiming = $state<string | null>(null)
  speechTimed = $state<Record<string, string>>({})
  testingSpeech = $state(false)
  speechTested = $state<string | null>(null)
  tryingVoice = $state(false)
  voiceTried = $state<string | null>(null)
  sayWord = $state('')
  saySound = $state('')
  sayError = $state<string | null>(null)
  sayBusy = $state(false)
  makingImage = $state(false)
  imageTried = $state<string | null>(null)
  imageUrl = $state<string | null>(null)
  imagePrompt = $state('A red fox in an autumn forest')
  /** Set once the pane is gone, so a picture that arrives after is let go
   *  rather than kept for the life of the window. */
  #gone = false

  constructor() {
    void canConnectOpenRouter()
      .then((ok) => (this.canConnect = ok))
      .catch(quietly)

    // Fresh every time the tab opens, and the draft seeded from that read
    // rather than from whatever was loaded at startup: seeded from the cache,
    // a Save would write back settings another window has changed since, and
    // undo them -- clearing every account's acknowledgement on the way.
    void models.refresh().then((ok) => {
      if (ok && models.settings) this.draft = structuredClone($state.snapshot(models.settings))
    })
    void models.refreshLocal().catch(quietly)
    void models.refreshSpeech().catch(quietly)
    void models.refreshVoice().catch(quietly)
    void models.refreshImages().catch(quietly)
  }

  /** The pane is closing. */
  destroy() {
    if (this.#noticeTimer) clearTimeout(this.#noticeTimer)
    this.#gone = true
    if (this.imageUrl) URL.revokeObjectURL(this.imageUrl)
  }

  async loadAccount() {
    try {
      this.account = await api.openrouterAccount()
      this.accountError = null
    } catch (e) {
      this.account = null
      this.accountError = errorMessage(e)
    }
  }

  /** The vault's settings changed under the draft (the service filled models):
   *  read them again and start the draft from them. */
  async settingsChangedBehindUs() {
    if (await models.refresh()) {
      if (models.settings) this.draft = structuredClone($state.snapshot(models.settings))
      this.keys = { ...NO_KEYS }
      this.saves += 1
    }
    this.speechChanged()
  }

  async routerDo(work: () => Promise<string>) {
    if (this.routerBusy) return
    this.clearNotice()
    this.routerBusy = true
    try {
      const said = await work()
      await this.settingsChangedBehindUs()
      this.say(said)
    } catch (e) {
      this.problem = errorMessage(e)
    } finally {
      this.routerBusy = false
    }
  }

  connectRouter() {
    return this.routerDo(async () => {
      await connectOpenRouter()
      return 'OpenRouter is connected.'
    })
  }

  routerEverywhere() {
    return this.routerDo(async () => {
      await api.openrouterUseEverywhere()
      return 'Deep, Everyday, Fast and Image now use OpenRouter.'
    })
  }

  /**
   * Why the draft cannot be saved because of an OpenRouter model name, or
   * `null`. The service refuses these too; this says it before the Save.
   */
  openRouterRefused(d: ModelSettings): string | null {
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

  say(message: string) {
    this.notice = message
    this.problem = null
    if (this.#noticeTimer) clearTimeout(this.#noticeTimer)
    this.#noticeTimer = setTimeout(() => {
      this.#noticeTimer = null
      this.notice = null
    }, 4000)
  }
  clearNotice() {
    if (this.#noticeTimer) clearTimeout(this.#noticeTimer)
    this.#noticeTimer = null
    this.notice = null
    this.problem = null
  }

  /** Every (kind, address) the draft's cards could ask a list of. */
  listsWanted(d: ModelSettings): [ModelKind, string | null][] {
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

  async checkSpeed(id: string) {
    this.timing = id
    try {
      const b = await models.benchmarkLocal(id)
      const seconds = b.msPerMessage / 1000
      // A model on a graphics card takes a tenth of a second or so.
      const time =
        seconds < 1
          ? `${Math.max(10, Math.round(b.msPerMessage / 10) * 10)} ms`
          : `${seconds < 10 ? seconds.toFixed(1) : Math.round(seconds)} s`
      this.timed = {
        ...this.timed,
        [id]: `About ${time} a message on ${b.gpu ?? 'the processor'}.`,
      }
    } catch (e) {
      this.timed = { ...this.timed, [id]: e instanceof Error ? e.message : String(e) }
    } finally {
      this.timing = null
    }
  }

  async onLocal(action: () => Promise<void>) {
    this.clearNotice()
    // The machine's engines and disk are the server's administrator's: the
    // server refuses these for a person too, and this says why before asking.
    if (app.onSharedServer) {
      this.problem = 'Set by your server’s administrator.'
      return
    }
    try {
      await action()
    } catch (e) {
      this.problem = e instanceof Error ? e.message : String(e)
    }
  }

  configOf(tier: LangTier): LLMConfig | null {
    return this.draft?.[tier] ?? null
  }

  /**
   * Every card in the draft pointing at `endpoint`, but `except` -- the cards
   * that share its key. The speech card is one: OpenAI speech is at the
   * address an OpenAI language model is, so the two have one key.
   */
  cardsAt(endpoint: string | null, except: string): string[] {
    if (!endpoint || !this.draft) return []
    const at: string[] = []
    for (const c of CARDS) {
      const config = this.configOf(c.tier)
      if (config && endpointOf(config.baseUrl) === endpoint) at.push(c.title)
    }
    if (this.draft.decision && decisionEndpointOf(this.draft.decision) === endpoint)
      at.push('Sorting')
    if (this.draft.speech && speechEndpointOf(this.draft.speech.transcriber) === endpoint)
      at.push('Speech')
    if (this.draft.voice && voiceEndpointOf(this.draft.voice.synthesiser) === endpoint)
      at.push('Voice')
    if (this.draft.image && imageEndpointOf(this.draft.image.generator) === endpoint)
      at.push('Image')
    return at.filter((title) => title !== except)
  }

  async checkSpeechSpeed(id: string) {
    this.speechTiming = id
    try {
      const b = await models.benchmarkSpeech(id)
      const slow = isTooSlow(b.realtimeFactor) ? '. A cloud provider would be faster.' : ''
      this.speechTimed = {
        ...this.speechTimed,
        [id]: formatRealtimeFactor(b.realtimeFactor, b.gpu) + slow,
      }
    } catch (e) {
      this.speechTimed = { ...this.speechTimed, [id]: e instanceof Error ? e.message : String(e) }
    } finally {
      this.speechTiming = null
    }
  }

  /** Ask the saved speech model to prove it works. */
  async testSpeech() {
    this.testingSpeech = true
    this.speechTested = null
    try {
      await models.testSpeech()
      this.speechTested = 'It works.'
    } catch (e) {
      this.speechTested = e instanceof Error ? e.message : String(e)
    } finally {
      this.testingSpeech = false
    }
  }

  /**
   * Meeting notes say whether they could run from the speech model, in a view
   * of their own that the offer banner reads too. Read again once the speech
   * model may have changed, if anything has it loaded.
   */
  speechChanged() {
    if (meetings.view) void meetings.reload()
  }

  async addPronunciation() {
    const word = this.sayWord.trim()
    const say = this.saySound.trim()
    if (!word || !say || this.sayBusy) return
    this.sayBusy = true
    this.sayError = null
    try {
      await agent.setPronunciation(word, say)
      this.sayWord = ''
      this.saySound = ''
    } catch (e) {
      // A locked vault goes to the lock screen; anything else is the
      // backend's own sentence, beside the boxes it is about, and what was
      // typed stays so it can be put right.
      if (isLocked(e)) await handle(e)
      else this.sayError = errorMessage(e)
    } finally {
      this.sayBusy = false
    }
  }

  async removePronunciation(word: string) {
    if (this.sayBusy) return
    this.sayBusy = true
    this.sayError = null
    try {
      await agent.removePronunciation(word)
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else this.sayError = errorMessage(e)
    } finally {
      this.sayBusy = false
    }
  }

  /** Say a sentence in the saved voice, and wait until it has been said. */
  async tryVoice() {
    this.tryingVoice = true
    this.voiceTried = null
    try {
      const url = await models.sampleVoice()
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
      this.voiceTried = e instanceof Error ? e.message : String(e)
    } finally {
      this.tryingVoice = false
    }
  }

  async tryImage() {
    this.makingImage = true
    this.imageTried = null
    if (this.imageUrl) URL.revokeObjectURL(this.imageUrl)
    this.imageUrl = null
    try {
      const url = await models.generateImage(this.imagePrompt)
      if (this.#gone) URL.revokeObjectURL(url)
      else this.imageUrl = url
    } catch (e) {
      this.imageTried = e instanceof Error ? e.message : String(e)
    } finally {
      this.makingImage = false
    }
  }

  async save() {
    if (!this.draft) return
    this.clearNotice()
    const refused = this.openRouterRefused($state.snapshot(this.draft))
    if (refused) {
      this.problem = refused
      return
    }
    this.saving = true
    try {
      // The addresses first, then the keys: a key is stored for the address
      // its card points at *as saved*, so saving it first would file it under
      // the old one.
      await models.save($state.snapshot(this.draft))
      for (const card of CARDS) {
        const key = this.keys[card.tier].trim()
        if (key && this.draft[card.tier]) await models.setKey(card.tier, key)
      }
      if (this.keys.decision.trim() && this.draft.decision && this.draft.decision.api !== 'local') {
        await models.setKey('decision', this.keys.decision.trim())
      }
      if (
        this.keys.speech.trim() &&
        this.draft.speech &&
        speechEndpointOf(this.draft.speech.transcriber)
      ) {
        await models.setKey('speech', this.keys.speech.trim())
      }
      if (
        this.keys.voice.trim() &&
        this.draft.voice &&
        voiceEndpointOf(this.draft.voice.synthesiser)
      ) {
        await models.setKey('voice', this.keys.voice.trim())
      }
      if (
        this.keys.image.trim() &&
        this.draft.image &&
        imageEndpointOf(this.draft.image.generator)
      ) {
        await models.setKey('image', this.keys.image.trim())
      }
      this.keys = { ...NO_KEYS }
      this.saves += 1
      this.draft = structuredClone($state.snapshot(models.settings!))
      this.speechChanged()
      this.say('Saved.')
    } catch (e) {
      this.problem = e instanceof Error ? e.message : String(e)
    } finally {
      this.saving = false
    }
  }

  async removeKey(tier: ModelSlot) {
    this.clearNotice()
    try {
      await models.clearKey(tier)
      if (tier === 'speech') this.speechChanged()
    } catch (e) {
      this.problem = e instanceof Error ? e.message : String(e)
    }
  }
}

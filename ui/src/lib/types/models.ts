import type { SpeechConfig, VoiceConfig } from './voice'

// ── Model providers and accounts ─────────────────────────────────────────

export interface OpenRouterBegun {
  url: string
  state: string
}

export interface OpenRouterConnected {
  filled: string[]
}

export interface OpenRouterAccount {
  label?: string | null
  limit?: number | null
  limitRemaining?: number | null
  usage: number
  isFreeTier: boolean
  totalCredits?: number | null
  totalUsage?: number | null
}

/**
 * Which of a person's model slots a server answers for, as
 * `jatayu_core::llm::ModelSources`: the slots they have set nothing for. A
 * personal installation says `shared: false` and lists none. Keyless -- the
 * server's keys never reach a person's vault.
 */
export interface ModelSources {
  shared: boolean
  slots: ModelSlot[]
  /** The server's settings, to draw what those slots are. */
  settings?: ModelSettings
  /** What mail consent to the server's models is stored under. */
  acknowledgement?: string
}

// ── The models ───────────────────────────────────────────────────────────
//
// Mirrors `jatayu_core::llm`. Application settings rather than the
// assistant's: three sizes of work, each with its own endpoint and model.
// Note what is *not* here: an API key. Keys are stored per endpoint and there
// is no command that reads one back; `ModelSettingsView.keyed` says which
// endpoints have one.

/** Which family of API the model is spoken to over. */
export type Provider = 'openAi'

/** Where a model is. A key is found by this half. */
export interface LLMProviderConfig {
  provider: Provider
  /** Overrides the provider default. What points this at a local model. */
  baseUrl: string | null
}

/** Which model to ask, and how to ask it. Carries nothing about where it is. */
export interface LLMModelConfig {
  /** As the endpoint spells it: `gpt-5.1`, `qwen3:32b`. */
  model: string
  temperature: number | null
  maxTokens: number | null
  /** Sent as `reasoning_effort`. `null` sends nothing: the endpoint's default. */
  reasoningEffort: ReasoningEffort | null
}

/** How hard a reasoning model thinks -- `jatayu_core::llm::ReasoningEffort`. */
export type ReasoningEffort = 'none' | 'minimal' | 'low' | 'medium' | 'high' | 'xhigh' | 'max'

/** Which of the three models. */
export type ModelTier = 'large' | 'medium' | 'small'

/** One of the cards in Settings → Models: a tier, the spoken-assistant model,
 *  the decision model, the speech model, the voice, or the image model. */
export type ModelSlot = ModelTier | 'voiceMode' | 'decision' | 'speech' | 'voice' | 'image'

/**
 * How a decision model is reached -- `jatayu_core::llm::DecisionApi`.
 * `typeSafe` is TypeSafe's System One (Jev, directly or through OpenRouter);
 * `openAi` is OpenAI's Decisions API; `local` runs one of the
 * `LocalDecisionModel`s on this computer, sent nothing at all.
 */
/**
 * How a decision model is reached -- `DecisionApi` in `llm.rs`. `google` is the
 * Gemini Decisions API (its `url` is the Gemini API base); `llm` is any
 * OpenAI-compatible language model answering instead (its `url` is a chat base
 * URL, OpenAI's when null, and shares that address's key).
 */
export type DecisionApi = 'typeSafe' | 'openAi' | 'google' | 'llm' | 'local'

/** The decision models that run on this computer -- `LocalDecisionModel::id`. */
export type LocalDecisionModel = 'd3Lite' | 'd3Nano' | 'd3Mini'

/**
 * A decision model: it answers a question with one of a fixed set of options
 * rather than writing. What sorts mail into the Mail sorting categories.
 */
export interface DecisionConfig {
  api: DecisionApi
  /** The full URL requests are posted to. `null`: the API's own maker's.
   *  Always `null` for a model on this computer. */
  url: string | null
  /** The model there -- for `local`, a `LocalDecisionModel`. */
  model: string
}

/** How long a decision model on this computer takes over one message. */
export interface DecisionBenchmark {
  /** How long loading it took, when it was not already in memory. */
  loadMs: number | null
  msPerMessage: number
  /** The graphics card it ran on, by name -- `null` on the processor. */
  gpu: string | null
}

/** One model: where it is, and which to ask there. Flat on the wire. */
export interface LLMConfig extends LLMProviderConfig, LLMModelConfig {}

/** Every model this vault asks for. */
export interface ModelSettings {
  /** Deep research. `null` means research runs on `medium`. */
  large: LLMConfig | null
  /** The assistant: conversations, routines, dreams, meeting notes. */
  medium: LLMConfig
  /**
   * The quick asks, mail sorting, reply suggestions. `null` means those are
   * not done -- deliberately *not* a fallback to `medium`: these run per
   * keystroke-ish interaction, and a blank card that silently billed at the
   * assistant's rates would be a bill nobody could account for.
   */
  small: LLMConfig | null
  /**
   * The assistant's model on a spoken turn -- voice mode at the desk, calls
   * and voice messages. Absent or `null`: those run on `medium` and inherit
   * its reasoning effort. Left out of the record when unset.
   */
  voiceMode?: LLMConfig | null
  /** Sorts mail into the Mail sorting categories, in place of `small`. */
  decision: DecisionConfig | null
  /**
   * Turns speech into text -- meeting notes' calls today, anything that
   * listens later. Absent or `null`: nothing that listens can be switched on.
   * Left out of the record when unset; see `jatayu_core::speech`.
   */
  speech?: SpeechConfig | null
  /**
   * The assistant's voice, for talking to it out loud. Absent or `null`:
   * it cannot talk back. Left out of the record when unset.
   */
  voice?: VoiceConfig | null
  /**
   * Makes a picture. Absent or `null`: nothing can. Left out of the record
   * when unset. See `jatayu_core::imagegen`.
   */
  image?: ImageConfig | null
  /** Internal one-time marker; absent on records written before the default
   *  reasoning effort existed. */
  reasoningDefaults?: boolean | null
}

/** What every models command answers. */
export interface ModelSettingsView {
  settings: ModelSettings
  /** The endpoints, of those `settings` names, that have a key stored --
   *  the speech model's among them. */
  keyed: string[]
  /**
   * What an account's mail acknowledgement must say for its mail to reach
   * these models -- every configured endpoint mail may go to. Stored by a
   * tick as-is. A decision model on this computer is not one, and the speech
   * model never is: it carries no mail.
   */
  acknowledgement: string
  /** Whether this copy of Jatayu can run a decision model itself. */
  localDecisions: boolean
  /** Whether this copy can run a speech recogniser itself. */
  localSpeech: boolean
  /** Whether this copy can speak with a voice of its own. */
  localVoice: boolean
  /** Whether those run on a model server and not on the computer with the
   *  vault: what is heard, said and sorted is then sent there. */
  onModelServer?: boolean
}

/** Where this computer's models run, and its other programs using them: the
 *  app shell's `model_place`. Mirrors `ModelPlace` in
 *  `crates/jatayu-app/src/modelserver.rs`. */
export interface ModelPlace {
  /** The address of the model server in use; null, and they run in Jatayu. */
  server: string | null
  /** Whether other programs on this computer may use the ones in Jatayu. */
  shared: boolean
  /** What another program is told, while it can ask. */
  askAt: string | null
  key: string | null
  /** Why what should be answering is not. */
  problem: string | null
}

/** The picture models that run on this computer --
 *  `jatayu_core::imagegen::LocalImageModel`. */
export type LocalImageModel = 'flux2KleinQ4' | 'zImageTurboQ4'

/** The OpenAI image models the card offers, in list order. */
export const OPENAI_IMAGE_MODELS = ['gpt-image-2.6-flare', 'gpt-image-2.6-sunburst'] as const

/** Who makes a picture -- `jatayu_core::imagegen::ImageGeneratorConfig`. */
export type ImageGeneratorConfig =
  | { type: 'local'; model: LocalImageModel }
  | { type: 'openAi'; model: string }
  /** A Gemini image model at the Google endpoint (the one Google key). */
  | { type: 'google'; model: string }
  /** OpenAI's images request at a base URL of the person's choosing (OpenRouter too). */
  | { type: 'compatible'; baseUrl: string; model: string }

/** Gemini's picture models, newest first -- `GOOGLE_IMAGE_MODELS` in `imagegen.rs`. */
export const GOOGLE_IMAGE_MODELS = [
  'gemini-nano-banana-2.1',
  'gemini-3.1-flash-image',
  'gemini-3.1-flash-lite-image',
] as const

/** The picture model: the seventh card in Settings → Models. */
export interface ImageConfig {
  generator: ImageGeneratorConfig
}

/** One picture from `generate_image` or `render_illustration`, PNG,
 *  base64. */
export interface GeneratedImage {
  png: string
}

/** The shape `generate_image` makes a picture in: square when absent, wide
 *  is 3:2 landscape, tall is 2:3 portrait. */
export type ImageShape = 'square' | 'wide' | 'tall'

/** What `render_illustration`'s source is written in. An SVG is drawn in
 *  the service at once; an HTML page needs Chrome or Chromium. */
export type IllustrationMarkup = 'svg' | 'html'

/** A person's month in the server's models (`usage_this_month`); see `usage.ts`. */
export type UsageSummary = import('../models/usage').UsageSummary

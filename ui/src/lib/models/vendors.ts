// Who answers: one record for each provider this interface knows by name --
// its addresses, what a sentence calls it, what the setup wizard says about
// it and the model names known to suit it. The preset list, the endpoint
// lists and the functions that name a provider from an address are read from
// here, each still matching an address by its own rule
// (`scripts/provider-names.test.mjs`).
//
// Data only, and it imports nothing: `accounts.ts` and `providers.ts` both
// read it. A Rust test (`jatayu-service`, `domains::speech`) reads this file
// to hold the OpenAI, Google and TypeSafe addresses to the service's own.

import type { DecisionApi, ModelKind } from '../types'

/** The presets, in the order the wizard shows them. */
export type ProviderId = 'openai' | 'google' | 'anthropic' | 'openrouter' | 'local' | 'custom'

/** One slot of `ModelSettings` a preset can fill. */
export type SlotId =
  'large' | 'medium' | 'small' | 'voiceMode' | 'decision' | 'speech' | 'voice' | 'image'

/** Where a model's requests go when no base URL is set --
 *  `Provider::OpenAi.default_base_url()` in `crates/jatayu-core/src/llm.rs`. */
export const OPENAI_BASE_URL = 'https://api.openai.com/v1'
export const OPENAI_DECISIONS_URL = 'https://api.openai.com/v1/decisions'
/** Where Google's language models are: its OpenAI-compatible chat address. */
export const GOOGLE_CHAT_URL = 'https://generativelanguage.googleapis.com/v1beta/openai'
/** Where every other Google slot is -- `speech::GOOGLE_ENDPOINT`. */
export const GOOGLE_API_URL = 'https://generativelanguage.googleapis.com/v1beta'
export const ANTHROPIC_URL = 'https://api.anthropic.com/v1'
export const OPENROUTER_URL = 'https://openrouter.ai/api/v1'
export const OPENROUTER_DECISIONS_URL = 'https://openrouter.ai/api/alpha/decisions'
export const TYPESAFE_DECISIONS_URL = 'https://api.typesafe.ai/v1/systemone'
export const OLLAMA_URL = 'http://localhost:11434/v1'
export const LM_STUDIO_URL = 'http://localhost:1234/v1'

/** A decision model offered in one click at a provider. */
export interface VendorDecision {
  label: string
  api: Exclude<DecisionApi, 'local'>
  url: string
  model: string
}

export interface Vendor {
  /** What a sentence calls an address of theirs. */
  name: string
  /** The address of their language models; `null` for OpenAI's own, which is
   *  what an unset base URL means. */
  chatUrl: string | null
}

/** A provider the setup wizard offers. */
export interface PresetVendor extends Vendor {
  id: ProviderId
  label: string
  /** One line under the label. */
  blurb: string
  /** Where its key is made; null when none is needed. */
  keyUrl: string | null
  /** Whether one key is asked for. */
  needsKey: boolean
  /** The slots this provider can fill itself; the rest need another provider or this computer. */
  serves: SlotId[]
  /** The address a key is checked against, and the kind of list read there. */
  listUrl: (kind: ModelKind) => string | null
  /** The names known to suit each tier there, best first. */
  chat?: Record<'large' | 'medium' | 'small', string[]>
}

const ALL_SLOTS: SlotId[] = ['large', 'medium', 'small', 'decision', 'speech', 'voice', 'image']

const openai = {
  id: 'openai',
  name: 'OpenAI',
  label: 'OpenAI',
  blurb: 'One key for everything: chat, mail sorting, listening, a voice and pictures.',
  keyUrl: 'https://platform.openai.com/api-keys',
  needsKey: true,
  serves: ALL_SLOTS,
  chatUrl: null,
  listUrl: () => OPENAI_BASE_URL,
  chat: {
    large: ['gpt-6.2-astra'],
    medium: ['gpt-6.2-sol'],
    small: ['gpt-6-luna'],
  },
  decision: { label: 'OpenAI', api: 'openAi', url: OPENAI_DECISIONS_URL, model: 'gpt-6-luna' },
} satisfies PresetVendor & { decision: VendorDecision }

const google = {
  id: 'google',
  name: 'Google',
  label: 'Google',
  blurb: 'Gemini for chat, mail sorting, listening, a voice and pictures, from one key.',
  keyUrl: 'https://aistudio.google.com/apikey',
  needsKey: true,
  serves: ALL_SLOTS,
  chatUrl: GOOGLE_CHAT_URL,
  listUrl: (kind) => (kind === 'chat' ? GOOGLE_CHAT_URL : GOOGLE_API_URL),
  chat: {
    large: ['gemini-4-hydrogen'],
    medium: ['gemini-4-carbon'],
    small: ['gemini-4-neon'],
  },
  decision: {
    label: 'Gemini Decisions',
    api: 'google',
    url: GOOGLE_API_URL,
    model: 'gemini-decision-1',
  },
} satisfies PresetVendor & { decision: VendorDecision }

const anthropic = {
  id: 'anthropic',
  name: 'Anthropic',
  label: 'Anthropic',
  blurb:
    'Claude for chat and mail sorting. It can’t listen, speak or draw, so those come from elsewhere.',
  keyUrl: 'https://console.anthropic.com/settings/keys',
  needsKey: true,
  serves: ['large', 'medium', 'small', 'decision'],
  chatUrl: ANTHROPIC_URL,
  listUrl: () => ANTHROPIC_URL,
  chat: {
    large: ['claude-opus-5-5'],
    medium: ['claude-sonnet-5-5'],
    small: ['claude-haiku-5-5'],
  },
} satisfies PresetVendor

const openrouter = {
  id: 'openrouter',
  name: 'OpenRouter',
  label: 'OpenRouter',
  blurb: 'One account for models from many companies. Pick any for each kind of work.',
  keyUrl: 'https://openrouter.ai/keys',
  needsKey: true,
  serves: ALL_SLOTS,
  chatUrl: OPENROUTER_URL,
  listUrl: (kind) => (kind === 'decision' ? OPENROUTER_DECISIONS_URL : OPENROUTER_URL),
  chat: {
    large: ['anthropic/claude-opus-5.5', 'openai/gpt-6.2-astra'],
    medium: ['anthropic/claude-sonnet-5.5', 'openai/gpt-6.2-sol'],
    small: ['anthropic/claude-haiku-5.5', 'openai/gpt-6-luna'],
  },
  decision: {
    label: 'Jev on OpenRouter',
    api: 'typeSafe',
    url: OPENROUTER_DECISIONS_URL,
    model: '~typesafe/jev-latest',
  },
} satisfies PresetVendor & { decision: VendorDecision }

/** The preset for models on this computer. Its language models are Ollama's,
 *  so an address of theirs is called that. */
const local = {
  id: 'local',
  name: 'Ollama',
  label: 'Local',
  blurb: 'Everything on this computer, nothing sent anywhere. Chat through Ollama.',
  keyUrl: null,
  needsKey: false,
  serves: ALL_SLOTS,
  chatUrl: OLLAMA_URL,
  listUrl: (kind) => (kind === 'chat' ? OLLAMA_URL : null),
} satisfies PresetVendor

const custom = {
  id: 'custom',
  name: 'Custom',
  label: 'Custom',
  blurb: 'Your own server and key for each kind of work. Any server that works like OpenAI’s.',
  keyUrl: null,
  needsKey: false,
  serves: [],
  chatUrl: null,
  listUrl: () => null,
} satisfies PresetVendor

/** Offered for decisions only. */
const typesafe = {
  name: 'TypeSafe',
  chatUrl: null,
  decision: {
    label: 'Jev, from TypeSafe',
    api: 'typeSafe',
    url: TYPESAFE_DECISIONS_URL,
    model: 'jev-latest',
  },
} satisfies Vendor & { decision: VendorDecision }

/** Offered as a language model's address only. */
const lmStudio = { name: 'LM Studio', chatUrl: LM_STUDIO_URL } satisfies Vendor

export const VENDORS = {
  openai,
  google,
  anthropic,
  openrouter,
  local,
  custom,
  typesafe,
  lmStudio,
}

/** The preset's record. Typed as the interface, so that a field one preset
 *  lacks reads as absent rather than failing to compile. */
export function presetVendor(id: ProviderId): PresetVendor {
  return VENDORS[id]
}

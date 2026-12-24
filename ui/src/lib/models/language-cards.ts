// The cards of Settings → Models → Language: what each size of work is for,
// what it starts as, and the reasoning efforts it offers.

import type { LLMConfig, ModelTier, ReasoningEffort } from '../types'

export type LangTier = ModelTier | 'voiceMode'

export type Card = {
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

export const CARDS: Card[] = [
  {
    tier: 'large',
    title: 'Deep',
    note: 'For long research Jatayu works on by itself.',
    info: 'Jatayu reads web pages and writes what it finds into a note.',
    fresh: { model: 'gpt-5.1', temperature: null, maxTokens: null, reasoningEffort: null },
    off: 'Off: research runs on the Everyday model.',
    placeholder: 'gpt-5.1',
    effortHint:
      'Time spent thinking before it starts. Research runs on its own, so High is worth the cost.',
    efforts: EFFORTS,
  },
  {
    tier: 'medium',
    title: 'Everyday',
    note: 'Chats, meeting notes and mail writing. Set this one up first.',
    info: 'Chats, routines, the nightly review, meeting notes, and mail summaries and drafts.',
    fresh: null,
    placeholder: 'gpt-5.1-mini',
    effortHint:
      'How long to think before answering. Higher helps long tasks and mail drafts, but is slower.',
    efforts: EFFORTS,
  },
  {
    tier: 'small',
    title: 'Fast',
    note: 'Quick help as you type. A small, cheap model is best.',
    info: 'Fills in fields, suggests things as you type, sorts mail and suggests short replies. If it’s off, Jatayu never uses a bigger, costlier model instead.',
    fresh: { model: 'gpt-5.1-nano', temperature: 0, maxTokens: 1024, reasoningEffort: null },
    off: 'Off: no suggestions as you type. A bigger model is never used instead.',
    placeholder: 'gpt-5.1-nano',
    effortHint: 'Low at most, because these answers have to arrive while you type.',
    efforts: SMALL_EFFORTS,
  },
  {
    tier: 'voiceMode',
    title: 'Voice mode',
    note: 'For when you talk: voice mode, calls and voice messages.',
    info: 'A faster model keeps the pauses short.',
    fresh: { model: 'gpt-5.1-mini', temperature: null, maxTokens: null, reasoningEffort: 'low' },
    off: 'Off: the Everyday model answers when you talk.',
    placeholder: 'gpt-5.1-mini',
    effortHint: 'How long to think before speaking. Low understands you well without a long wait.',
    efforts: EFFORTS,
  },
]

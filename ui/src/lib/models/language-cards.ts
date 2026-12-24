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

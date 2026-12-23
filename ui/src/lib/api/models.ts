import { call } from './transport'
import type { ModelSettings, ModelSlot } from '../types'

export const modelsApi = {
  // ── The models ────────────────────────────────────────────────────────
  //
  // Application settings, not the assistant's: which model each size of work
  // runs on, and where. Every call answers the whole view, so the pane is
  // told what was stored rather than what it asked for.

  modelSettings: () => call('modelSettings', {}),
  saveModelSettings: (settings: ModelSettings) => call('saveModelSettings', { settings }),

  /**
   * Store the key for the endpoint `tier`'s card points at -- every card
   * there shares it, the decision and speech models' included, so OpenAI
   * speech uses an OpenAI language model's key. There is deliberately no
   * call that reads one back.
   */
  setModelKey: (tier: ModelSlot, key: string) => call('setModelKey', { tier, key }),
  clearModelKey: (tier: ModelSlot) => call('clearModelKey', { tier }),

  /** The decision models that run on this computer, and whether each is here. */
  decisionModels: () => call('decisionModels', {}),
  downloadDecisionModel: (id: string) => call('downloadDecisionModel', { id }),
  cancelDecisionModelDownload: (id: string) => call('cancelDecisionModelDownload', { id }),
  deleteDecisionModel: (id: string) => call('deleteDecisionModel', { id }),
  /** Loads it if it is not in memory, then times a few made-up messages. */
  benchmarkDecisionModel: (id: string) => call('benchmarkDecisionModel', { id }),
}

import { call } from './transport'
import type { InterviewAnswers, ModelKind, Profile, SetupProgress } from '../types'

export const setupApi = {
  /**
   * Who the vault belongs to.
   *
   * Read into every prompt the assistant sends. Written from Settings, and by
   * the assistant's `update_profile` only when the person says so in chat --
   * a fact that changes is otherwise a memory, and this is for the ones that
   * do not.
   */
  profile: () => call('profile', {}),
  saveProfile: (profile: Profile) => call('saveProfile', { profile }),
  /** The setup wizard's record; null for a vault that never had one. */
  setupProgress: () => call('setupProgress', {}),
  saveSetupProgress: (progress: SetupProgress) => call('saveSetupProgress', { progress }),
  /** The Medium model's draft of the interview: soul, About you, goals, habits. */
  draftInterview: (answers: InterviewAnswers) => call('draftInterview', { answers }),
  /** The models of `kind` the provider at `endpoint` offers; `key` is one just typed. */
  listModels: (kind: ModelKind, endpoint: string, key?: string | null) =>
    call('listModels', { kind, endpoint, key: key ?? null }),
  /** This machine's memory, processors and cards, to size local models. */
  machineInfo: () => call('machineInfo', {}),
}

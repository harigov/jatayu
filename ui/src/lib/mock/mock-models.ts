// Which models do what, their keys, and the ones that run on this computer.

import { VaultError } from '../types'
import type { ModelSettings, ModelSlot } from '../types'
import { imageEndpointOf, speechEndpointOf, voiceEndpointOf } from '../accounts/accounts'
import {
  mockBenchmarkDecisionModel,
  mockCancelSpeechModelDownload,
  mockDeleteSpeechModel,
  mockDecisionModels,
  mockDownloadSpeechModel,
} from './mock-meetings'
import {
  str,
  accounts,
  modelSettings,
  modelKeys,
  mockDecisionEndpoint,
  mockModelEndpoints,
  mockEndpoint,
  mockAllEndpoints,
  modelSettingsView,
  setModelSettings,
} from './mock-db'

/** The endpoint the card named by `args.tier` points at -- what its key is filed under. */
function modelSlotEndpoint(args: Record<string, unknown>): string {
  const tier = args.tier as ModelSlot
  if (tier === 'decision') {
    if (!modelSettings.decision) {
      throw new VaultError('invalid', 'no decision model is configured')
    }
    const endpoint = mockDecisionEndpoint(modelSettings.decision)
    if (!endpoint) throw new VaultError('invalid', 'a decision model on this computer needs no key')
    return endpoint
  }
  if (tier === 'speech') {
    const speech = modelSettings.speech
    if (!speech) {
      throw new VaultError('invalid', 'no speech model is configured; set one in Settings → Models')
    }
    const endpoint = speechEndpointOf(speech.transcriber)
    if (!endpoint) throw new VaultError('invalid', 'a speech model on this computer needs no key')
    return endpoint
  }
  if (tier === 'voice') {
    const voice = modelSettings.voice
    if (!voice) {
      throw new VaultError('invalid', 'no voice is configured; set one in Settings → Models')
    }
    const endpoint = voiceEndpointOf(voice.synthesiser)
    if (!endpoint) throw new VaultError('invalid', 'a voice on this computer needs no key')
    return endpoint
  }
  if (tier === 'image') {
    const image = modelSettings.image
    if (!image) {
      throw new VaultError('invalid', 'no image model is configured; set one in Settings → Models')
    }
    const endpoint = imageEndpointOf(image.generator)
    if (!endpoint) throw new VaultError('invalid', 'an image model on this computer needs no key')
    return endpoint
  }
  const config = modelSettings[tier]
  if (!config) throw new VaultError('invalid', `no ${tier} model is configured`)
  return mockEndpoint(config.baseUrl)
}

export const MOCK_MODEL_COMMANDS: ReadonlySet<string> = new Set([
  'model_settings',
  'save_model_settings',
  'set_model_key',
  'clear_model_key',
  'decision_models',
  'download_decision_model',
  'cancel_decision_model_download',
  'delete_decision_model',
  'benchmark_decision_model',
])

/** Answers the commands above, as the service would. */
export async function mockModels(cmd: string, args: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case 'model_settings':
      return modelSettingsView()

    case 'save_model_settings': {
      const before = modelSettingsView().acknowledgement
      const beforeEndpoints = mockModelEndpoints()
      setModelSettings(structuredClone(args.settings as ModelSettings))
      modelSettings.voiceMode ??= null
      modelSettings.decision ??= null
      modelSettings.speech ??= null
      modelSettings.voice ??= null
      // As the real one: a key no card points at any more is forgotten --
      // the speech card counts.
      const inUse = new Set(mockAllEndpoints())
      for (const endpoint of [...modelKeys]) if (!inUse.has(endpoint)) modelKeys.delete(endpoint)
      // And clears every account's mail acknowledgement when the endpoints
      // mail may go to change -- unless they only got fewer, when one given
      // for the old list moves to the new one. See `Vault::save_model_settings`.
      const after = modelSettingsView().acknowledgement
      if (after !== before) {
        const fewer = mockModelEndpoints().every((e) => beforeEndpoints.includes(e))
        for (const account of accounts) {
          const kept = fewer && account.assistantProviderAcknowledged === before
          account.assistantProviderAcknowledged = kept ? after : null
        }
      }
      return modelSettingsView()
    }

    case 'set_model_key':
      if (!str(args.key).trim()) throw new VaultError('invalid', 'an API key cannot be blank')
      modelKeys.add(modelSlotEndpoint(args))
      return modelSettingsView()

    case 'clear_model_key':
      modelKeys.delete(modelSlotEndpoint(args))
      return modelSettingsView()

    case 'decision_models':
      return mockDecisionModels()

    case 'download_decision_model':
      mockDownloadSpeechModel(str(args.id))
      return undefined

    case 'cancel_decision_model_download':
      mockCancelSpeechModelDownload(str(args.id))
      return undefined

    case 'delete_decision_model':
      mockDeleteSpeechModel(str(args.id))
      return undefined

    case 'benchmark_decision_model':
      return await mockBenchmarkDecisionModel(str(args.id))
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

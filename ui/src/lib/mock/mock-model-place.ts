import { VaultError, type ModelPlace } from '../types'

/** Where this "computer's" models run. In a file of its own: the models view
 *  says it too. */
export const mockModelPlace: ModelPlace = {
  server: null,
  shared: false,
  askAt: null,
  key: null,
  problem: null,
}

const newKey = () => `jatayu-${Math.random().toString(36).slice(2).padEnd(43, 'k')}`

/** Answers the shell's four commands. Every address is a model server that
 *  answers, but one with "off" in it. */
export function mockModelPlaceCommand(cmd: string, args: Record<string, unknown>): ModelPlace {
  if (cmd === 'share_models') mockModelPlace.shared = args.on === true
  if (cmd === 'new_models_key') mockModelPlace.key = newKey()
  if (cmd === 'use_model_server') {
    const url = (args.url as string | null)?.trim().replace(/\/+(v1)?$/, '') ?? null
    if (url?.includes('off')) {
      throw new VaultError(
        'unreachable',
        `The model server at ${url.replace(/^https?:\/\//, '')} isn’t answering. Check that it is running, or choose In Jatayu in Settings → Models.`,
      )
    }
    mockModelPlace.server = url
  }
  const answering = mockModelPlace.shared && !mockModelPlace.server
  mockModelPlace.askAt = answering ? 'http://127.0.0.1:7396/v1' : null
  mockModelPlace.key = answering ? (mockModelPlace.key ?? newKey()) : null
  return { ...mockModelPlace }
}

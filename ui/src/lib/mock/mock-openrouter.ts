// Connecting OpenRouter, as the mock plays it: `openrouter_*`
// (`jatayu_service`'s OpenRouter commands).
//
// No browser opens and no key is traded; the commands answer as they do once
// the person has signed in. Connecting stores a key for OpenRouter's address
// and points the empty tiers at it, by going through the mock's own model
// settings commands, so Settings → Models then shows the card a connected
// account has. The browser preview cannot catch a redirect (`canCatch` is
// false in the mock), so the page's Connect button is only reachable from
// the commands, as in a test.

import type { OpenRouterAccount, OpenRouterConnected } from '../types'

/** The shell's own commands are none; these all want the vault open. */
export const MOCK_OPENROUTER_COMMANDS: ReadonlySet<string> = new Set([
  'openrouter_connect_begin',
  'openrouter_connect_finish',
  'openrouter_use_everywhere',
  'openrouter_account',
])

const BASE = 'https://openrouter.ai/api/v1'

/** The models each tier is filled with: the first preset in the design. */
const PRESETS: Record<'large' | 'medium' | 'small', string> = {
  large: 'anthropic/claude-opus-5.5',
  medium: 'anthropic/claude-sonnet-5.5',
  small: 'anthropic/claude-haiku-5.5',
}

const FILLED: OpenRouterConnected = { filled: ['large', 'medium', 'small', 'pictures'] }

/** Point the tiers at OpenRouter and store its key, through the mock's own commands. */
async function connect(everywhere: boolean): Promise<OpenRouterConnected> {
  const { mockInvoke } = await import('./mock')
  const view = await mockInvoke<{
    settings: {
      large: unknown
      medium: { baseUrl: string | null }
      small: unknown
    } & Record<string, unknown>
  }>('model_settings', {})
  const settings = view.settings
  const at = (tier: keyof typeof PRESETS, model: string) => ({
    provider: 'openAi',
    baseUrl: BASE,
    model,
    temperature: tier === 'small' ? 0 : null,
    maxTokens: tier === 'small' ? 1024 : null,
    reasoningEffort: null,
  })
  // Large always moves, so there is a tier at OpenRouter's address to file
  // the key under; Medium only when everything is asked to.
  settings.large = at('large', PRESETS.large)
  if (everywhere) settings.medium = at('medium', PRESETS.medium)
  if (everywhere || !settings.small) settings.small = at('small', PRESETS.small)
  await mockInvoke('save_model_settings', { settings })
  // The key is filed under the address a tier points at; the large tier now
  // points at OpenRouter's, which is what the card looks for.
  await mockInvoke('set_model_key', { tier: 'large', key: 'sk-or-mock' })
  return FILLED
}

export function mockOpenRouter(cmd: string): unknown {
  switch (cmd) {
    case 'openrouter_connect_begin':
      return { url: 'https://openrouter.ai/auth?mock=1&state=s', state: 's' }
    case 'openrouter_connect_finish':
      return connect(false)
    case 'openrouter_use_everywhere':
      return connect(true)
    case 'openrouter_account':
      return {
        label: 'Jatayu',
        limit: null,
        limitRemaining: null,
        usage: 1.25,
        isFreeTier: false,
        totalCredits: 10,
        totalUsage: 1.25,
      } satisfies OpenRouterAccount
  }
  throw new Error(`The mock has no ${cmd}.`)
}

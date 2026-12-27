// The assistant's settings.

import type { Routine, Weekday, AgentSettings, GrowthSettings, DreamScope } from '../types'
import { VaultError } from '../types'
import {
  str,
  iso,
  routines,
  agentSettings,
  mockNormalizeSite,
  mockAllowOwnBrowserSite,
  mockTrustSite,
  setAgentSettings,
} from './mock-db'

/** The three routines dreaming owns, made the first time it is turned on. */
function dreamRoutines(): Routine[] {
  const make = (
    scope: DreamScope,
    name: string,
    at: string,
    days: Weekday[],
    graceMinutes: number,
    dayOfMonth: number | null = null,
  ): Routine => ({
    id: `ro-dream-${scope}`,
    name,
    instructions: '',
    trigger: { type: 'schedule', at, days, dayOfMonth },
    graceMinutes,
    enabled: true,
    kind: { type: 'dream', scope },
    createdAt: iso(0),
    updatedAt: iso(0),
  })
  return [
    make('day', 'Nightly dream', '04:15', [], 20 * 60),
    make('week', 'Weekly dream', '04:45', ['sun'], 44 * 60),
    make('month', 'Monthly dream', '05:15', [], 6 * 24 * 60, 1),
  ]
}

export const MOCK_AGENT_COMMANDS: ReadonlySet<string> = new Set([
  'agent_settings',
  'save_agent_settings',
  'browser_found',
  'trust_site',
  'save_growth_settings',
  'untrust_site',
  'allow_own_browser_site',
  'forget_own_browser_site',
  'set_pronunciation',
  'remove_pronunciation',
])

/** Answers the commands above, as the service would. */
export function mockAgent(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'agent_settings':
      return agentSettings

    case 'browser_found':
      return true

    case 'save_agent_settings': {
      // The safe websites are `trust_site`'s and `untrust_site`'s to change,
      // and the quick asks `set_quick_ask`'s, as in the service: whatever a
      // save carries for either is not read.
      const next = { ...(args.settings as AgentSettings), quickAsks: agentSettings.quickAsks }
      if (agentSettings.safeSites?.length) next.safeSites = [...agentSettings.safeSites]
      else delete next.safeSites
      // And the ones read in their own browser its own two commands'.
      if (agentSettings.ownBrowserSites?.length)
        next.ownBrowserSites = [...agentSettings.ownBrowserSites]
      else delete next.ownBrowserSites
      // And the pronunciations `set_pronunciation`'s.
      if (agentSettings.pronunciations?.length)
        next.pronunciations = agentSettings.pronunciations.map((p) => ({ ...p }))
      else delete next.pronunciations
      // And feedback's settings `save_growth_settings`'.
      if (agentSettings.growth) next.growth = structuredClone(agentSettings.growth)
      else delete next.growth
      setAgentSettings(next)
      // The real one makes the three dream routines the first time dreaming
      // is turned on, and switches them with it after that.
      const dreams = routines.filter((r) => r.kind?.type === 'dream')
      if (agentSettings.dreaming && dreams.length === 0) routines.push(...dreamRoutines())
      for (const r of routines) {
        if (r.kind?.type === 'dream') r.enabled = agentSettings.dreaming === true
      }
      return agentSettings
    }

    case 'trust_site':
      return mockTrustSite(str(args.site))

    case 'save_growth_settings':
      setAgentSettings({
        ...agentSettings,
        growth: structuredClone(args.settings as GrowthSettings),
      })
      return agentSettings

    case 'untrust_site': {
      const site = mockNormalizeSite(str(args.site))
      const kept = (agentSettings.safeSites ?? []).filter((s) => s !== site)
      const { safeSites: _before, ...rest } = agentSettings
      setAgentSettings(kept.length > 0 ? { ...rest, safeSites: kept } : rest)
      return agentSettings
    }

    case 'allow_own_browser_site':
      return mockAllowOwnBrowserSite(str(args.site))

    case 'forget_own_browser_site': {
      const site = mockNormalizeSite(str(args.site))
      const kept = (agentSettings.ownBrowserSites ?? []).filter((s) => s !== site)
      const { ownBrowserSites: _before, ...rest } = agentSettings
      setAgentSettings(kept.length > 0 ? { ...rest, ownBrowserSites: kept } : rest)
      return agentSettings
    }

    case 'set_pronunciation': {
      const word = str(args.word).trim().replace(/\s+/g, ' ')
      const say = str(args.say).trim().replace(/\s+/g, ' ')
      if (!/[\p{L}\p{N}]/u.test(word)) throw new Error('say which word it is')
      if (!/^[\p{L} '’-]+$/u.test(say) || !/\p{L}/u.test(say)) {
        throw new Error('spell how it sounds in letters, with hyphens between the syllables')
      }
      const others = (agentSettings.pronunciations ?? []).filter(
        (p) => p.word.toLowerCase() !== word.toLowerCase(),
      )
      const at = (agentSettings.pronunciations ?? []).findIndex(
        (p) => p.word.toLowerCase() === word.toLowerCase(),
      )
      const list = [...others]
      list.splice(at < 0 ? list.length : at, 0, { word, say })
      setAgentSettings({ ...agentSettings, pronunciations: list })
      return agentSettings
    }

    case 'remove_pronunciation': {
      const word = str(args.word).trim().toLowerCase()
      const kept = (agentSettings.pronunciations ?? []).filter((p) => p.word.toLowerCase() !== word)
      const { pronunciations: _before, ...rest } = agentSettings
      setAgentSettings(kept.length > 0 ? { ...rest, pronunciations: kept } : rest)
      return agentSettings
    }
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

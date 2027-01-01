// The mock backend's names of places: `jatayu_service::domains::places`,
// standing in for the vault's one record of them. The names are made up.

import type { PlaceName, PlaceNames } from '../types'

export const MOCK_PLACE_COMMANDS: ReadonlySet<string> = new Set([
  'place_names',
  'forget_place_name',
])

let names: PlaceName[] = [
  {
    says: 'browser',
    app: 'Paseo',
    standsFor: 'browser workspace',
    since: '2026-12-29T09:12:00Z',
  },
  {
    says: 'GitHub PRs',
    app: null,
    standsFor: 'https://github.com/pulls',
    since: '2026-12-30T16:40:00Z',
  },
  {
    says: 'Nick',
    app: 'Slack',
    standsFor: 'Nick Alvarez',
    since: '2026-12-31T11:05:00Z',
  },
]

/** As the Rust compares names: case and spacing aside. */
const plain = (s: string | null) =>
  s === null ? null : s.trim().toLowerCase().replace(/\s+/g, ' ')

export function mockPlaces(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'place_names':
      return structuredClone({ names }) satisfies PlaceNames
    case 'forget_place_name': {
      const says = args.says as string
      const app = (args.app as string | null | undefined) ?? null
      const left = names.filter((n) => plain(n.says) !== plain(says) || plain(n.app) !== plain(app))
      if (left.length === names.length) throw new Error(`There’s no name “${says}” to forget.`)
      names = left
      return structuredClone({ names }) satisfies PlaceNames
    }
    default:
      throw new Error(`mock-places does not answer ${cmd}`)
  }
}

// The browser mock's measured numbers: the catalogue, a meeting's worth of
// points at a time, and what a week or a month of them comes to. Answers what
// `domains/measures.rs` does.

import type { MeasureEntry, MeasuredTarget, MeasureSummary, Point } from './types'

export const MOCK_MEASURE_COMMANDS: ReadonlySet<string> = new Set([
  'list_measures',
  'measure_points',
  'measure_summary',
  'measured_targets',
])

export function mockMeasures(cmd: string, _args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'list_measures':
      return [] satisfies MeasureEntry[]
    case 'measure_points':
      return [] satisfies Point[]
    case 'measure_summary':
      return [] satisfies MeasureSummary[]
    case 'measured_targets':
      return [] satisfies MeasuredTarget[]
    default:
      throw new Error(`mock-measures does not answer ${cmd}`)
  }
}

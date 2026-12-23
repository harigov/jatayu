// The browser mock's answers about how the owner spoke in one meeting, and how
// the check of the eloquence scores is going. Answers what
// `domains/speaking.rs` and `domains/eloquence.rs` do.

import type { EloquenceCheckView } from './types'

export const MOCK_SPEAKING_COMMANDS: ReadonlySet<string> = new Set([
  'meeting_speaking',
  'leave_meeting_out',
  'score_eloquence',
  'eloquence_check',
  'start_eloquence_check',
  'rate_eloquence',
  'trust_eloquence',
])

export function mockSpeaking(cmd: string, _args: Record<string, unknown>): unknown {
  switch (cmd) {
    case 'meeting_speaking':
    case 'leave_meeting_out':
      return null
    case 'score_eloquence':
      throw new Error('scoring is not mocked yet')
    case 'eloquence_check':
    case 'start_eloquence_check':
    case 'rate_eloquence':
    case 'trust_eloquence':
      return { meetings: [], running: false, trusted: false } satisfies EloquenceCheckView
    default:
      throw new Error(`mock-speaking does not answer ${cmd}`)
  }
}

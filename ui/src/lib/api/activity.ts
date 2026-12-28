import { call } from './transport'
import type { ActivityId, ActivityQuery } from '../types'

export const activityApi = {
  /** A page of what happened, newest first. Looks through two thousand rows at
   *  most; `next` says where it stopped. */
  listActivity: (query: ActivityQuery = {}) => call('listActivity', { query }),
  getActivity: (id: ActivityId) => call('getActivity', { id }),
  activityKept: () => call('activityKept', {}),
  /** `null` for good. A shorter time lets go of what is older at once. */
  keepActivity: (days: number | null) => call('keepActivity', { days }),
  /** Forget all of it but what is about security. Returns how many rows went. */
  clearActivity: () => call('clearActivity', {}),
}

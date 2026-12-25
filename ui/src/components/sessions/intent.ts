/** What somebody came to "Change today" to do; `null` for no one thing. */
export type Intent =
  { type: 'swap'; exercise: number } | { type: 'add' } | { type: 'short' } | null

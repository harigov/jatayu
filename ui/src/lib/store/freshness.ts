// Is what a store has drawn recent enough to show again as it is?
//
// An app's view calls its store's `start` on every mount, which is every time
// somebody switches back to it. The stores that keep what they drew answer this
// the same way: read in the last minute, today, and with no change heard of
// since.

/** How long a read is good enough to draw again. It is for whatever writes
 *  without saying so. */
export const FRESH_MS = 60_000

/** Was something read at `at` less than `FRESH_MS` ago, and today? Zero is
 *  never read. The day is for whatever is counted from today. */
export function readRecently(at: number): boolean {
  return (
    at > 0 &&
    Date.now() - at < FRESH_MS &&
    new Date(at).toDateString() === new Date().toDateString()
  )
}

/** One store's answer: when it last read, and whether it has heard of a change. */
export class Freshness {
  /** Set when a change arrived that the store did not read. */
  stale = false
  #at = 0

  markStale(): void {
    this.stale = true
  }

  /** Read, recently, today, and nothing heard of since. */
  current(): boolean {
    return !this.stale && readRecently(this.#at)
  }

  /** A read begun at `at` has landed. Leaves `stale` alone: a change heard of
   *  while the read was in the air is still one it may have missed. */
  landed(at = Date.now()): void {
    this.#at = at
  }

  reset(): void {
    this.stale = false
    this.#at = 0
  }
}

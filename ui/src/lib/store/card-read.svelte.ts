// What a home page's cards draw, read for them in one go: shared while nothing
// is here yet, read again quietly once changes settle, and fresh for a minute.
// The Feed's home and Mail's are each one of these.

import { errorMessage, handle, isLocked, quietly } from '../errors'
import { FRESH_MS } from './freshness'

export class CardRead<T> {
  data = $state.raw<T | null>(null)
  loading = $state(false)
  error = $state<string | null>(null)
  #generation = 0
  #soon: ReturnType<typeof setTimeout> | null = null
  #read: () => Promise<T>
  #supported: () => boolean
  #covers: boolean
  #landed: () => void

  constructor(opts: {
    read: () => Promise<T>
    /** Whether there is anything to read: asked before each read. */
    supported: () => boolean
    /** A read that begins drops a waiting `refreshSoon`: it picks up what
     *  that one was waiting for. */
    coversWaiting?: boolean
    /** Told after an answer lands. */
    landed?: () => void
  }) {
    this.#read = opts.read
    this.#supported = opts.supported
    this.#covers = opts.coversWaiting ?? false
    this.#landed = opts.landed ?? (() => {})
  }

  /** A quiet reload once what is read settles: a run of changes costs one set
   *  of reads, not one each. */
  refreshSoon(delay = 1500) {
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = setTimeout(() => {
      this.#soon = null
      void this.refresh({ quiet: true })
    }, delay)
  }

  /** The first quiet read in flight, which another quiet ask shares while
   *  nothing has been read yet: every card on a page asks as it mounts, and
   *  that is one read, not one a card. Once something is here, a read after
   *  a write is a read of its own, so it cannot hand back an answer from
   *  before the write. */
  #quietRead: Promise<void> | null = null

  refresh(opts: { quiet?: boolean } = {}): Promise<void> {
    if (!opts.quiet || this.data) return this.#load(opts)
    this.#quietRead ??= this.#load(opts).finally(() => (this.#quietRead = null))
    return this.#quietRead
  }

  /** When the last read succeeded, for `ensureFresh`. */
  #readAt = 0

  /** What a card asks for as it mounts: nothing within a minute of the last
   *  read, a quiet read otherwise. Every card on a page asks at once, and
   *  they share one read, data or no data, so an Overview that is left
   *  open and come back to does not show figures from hours ago. */
  #fresh: Promise<void> | null = null

  ensureFresh(): Promise<void> {
    if (Date.now() - this.#readAt < FRESH_MS) return Promise.resolve()
    this.#fresh ??= this.#load({ quiet: true }).finally(() => (this.#fresh = null))
    return this.#fresh
  }

  /** Forget what was read, and let nothing on its way land. */
  reset(): void {
    this.data = null
    this.loading = false
    this.error = null
    this.#readAt = 0
    this.#generation += 1
    if (this.#soon) clearTimeout(this.#soon)
    this.#soon = null
  }

  async #load(opts: { quiet?: boolean }) {
    if (!this.#supported()) return
    const generation = ++this.#generation
    if (this.#covers) {
      if (this.#soon) clearTimeout(this.#soon)
      this.#soon = null
    }
    if (!opts.quiet && !this.data) this.loading = true
    try {
      const next = await this.#read()
      if (generation !== this.#generation) return
      this.data = next
      this.#readAt = Date.now()
      this.error = null
      this.#landed()
    } catch (e) {
      if (generation !== this.#generation) return
      if (!isLocked(e)) {
        this.error = errorMessage(e)
        if (!opts.quiet) await handle(e)
      } else {
        await quietly(e)
      }
    } finally {
      if (generation === this.#generation) this.loading = false
    }
  }
}

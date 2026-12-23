// What was just done to mail and can still be taken back: archives, trashes,
// snoozes and blocks, each offered for ten seconds in the pill a sent message
// has its own Undo in (`MailUndo.svelte`).
//
// The newest is the one offered, and the one Z takes back. The ones before it
// wait behind it for whatever is left of their own ten seconds, so pressing Z
// again goes one further back.

/** How long an Undo is offered. */
export const UNDO_SECONDS = 10

export interface UndoOffer {
  id: number
  /** What was done: "Archived 3 conversations". */
  text: string
  /** When it was offered and when it goes, as `Date.now()` counts. */
  since: number
  until: number
  undo: () => Promise<unknown>
}

class UndoState {
  #offers = $state.raw<UndoOffer[]>([])
  #now = $state(0)
  #timer: ReturnType<typeof setInterval> | null = null
  #nextId = 1

  /** The one on screen. */
  get latest(): UndoOffer | null {
    return this.#offers[this.#offers.length - 1] ?? null
  }

  /** Seconds the one on screen has left, never "0s". */
  get secondsLeft(): number {
    const latest = this.latest
    return latest ? Math.max(1, Math.ceil((latest.until - this.#now) / 1000)) : 0
  }

  offer(text: string, undo: () => Promise<unknown>) {
    const since = Date.now()
    const offer = { id: this.#nextId++, text, since, until: since + UNDO_SECONDS * 1000, undo }
    this.#now = since
    this.#offers = [...this.#offers, offer]
    this.#timer ??= setInterval(() => this.#tick(), 250)
  }

  #tick() {
    // From the clock rather than counted down, so a tab that slept does not
    // go on offering what is long done.
    this.#now = Date.now()
    if (this.#offers.some((o) => o.until <= this.#now)) {
      this.#offers = this.#offers.filter((o) => o.until > this.#now)
    }
    if (this.#offers.length === 0) this.#stop()
  }

  #stop() {
    if (this.#timer) clearInterval(this.#timer)
    this.#timer = null
  }

  /** Take back the newest. */
  async take(): Promise<void> {
    const latest = this.latest
    if (!latest) return
    // Gone before it runs: a second press takes back the one before.
    this.#offers = this.#offers.filter((o) => o.id !== latest.id)
    if (this.#offers.length === 0) this.#stop()
    await latest.undo()
  }

  /** For a lock: what it would put back is another vault's, or nobody's. */
  clear() {
    this.#offers = []
    this.#stop()
  }
}

export const undo = new UndoState()

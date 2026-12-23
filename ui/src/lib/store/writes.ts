// The writes a store has sent and not yet had answered, so that the close
// handshake can wait for them: a window that closed without waiting would lose
// a change the person has already seen happen.

export class Writes {
  #sent = new Set<Promise<unknown>>()

  /** Keep a write in view until it settles. */
  track<T>(write: Promise<T>): Promise<T> {
    this.#sent.add(write)
    const done = () => this.#sent.delete(write)
    void write.then(done, done)
    return write
  }

  /** Wait for every write in view. A failed one has been said where it was made. */
  async flush(): Promise<void> {
    await Promise.allSettled([...this.#sent])
  }
}

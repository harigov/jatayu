// The one bit of writing-help state shared between two components that
// otherwise know nothing about each other.
//
// `MailQuickReplies`' quiet "Write with AI…" chip opens a reply to everyone --
// `mail.reply(id, true)` -- and wants the compose sheet that opens for it
// to come up with its AI prompt row already open, the same one the sparkle
// button in `MailCompose.svelte`'s footer toggles. There is no draft to key
// that want on: `mail.reply` has not minted one yet when the chip is
// clicked, and by the time it has, `mail.composing` is the only thing
// connecting the two components. A one-shot flag, read (and cleared) by
// `MailCompose` the moment it mounts, is simpler than inventing a draft-id
// keyed want for something that is only ever asked of "whichever compose
// sheet opens next".

/** How long a spoken reply waits for the sheet that is to write it. A reply
 *  opens in well under a second; one that has not come by now is not coming,
 *  and what was said must not turn up in some later, unrelated message. */
export const WRITE_WAITS_MS = 15_000

class MailWriteState {
  openPromptOnNextCompose = $state(false)

  /** What was said for a reply by voice, to be written into the reply to
   *  `inReplyTo` the moment its sheet is ready. */
  #write: { text: string; inReplyTo: string; at: number } | null = null

  /** How many suggested replies the open thread is offering right now, and
   *  how to take one -- set by `MailQuickReplies` while it shows them, so
   *  the `1`/`2`/`3` rows in `shortcuts.svelte.ts` (the table the help
   *  sheet reads) can act on them without the component listening for
   *  keys of its own. */
  suggestionCount = $state(0)
  #choose: ((index: number) => void) | null = null

  offerSuggestions(count: number, choose: (index: number) => void): void {
    this.suggestionCount = count
    this.#choose = choose
  }

  withdrawSuggestions(): void {
    this.suggestionCount = 0
    this.#choose = null
  }

  chooseSuggestion(index: number): void {
    if (index < this.suggestionCount) this.#choose?.(index)
  }

  /** Read once, by `MailCompose` on mount -- clearing it in the same call so
   *  a second, ordinary open of the sheet right after does not inherit it. */
  takeOpenPromptOnNextCompose(): boolean {
    const want = this.openPromptOnNextCompose
    this.openPromptOnNextCompose = false
    return want
  }

  /**
   * Ask the sheet that opens next -- for the reply to message `inReplyTo`,
   * and no other -- to write a reply from `text`, which was spoken. A
   * one-shot, like the flag above, and for the same reason: there is no draft
   * yet to hang the want on. It is keyed on the message being answered and
   * has a lifetime, so it can neither land in another thread's reply nor wait
   * about for a later compose.
   */
  writeOnNextCompose(text: string, inReplyTo: string, now = Date.now()): void {
    this.#write = { text, inReplyTo, at: now }
  }

  /** Read once, by `MailCompose` on mount: what to write, if this is the sheet
   *  it was asked of. Any other sheet leaves it where it is (the bar clears it
   *  when its own reply has opened or failed). */
  takeWriteOnNextCompose(inReplyTo: string | null | undefined, now = Date.now()): string | null {
    const want = this.#write
    if (!want) return null
    if (now - want.at > WRITE_WAITS_MS) {
      this.#write = null
      return null
    }
    if (want.inReplyTo !== inReplyTo) return null
    this.#write = null
    return want.text
  }

  /** Whether a spoken reply is still waiting for its sheet. */
  get writeWaiting(): boolean {
    return this.#write !== null
  }

  /** Forget it: the reply did not open, or the person went elsewhere. */
  dropWriteOnNextCompose(): void {
    this.#write = null
  }
}

export const mailwrite = new MailWriteState()

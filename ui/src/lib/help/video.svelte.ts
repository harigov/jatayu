// Which video is playing over the window, if one is. Apart from the list of
// them (`videos.ts`), which loads with the parts that draw it.

class VideoPlaying {
  /** Its id, or none. */
  id = $state<string | null>(null)

  /** How to pause each video there is, this one or one in a conversation: its
   *  player's to say for as long as it is on the screen. */
  #pauses = new Set<() => void>()

  /** What was pressed to open it, which gets the keyboard back. */
  opener: HTMLElement | null = null

  play(id: string) {
    if (!this.id) this.opener = document.activeElement as HTMLElement | null
    this.id = id
  }
  close() {
    this.id = null
  }
  /** Give `pause` a say until what this returns is called. */
  onPause(pause: () => void): () => void {
    this.#pauses.add(pause)
    return () => void this.#pauses.delete(pause)
  }

  /** Quiet every one of them. Somebody is about to talk -- to Jatayu, on a
   *  call, or to have it typed; `player.pauseForVoice` passes it on -- or to
   *  play another. */
  pause() {
    for (const pause of this.#pauses) pause()
  }
}

export const video = new VideoPlaying()

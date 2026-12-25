// Which video is playing over the window, if one is. Apart from the list of
// them (`videos.ts`), which loads with the parts that draw it.

class VideoPlaying {
  /** Its id, or none. */
  id = $state<string | null>(null)

  /** How to pause it: the player's to say while it is open. */
  quiet: (() => void) | null = null

  /** What was pressed to open it, which gets the keyboard back. */
  opener: HTMLElement | null = null

  play(id: string) {
    if (!this.id) this.opener = document.activeElement as HTMLElement | null
    this.id = id
  }
  close() {
    this.id = null
  }
  /** Somebody is about to talk: to Jatayu, on a call, or to have it typed.
   *  `player.pauseForVoice` passes it on. */
  pause() {
    this.quiet?.()
  }
}

export const video = new VideoPlaying()

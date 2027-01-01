// A picture looked at over the whole screen.
//
//   pictures.show([{ src, alt }], index)
//
// For a picture that is part of something else -- in a note, an entry, a story,
// a conversation -- and is too small there to see into. Given all of those
// beside it, they are a swipe apart. Files and mail's attachments have viewers
// of their own, which know what the file is and what can be done with it.
//
// `components/ui/PictureView.svelte` draws it, once, from `App.svelte`.

import { app } from '../state.svelte'

export interface Picture {
  /** Anything an `<img>` takes. Not fetched or kept here. */
  src: string
  alt?: string
}

class Pictures {
  list = $state<Picture[]>([])
  at = $state(0)

  constructor() {
    // It is out of the vault.
    app.onLock(() => this.close())
  }

  get open(): boolean {
    return this.list.length > 0
  }
  get shown(): Picture | null {
    return this.list[this.at] ?? null
  }

  show(list: Picture[], at = 0) {
    this.list = list.filter((p) => p.src)
    this.at = Math.max(0, Math.min(this.list.length - 1, at))
  }

  go(step: -1 | 1) {
    if (this.list[this.at + step]) this.at += step
  }

  close() {
    this.list = []
    this.at = 0
  }
}

export const pictures = new Pictures()

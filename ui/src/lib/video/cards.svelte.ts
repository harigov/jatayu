// What the videos somebody linked to are: each one's name and picture, asked
// for once a window and once a vault (`video_card`, which keeps the answer).

import { SvelteMap } from 'svelte/reactivity'
import { api } from '../api'
import { app } from '../state.svelte'
import { VaultError, type LinkCard } from '../types'
import { watchUrl, type VideoAt } from './youtube'

/** How long a video YouTube did not answer about is left alone. */
const ASK_AGAIN_MS = 5 * 60_000

class VideoCards {
  /** By id. Null is a video there is nothing to play of: gone, or kept on
   *  YouTube by its owner. */
  #known = new SvelteMap<string, LinkCard | null>()
  #asking = new Set<string>()
  /** When each that could not be asked about was last tried. */
  #failed = new Map<string, number>()

  constructor() {
    // Their names and pictures are the vault's.
    app.onLock(() => {
      this.#known.clear()
      this.#asking.clear()
      this.#failed.clear()
    })
  }

  /** The card for `at`, or null when there is nothing to play. One not known
   *  yet still plays, under `title`. */
  of(at: VideoAt, title = ''): LinkCard | null {
    const known = this.#known.get(at.id)
    if (known === null) return null
    const video = { provider: 'youtube', id: at.id, start: at.start }
    return {
      site: 'YouTube',
      ...known,
      url: watchUrl(at),
      title: known?.title || title || 'A video on YouTube',
      video: { ...known?.video, ...video },
    }
  }

  /** Find out what `at` is, unless that is known. After a failure it still
   *  plays, and is asked about again when it is drawn some minutes later: not
   *  at once, for a text is drawn again with every key pressed in it. */
  async ask(at: VideoAt): Promise<void> {
    if (this.#known.has(at.id) || this.#asking.has(at.id)) return
    if (Date.now() - (this.#failed.get(at.id) ?? -Infinity) < ASK_AGAIN_MS) return
    this.#asking.add(at.id)
    try {
      const card = await api.videoCard(watchUrl({ id: at.id, start: null }))
      if (this.#asking.has(at.id)) this.#known.set(at.id, card.video ? card : null)
    } catch (e) {
      const gone = e instanceof VaultError && e.code === 'not_found'
      if (!this.#asking.has(at.id)) return
      if (gone) this.#known.set(at.id, null)
      else this.#failed.set(at.id, Date.now())
    } finally {
      this.#asking.delete(at.id)
    }
  }
}

export const videoCards = new VideoCards()

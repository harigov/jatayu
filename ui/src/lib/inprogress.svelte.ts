// What somebody is partway through, wherever it lives: an episode or an
// article in the Feed, a recording or a document in Files, a book on a
// shelf. The service gathers it (`in_progress`, see
// `crates/jatayu-service/src/news/progress.rs`); this holds it for the Feed's
// In progress page, its In progress chip, and Up Next's Continue strip.
//
// See docs/plans/feed-in-progress.md.

import type { ContentRef, InProgress, NewsSourceId, Story } from './types'

class InProgressStore {
  /** Most recently touched first. */
  items = $state<InProgress[]>([])
  loading = $state(false)
  /** Whether `items` has been read at least once since the vault opened. */
  loaded = $state(false)

  /** Read the list again. Quiet on failure: what was there stays. */
  async load(): Promise<void> {}

  /**
   * Keep the list current while something showing it is on screen: a
   * `consumption`, `item` or `story` change reads it again. Counted, so two
   * watchers do not stop each other.
   */
  watch(on: boolean): void {
    void on
  }

  /**
   * The Feed's stories in progress whose source is among `sources` (`null`:
   * any source), most recently touched first. For the In progress chip.
   */
  storiesIn(sources: readonly NewsSourceId[] | null): Story[] {
    void sources
    return []
  }

  /** The `n` most recently touched, leaving out `except` (what is playing). For Up Next's Continue. */
  recent(n: number, except?: ContentRef | null): InProgress[] {
    void n
    void except
    return []
  }

  /**
   * Pick it up where it was left: play an episode or a recording from its
   * place, open an article or a document at its place, open a book on its
   * shelf.
   */
  async resume(entry: InProgress): Promise<void> {
    void entry
  }

  /** Say it is finished: it leaves the list. */
  async markFinished(entry: InProgress): Promise<void> {
    void entry
  }

  /** Drop everything: the vault locked. */
  reset(): void {}
}

export const inProgress = new InProgressStore()

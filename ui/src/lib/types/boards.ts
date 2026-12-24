// ── The pages of cards ───────────────────────────────────────────────────

/** `jatayu_core::board::BoardId`: the pages of cards a person can arrange. */
export type BoardId = 'overview' | 'health' | 'mail' | 'feed' | 'money' | 'screentime'

/** `jatayu_core::board::BoardCard`: one card on a page, field for field `Widget`. */
export interface BoardCard {
  id: string
  type: string
  size: 'small' | 'medium' | 'large'
  subject: string | null
  days: number | null
}

/**
 * `jatayu_core::board::BoardPage`: a page somebody (or the assistant) arranged.
 * `introduced` is the Overview's list of cards it has already been shown.
 */
export interface BoardPage {
  cards: BoardCard[]
  introduced: string[]
  /** RFC 3339, stamped by the service when the page was last saved. */
  updatedAt: string
}

/** `jatayu_core::board::Boards`: a page is absent until it is arranged. */
export interface Boards {
  overview?: BoardPage
  health?: BoardPage
  mail?: BoardPage
  feed?: BoardPage
  money?: BoardPage
  screentime?: BoardPage
}

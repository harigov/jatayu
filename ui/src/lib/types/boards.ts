import type { CustomCardId } from './ids'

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

// ── Custom cards ─────────────────────────────────────────────────────────

/**
 * `jatayu_core::board::custom::CustomCard`: a card somebody wrote in HTML and
 * CSS. A page places it as a `custom` card whose `subject` is its id.
 */
export interface CustomCard {
  id: CustomCardId
  name: string
  /** As written, its CSS in a `<style>`. What may be drawn of it is
   *  `CustomCardDrawn`'s. */
  html: string
  /** Whether the name is drawn over the card. */
  heading: boolean
  createdAt: string
  updatedAt: string
}

/** A custom card, and what of it may be put in its frame: cleaned in Rust. */
export interface CustomCardDrawn {
  card: CustomCard
  /** A picture in it is still `files:` and its id. */
  body: string
  style: string
}

/** One being written, cleaned the same way, and what is wrong with it. */
export interface CustomCardTry {
  body: string
  style: string
  problems: string[]
}

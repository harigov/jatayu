// ── The names of places ──────────────────────────────────────────────────

/** `jatayu_core::going::named::PlaceName`: what somebody calls a place they
 *  go to by voice. */
export interface PlaceName {
  /** What they say. */
  says: string
  /** The application it is in. `null` for a page, which opens in the browser. */
  app: string | null
  /** The name it has there, or the page’s address. */
  standsFor: string
  /** RFC 3339: when it was given. */
  since: string
}

/** `jatayu_core::going::named::PlaceNames`: every name they have given. */
export interface PlaceNames {
  names: PlaceName[]
}

// ── The applications Jatayu may go about in ──────────────────────────────

/** What this computer’s shell answers `going_known` with, one for each
 *  application. Kept on this computer, never in the vault. */
export interface GoingKnown {
  id: string
  app: string
  /** RFC 3339: when leave was given. */
  since: string | null
  /** What is known of it, in plain lines. */
  said: string[]
}

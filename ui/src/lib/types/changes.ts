import type { ChangeKind } from '../generated/commands'

// ── What a write changed ─────────────────────────────────────────────────

/**
 * A write that landed somewhere, so a list showing it can be reloaded.
 *
 * Raised by the backend after any command that changes something, and — under
 * server mode — by the server for writes another machine made. `origin` is who
 * made it, so this window ignores its own and does not reload under its own
 * cursor.
 */
export interface ChangeEvent {
  kind: ChangeKind
  op: 'created' | 'updated' | 'deleted'
  id?: string | null
  /** More than one record, for a batch write -- a board reorder, a sync. */
  ids?: string[]
  origin?: string | null
}

/**
 * What a change touched.
 *
 * Coarser than a table on purpose: a listener uses this to decide which list to
 * reload, and the lists here are per app rather than per table.
 *
 * Re-exported rather than declared here: the generated client derives it from
 * `CHANGE_KINDS`, the same map `gen-api.mjs` builds from the Rust command
 * table, so a kind no command actually emits cannot linger in this union and
 * one a command gained cannot be missing from it. `live.svelte.ts` and
 * everything else go on importing it from here unchanged; only this file
 * needed to learn where it actually comes from.
 */
export type { ChangeKind } from '../generated/commands'

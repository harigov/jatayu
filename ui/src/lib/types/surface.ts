import type { ChangeKind } from '../generated/commands'

// ── The command surface, describing itself ─────────────────────────────
//
// What `list_commands` answers with. Not used to *call* anything — the
// generated client in `lib/generated/commands.ts` is what does that — but it is
// what a person looking at a paired device's permissions reads, and what any
// client that is not this interface would generate itself from.

export interface Surface {
  protocol: number
  commands: CommandInfo[]
}

export interface CommandInfo {
  name: string
  scope: string
  effect: 'read' | 'write' | 'destructive'
  /** Will require a recent proof of the vault password, once step-up exists. */
  sensitive: boolean
  /** Answers with a stream rather than a value. */
  streams: boolean
  args: { name: string; type: string; required: boolean }[]
  returns: string
  /** A second scope that will do instead, for the one command that answers over two. */
  orScope: string | null
  /** What a listener should reload after this succeeds, and what it did. */
  changes: { kind: ChangeKind; op: 'created' | 'updated' | 'deleted' } | null
}

/**
 * One of the assistant's tools, with a label for a person rather than a
 * description for a model.
 *
 * The palette and any script run these through `run_tool`, with no model in the
 * loop. The set is the same one the assistant is offered, which matters for
 * more than tidiness: a domain the backend cannot carry — or one classed as
 * secret — is absent from both.
 */
export interface ToolInfo {
  name: string
  title: string
  description: string
  effect: 'read' | 'write' | 'destructive'
  /**
   * The scope a caller must hold to run this one, from the domain it belongs
   * to. `list_tools` already filters by it, so this is not a thing to check
   * before offering a tool -- it is what lets a panel say *why* a token that
   * was issued narrowly sees a short list.
   */
  scope: string
  /** JSON Schema for the arguments. */
  schema: unknown
}

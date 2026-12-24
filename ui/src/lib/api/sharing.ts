import { invoke } from './transport'
import type { McpStatus, ShareStatus, WebStatus } from '../types'

export const sharingApi = {
  // ── Sharing this vault ─────────────────────────────────────────────
  //
  // The other half: this window's vault, served to other machines. Every one
  // of these answers with the whole pane's state, because every one of them
  // changes more than the thing it was asked about -- starting the server
  // fixes the address, pairing adds a device, revoking removes one.

  shareStatus: () => invoke<ShareStatus>('share_status'),
  shareStart: (opts: { address?: string | null; port?: number | null }) =>
    invoke<ShareStatus>('share_start', opts),
  /**
   * Whether a connected computer may unlock this vault.
   *
   * Its own call rather than an argument to `shareStart`, because it is not a
   * reason to restart the server -- and restarting rebinds the port, which can
   * fail and leave sharing off because somebody moved a switch.
   */
  setRemoteUnlock: (allow: boolean) => invoke<ShareStatus>('set_remote_unlock', { allow }),
  shareStop: () => invoke<ShareStatus>('share_stop'),
  /** Offer to pair, for the next five minutes. */
  newPairingCode: () => invoke<ShareStatus>('new_pairing_code'),
  /**
   * Offer to pair another desktop as a desk of this person's: the same
   * invitation, but the computer that takes it becomes one the assistant can
   * use the screen and keys of while its owner sits at it.
   */
  shareInviteDesktop: () => invoke<ShareStatus>('share_invite_desktop'),
  cancelPairing: () => invoke<ShareStatus>('cancel_pairing'),
  /** Take a computer's access away. It has to pair again to get it back. */
  revokeDevice: (id: string) => invoke<ShareStatus>('revoke_device', { id }),

  // ── Letting an MCP client use this vault ────────────────────────────
  //
  // Claude Code, Claude Desktop or anything else that speaks the Model
  // Context Protocol, reading this vault's tools over `POST /mcp`. Off by
  // default and loopback by default; see `McpPanel.svelte`. Revoking an
  // issued token is `revokeDevice` above -- it is a row in the same list a
  // paired computer is.

  mcpStatus: () => invoke<McpStatus>('mcp_status'),
  mcpStart: (opts: { address?: string | null; port?: number | null }) =>
    invoke<McpStatus>('mcp_start', opts),
  mcpStop: () => invoke<McpStatus>('mcp_stop'),
  /** Whether a destructive tool -- one that deletes something -- is offered
   * at all. Off by default; see `docs/plans/mcp.md`'s "Destructive tools
   * are absent, not refused". */
  mcpSetDestructive: (allow: boolean) => invoke<McpStatus>('mcp_set_destructive', { allow }),
  /**
   * Mint a token scoped to `scopes` and hand it back once. There is no
   * second call that shows it again -- copy it now, or issue a new one.
   *
   * Never empty: `mcp_issue_token` refuses that outright rather than
   * quietly widening it to everything, so `McpPanel` disables the button
   * before it can ask.
   */
  mcpIssueToken: (scopes: string[]) => invoke<string>('mcp_issue_token', { scopes }),

  // ── Opening this vault in a browser ────────────────────────────────
  //
  // The desktop half of web access: the switch in Settings -> Devices. The
  // browser half is `web.ts`. See `docs/plans/web-access.md`.

  webStatus: () => invoke<WebStatus>('web_status'),
  webStart: (opts: { port?: number | null }) => invoke<WebStatus>('web_start', opts),
  webStop: () => invoke<WebStatus>('web_stop'),
}

// ── Sharing this vault ─────────────────────────────────────────────────

/** What the sharing pane draws. */
export interface ShareStatus {
  sharing: boolean
  /** Where it is actually answering. */
  address: string | null
  /** Addresses this machine can be reached at, best first. */
  addresses: string[]
  port: number
  allowRemoteUnlock: boolean
  devices: DeviceInfo[]
  /** The outstanding invitation, if somebody pressed "add a computer". */
  invitation: Invitation | null
  /** How many computers have an event stream open right now. */
  listeners: number
}

export interface DeviceInfo {
  id: string
  name: string
  scopes: string[]
  created: string
  lastSeen: string
  /** Unused for a month: it has to pair again. */
  expired: boolean
  /** Paired as a desk of the owner's: the assistant may use its screen and
   *  keys while the owner sits at it. Absent from an older server. */
  desktop?: boolean
}

/**
 * A pairing invitation: one link, good once, for five minutes.
 *
 * The QR code is drawn by the backend rather than here, so the two cannot
 * disagree about what was encoded, and it is SVG because the content security
 * policy already allows an inline image and does not allow a canvas to be
 * talked into anything.
 */
export interface Invitation {
  url: string
  code: string
  host: string
  fingerprint: string
  qrSvg: string
}

// ── Letting an MCP client use this vault ────────────────────────────────

/** What the MCP pane draws. */
export interface McpStatus {
  running: boolean
  /** Where it is actually answering. */
  address: string | null
  /** Addresses beyond this machine that can reach it, best first. Loopback
   * is not in this list -- the panel offers it as its own default option,
   * the same way it is the address picker's default rather than a member
   * of it. */
  addresses: string[]
  port: number
  allowDestructive: boolean
  /** Whether a token has ever been issued. It is shown in plaintext exactly
   * once, at the moment it is minted, and never again -- this only says
   * whether that moment happened. */
  hasToken: boolean
  deviceId: string | null
}

// ── Opening this vault in a browser ─────────────────────────────────────

/** Which network web access answers on. Only Tailscale today; see
 *  `jatayu_server::web::Network`. */
export type WebNetwork = {
  kind: 'tailscale'
  peers: 'sameUser' | { logins: string[] }
}

/** What the web access pane draws. */
export interface WebStatus {
  /** Whether web access can work on this computer's system at all. */
  supported: boolean
  /** The switch is on -- not necessarily answering yet; see `listening`. */
  running: boolean
  /** The addresses actually bound. Empty while something is in the way. */
  listening: string[]
  /** What to open in a browser, best first. */
  urls: string[]
  /** The first of `urls` as an SVG QR code, for a phone's camera; empty
   *  when there is none. Drawn by the backend, as an invitation's is. */
  qrSvg: string
  port: number
  network: WebNetwork
  /** What is in the way, in words, when something is. */
  problem: string | null
  certificate: { names: string[]; at: string } | null
  /** How many browsers are signed in right now. */
  sessions: number
  allowUnlock: boolean
}

// ── Connections ─────────────────────────────────────────────────────────
//
// MCP servers the assistant may use -- Slack, Linear, GitHub, Chrome, ... --
// each signed in as one account. Mirrors `jatayu_core::connection` and
// `jatayu_service::domains::connections`. See `docs/plans/connections.md`.

export type ConnectionId = string

/** Header or environment values, by name. Only ever sent, never read back. */
export type ConnectionValues = Record<string, string>

/** How the client reaches a server. Header and variable values are sealed
 *  apart; only their names are here. */
export type ConnectionTransport =
  | { type: 'http'; url: string; headers: string[] }
  | { type: 'stdio'; command: string; args: string[]; env: string[]; cwd?: string | null }

/** How a connection signs in, beyond any headers or variables it names. */
export type ConnectionAuth =
  | { type: 'none' }
  | { type: 'bearer' }
  | {
      type: 'oAuth'
      /** The person's own client, for a service that does not register one
       *  itself (Slack, Google, GitHub). `null` registers one at sign-in. */
      clientId?: string | null
      /** Empty asks for what the server suggests. */
      scopes: string[]
      /** A fixed loopback port, for a provider that matches redirect
       *  addresses exactly. */
      redirectPort?: number | null
    }

/** What happens when the assistant calls a tool. */
export type ToolPolicy = 'allow' | 'ask' | 'off'

export interface McpConnection {
  id: ConnectionId
  name: string
  preset?: string | null
  transport: ConnectionTransport
  auth: ConnectionAuth
  enabled: boolean
  /** Routines and background jobs may use it. */
  unattended: boolean
  /** The person's choice per tool, by name; a tool not here follows its
   *  own hints (read-only runs, everything else asks). */
  policies: Record<string, ToolPolicy>
  createdAt: string
  updatedAt: string
}

/** A tool's own annotations. Claims, not guarantees. */
export interface ToolHints {
  readOnly?: boolean | null
  destructive?: boolean | null
  idempotent?: boolean | null
  openWorld?: boolean | null
}

export interface RemoteTool {
  name: string
  title?: string | null
  description: string
  inputSchema: unknown
  hints: ToolHints
}

export interface ConnectionServerInfo {
  name: string
  version: string
  protocolVersion: string
  instructions?: string | null
}

export interface ConnectionState {
  server?: ConnectionServerInfo | null
  tools: RemoteTool[]
  toolsAt?: string | null
  lastOk?: string | null
  lastError?: string | null
  needsSignIn: boolean
}

/** Which secrets are set: names and yes/no, never values. */
export interface ConnectionSecretsSet {
  bearer: boolean
  headers: string[]
  env: string[]
  clientSecret: boolean
  signedIn: boolean
  expiresAt?: string | null
}

export type ConnectionStatus = 'off' | 'needsSetup' | 'needsSignIn' | 'error' | 'ready' | 'unknown'

export interface ConnectionView {
  connection: McpConnection
  state: ConnectionState
  secrets: ConnectionSecretsSet
  status: ConnectionStatus
  /** A client is open to it right now. */
  live: boolean
}

export type ConnectionNeedKind =
  'address' | 'clientId' | 'clientSecret' | 'token' | 'header' | 'env'

export interface ConnectionPresetNeed {
  kind: ConnectionNeedKind
  /** The header or variable name, for `header` and `env`; for `address`, the
   *  gap it fills (`{account}`) in the address or a program's arguments. */
  name?: string | null
  label: string
  help: string
  /** It works without. An `address` always says so, for an app that has no
   *  field for one: what asks for it is the gap itself. */
  optional: boolean
  /** No secret: typed in the open. */
  plain?: boolean
}

/** What a service is for: the picker's headings, in the order it draws them. */
export type ConnectionCategory =
  | 'work'
  | 'talk'
  | 'code'
  | 'watch'
  | 'customers'
  | 'money'
  | 'data'
  | 'life'
  | 'automation'
  | 'other'

/** One address of a service that has several: a region, a trial copy. */
export interface ConnectionPlace {
  label: string
  url: string
}

/** A server from before the catalogue grew leaves out what is optional here. */
export interface ConnectionPreset {
  key: string
  name: string
  description: string
  category?: ConnectionCategory
  /** Other words somebody may look for it by. */
  also?: string[]
  transport: ConnectionTransport
  auth: ConnectionAuth
  needs: ConnectionPresetNeed[]
  /** The same service at other addresses; the first is the one in
   *  `transport`. Empty for one address. */
  places?: ConnectionPlace[]
  help: string
  helpUrl?: string | null
}

export interface ConnectionsView {
  connections: ConnectionView[]
  presets: ConnectionPreset[]
  /** Where a sign-in comes back to on a server with an address of its own;
   *  none where it comes back to the computer that began it. */
  returnAddress?: string | null
  /** The services whose sign-ins come back to `localhost` by name and not to
   *  127.0.0.1, by their host (`namesLocalhost`). */
  localhostOnly?: string[]
}

/** Secrets to change. A field left out is left alone; an empty string
 *  removes that secret (for `headers` and `env`, that one name's value). */
export interface ConnectionSecretsPatch {
  bearer?: string
  headers?: ConnectionValues
  env?: ConnectionValues
  clientSecret?: string
}

export interface BegunConnectionSignIn {
  signInId: string
  url: string
}

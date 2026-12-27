// The household's admin site in a browser: the transport.
//
// The desktop app reaches the administration routes through the shell's
// `admin_call`, which holds a token. A browser holds none: the administrator
// signs in with the server's own vault passphrase, the server answers with a
// session cookie (HttpOnly, so nothing here can read it) and a CSRF token, and
// every operation goes to one door, `POST /v1/admin/op`, carrying that token.
// `admin.svelte.ts` picks this file's `siteOp` instead of the shell when
// `isAdminSite` is set, so the components have one code path.
//
// Like the rest of the admin sources, nothing here calls the vault's own door.

import type { AdminOp, SiteState } from './admin'
import { VaultError } from '../types'

let site = false

/** Set by `src/site/main.ts` before anything is drawn: this bundle is the site. */
export function markAdminSite(): void {
  site = true
}

/** Whether this bundle runs as the household's admin site. */
export function isAdminSite(): boolean {
  return site
}

/** What this address looks like from here, offered when the server has none saved. */
export function suggestedPublicAddress(): string {
  return location.host
}

const CSRF_KEY = 'jatayu-admin-csrf'
const CSRF_HEADER = 'x-jatayu-admin-csrf'

let csrf: string | null = null

function keepCsrf(token: string | null): void {
  csrf = token
  try {
    if (token) sessionStorage.setItem(CSRF_KEY, token)
    else sessionStorage.removeItem(CSRF_KEY)
  } catch {
    // Private mode: the token lives in memory for this page only.
  }
}

function heldCsrf(): string | null {
  if (csrf) return csrf
  try {
    csrf = sessionStorage.getItem(CSRF_KEY)
  } catch {
    // as above
  }
  return csrf
}

/** The operations the server asks the passphrase again for. Mirrors `AdminOp::confirm()`. */
const CONFIRMED = new Set<string>([
  'invite',
  'reinvite',
  'enable',
  'disable',
  'remove',
  'revokeDevice',
  'revokeToken',
  'saveModels',
  'setModelKey',
  'clearModelKey',
  'saveServerSettings',
  'setBackupKey',
  'saveBackups',
  'setRegistration',
  'clearRegistration',
])

/** Whether an operation will ask for the passphrase. */
export function needsPassphrase(op: AdminOp): boolean {
  return CONFIRMED.has(op.op)
}

/**
 * Asks the person for the passphrase, naming the operation. `wrong` is set
 * when the last one was refused. `null` means they changed their mind.
 */
export type PassphraseAsker = (op: AdminOp, wrong?: boolean) => Promise<string | null>

let asker: PassphraseAsker | null = null

/** The site registers the modal that asks. */
export function setPassphraseAsker(fn: PassphraseAsker | null): void {
  asker = fn
}

let endedListener: (() => void) | null = null

/** Called when the server stops accepting the session: the site goes back to sign-in. */
export function onSessionEnded(fn: (() => void) | null): void {
  endedListener = fn
}

async function parse<T>(res: Response): Promise<T> {
  let body: unknown = null
  try {
    body = await res.json()
  } catch {
    // not JSON: handled below by status
  }
  if (!res.ok) {
    // The admin routes answer `{code, message}`; `{error: {...}}` is read too.
    type Said = { code?: string; message?: string; error?: { code?: string; message?: string } }
    const said = body as Said | null
    const e = said?.error ?? said
    throw new VaultError(
      e?.code ?? (res.status === 404 ? 'not_found' : res.status === 401 ? 'unauthorized' : 'error'),
      e?.message ?? `The server couldn’t do that. Try again.`,
    )
  }
  return body as T
}

async function post<T>(path: string, body: unknown, withCsrf = false): Promise<T> {
  const headers: Record<string, string> = { 'content-type': 'application/json' }
  if (withCsrf) {
    const token = heldCsrf()
    if (token) headers[CSRF_HEADER] = token
  }
  let res: Response
  try {
    res = await fetch(path, {
      method: 'POST',
      credentials: 'same-origin',
      headers,
      body: JSON.stringify(body),
    })
  } catch {
    throw new VaultError('network', 'Can’t reach the server. Check your connection and try again.')
  }
  return parse<T>(res)
}

/** Who is asking, and whether the server has been set up. Needs no session. */
export async function siteState(): Promise<SiteState> {
  let res: Response
  try {
    res = await fetch('/v1/admin/site/state', { credentials: 'same-origin' })
  } catch {
    throw new VaultError('network', 'Can’t reach the server. Check your connection and try again.')
  }
  return parse<SiteState>(res)
}

interface Signed {
  csrf: string
  state: SiteState
}

/** First run: the code from the server's log, the passphrase to choose, the address. */
export async function siteSetup(
  setupCode: string,
  passphrase: string,
  publicAddress?: string,
): Promise<SiteState> {
  const addr = publicAddress?.trim()
  const done = await post<Signed>('/v1/admin/site/setup', {
    setupCode: setupCode.trim(),
    passphrase,
    ...(addr ? { publicAddress: addr } : {}),
  })
  keepCsrf(done.csrf)
  return done.state
}

export async function siteSignIn(passphrase: string): Promise<SiteState> {
  const done = await post<Signed>('/v1/admin/site/sign-in', { passphrase })
  keepCsrf(done.csrf)
  return done.state
}

export async function siteSignOut(): Promise<void> {
  try {
    await post<unknown>('/v1/admin/site/sign-out', {}, true)
  } finally {
    keepCsrf(null)
  }
}

async function send<T>(op: AdminOp, passphrase?: string): Promise<T> {
  try {
    return await post<T>('/v1/admin/op', { op, ...(passphrase ? { passphrase } : {}) }, true)
  } catch (e) {
    // A refused passphrase and an ended session are both 401 `unauthorized`;
    // the first is told apart by having sent one.
    if (!passphrase && (e as { code?: string }).code === 'unauthorized') {
      keepCsrf(null)
      endedListener?.()
    }
    throw e
  }
}

const TRIES = 3

/**
 * One administration operation. Operations the server confirms ask for the
 * passphrase first (and again if it is refused, a few times); one the server
 * asks for after all is asked for and retried once.
 */
export async function siteOp<T>(op: AdminOp, passphrase?: string): Promise<T> {
  let word = passphrase
  if (word === undefined && needsPassphrase(op) && asker) {
    const given = await asker(op)
    if (given === null) throw new VaultError('cancelled', 'Canceled.')
    word = given
  }
  for (let attempt = 0; ; attempt += 1) {
    try {
      return await send<T>(op, word)
    } catch (e) {
      const code = (e as { code?: string }).code
      const wrong = word !== undefined && code === 'unauthorized'
      const asked = code === 'passphrase_required'
      if ((!wrong && !asked) || !asker || attempt >= TRIES) throw e
      const given = await asker(op, wrong)
      if (given === null) throw new VaultError('cancelled', 'Canceled.')
      word = given
    }
  }
}

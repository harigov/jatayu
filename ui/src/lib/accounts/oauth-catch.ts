// Catching an OAuth sign-in's answer on the device in the person's hand.
//
// When the vault lives on a server, the provider's page cannot send the
// browser back to the server's own loopback: that is another machine. So
// the app binds a port on *this* device, tells the server to return there,
// opens the provider's page, and hands the code it catches to the server,
// which keeps the PKCE verifier and the client secret and does the exchange.
// A code seen here is useless without the verifier.
//
// Where the app cannot catch (a plain browser on web access), or the catch
// falls through, the person pastes the address their browser ended up on.
//
// The shell commands are the contract's `oauth_*`: desktop and phone alike.

/** What the provider's redirect carried back. */
export interface CaughtCode {
  code: string
  state: string
}

/** One catch, begun on this device. */
export interface BegunCatch {
  catchId: string
  /** The loopback address to give `begin_oauth_sign_in` as `redirect`. */
  redirect: string
}

/**
 * Whether this window can catch a redirect at all: inside the app's shell,
 * desktop or phone. False in a plain browser and in the dev mock.
 */
export async function canCatch(): Promise<boolean> {
  const { hasShell, mobileShell, isMock } = await import('../api')
  return !isMock && (hasShell || mobileShell)
}

async function shell<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { shellInvoke } = await import('../api')
  return shellInvoke<T>(cmd, args)
}

export const oauthCatchBegin = () => shell<BegunCatch>('oauth_catch_begin')
export const oauthOpen = (catchId: string, url: string) =>
  shell<boolean>('oauth_open', { catchId, url })
export const oauthCatchWait = (catchId: string, authUrl: string) =>
  shell<CaughtCode>('oauth_catch_wait', { catchId, authUrl })
export const oauthCatchCancel = (catchId: string) => shell<null>('oauth_catch_cancel', { catchId })

/** The `code` on an error from the shell or service, if it has one. */
export function errorCode(e: unknown): string | undefined {
  const code = (e as { code?: unknown } | null)?.code
  return typeof code === 'string' ? code : undefined
}

/**
 * Read the address a browser landed on after the provider's page: its `code`
 * and `state`, or a readable reason there is none. Accepts the whole
 * address, with or without the scheme and host (`?code=..&state=..` alone
 * works too), and trims whatever the person copied around it.
 */
export function parsePastedAddress(text: string): CaughtCode | { error: string } {
  const trimmed = text.trim().replace(/^["'<]+|["'>]+$/g, '')
  if (!trimmed) return { error: 'Paste the address first.' }
  const q = trimmed.indexOf('?')
  const hash = trimmed.indexOf('#')
  const raw = q >= 0 ? trimmed.slice(q + 1) : hash >= 0 ? trimmed.slice(hash + 1) : trimmed
  const query = raw.split('#')[0]
  const params = new URLSearchParams(query)
  const failed = params.get('error')
  if (failed) {
    const why = params.get('error_description')
    return { error: `Sign-in didn’t work: ${why ? why : failed.replace(/_/g, ' ')}.` }
  }
  const code = params.get('code')
  const state = params.get('state')
  if (!code || !state) {
    return { error: 'That address has no sign-in code in it. Paste the whole address.' }
  }
  return { code, state }
}

/** A catch in progress for one sign-in. */
export interface Catcher {
  /** Open the provider's page the way this device does it (a phone shows its
   *  own sheet and comes back). */
  open: (url: string) => Promise<boolean>
  /**
   * Wait for the redirect and hand its code to the server. Resolves when the
   * code was delivered, or when the catch failed for a reason the person can
   * still work round by pasting the address (then the server's own wait
   * carries on); rejects only when the person cancelled or the server turned
   * the code away.
   */
  deliver: (authUrl: string) => Promise<void>
  cancel: () => void
}

/**
 * Begin a sign-in that this device catches, when it should: the app is a
 * client of a server (`isClient`) and can catch. `begin` gets the return
 * address, or none, and starts the sign-in on the server. A server too old to
 * know `redirect` answers `invalid`; the sign-in then begins the old way.
 */
export async function beginCatching<T extends { url: string }>(
  isClient: boolean,
  begin: (redirect?: string) => Promise<T>,
): Promise<{ begun: T; catcher: Catcher | null }> {
  if (!isClient || !(await canCatch())) return { begun: await begin(), catcher: null }
  let started: BegunCatch
  try {
    started = await oauthCatchBegin()
  } catch {
    // This shell cannot catch (an older app): the old way.
    return { begun: await begin(), catcher: null }
  }
  const { catchId } = started
  let begun: T
  try {
    begun = await begin(started.redirect)
  } catch (e) {
    void oauthCatchCancel(catchId).catch(() => {})
    if (errorCode(e) !== 'invalid') throw e
    return { begun: await begin(), catcher: null }
  }
  // A server too old to know `redirect` ignores it and uses its own return
  // address; the provider would never come back here.
  let returnsHere = false
  try {
    returnsHere = new URL(begun.url).searchParams.get('redirect_uri') === started.redirect
  } catch {
    // An address that does not parse is not ours.
  }
  if (!returnsHere) {
    void oauthCatchCancel(catchId).catch(() => {})
    return { begun, catcher: null }
  }
  let cancelled = false
  const catcher: Catcher = {
    open: (url) => oauthOpen(catchId, url).catch(() => false),
    async deliver(authUrl) {
      let got: CaughtCode
      try {
        got = await oauthCatchWait(catchId, authUrl)
      } catch (e) {
        if (cancelled || errorCode(e) === 'cancelled') {
          // Not this app's own cancel: the person closed the phone's sheet.
          const said = cancelled
            ? 'the sign-in was canceled'
            : 'Sign-in was closed before it finished.'
          throw Object.assign(new Error(said), { code: 'cancelled' })
        }
        // Timed out, declined, or no way to listen: the pasted address still works.
        return
      }
      const { api } = await import('../api')
      const answer = await api.deliverOauthCode(got.state, got.code)
      if (!answer.delivered) {
        throw Object.assign(new Error('That sign-in expired. Start again.'), { code: 'expired' })
      }
    },
    cancel() {
      cancelled = true
      void oauthCatchCancel(catchId).catch(() => {})
    },
  }
  return { begun, catcher }
}

/**
 * Wait for the server's own completion while the catcher delivers beside it,
 * so a slow delivery never holds the server's answer up. A delivery that
 * fails (cancelled, expired, or a caught code the server never got) ends the
 * sign-in; one that caught nothing resolves and leaves the server's wait.
 */
export function withDelivery<R>(
  delivery: Promise<void> | undefined,
  awaiting: Promise<R>,
): Promise<R> {
  if (!delivery) return awaiting
  const ended = delivery.then(() => new Promise<never>(() => {}))
  awaiting.catch(() => {})
  return Promise.race([awaiting, ended])
}

/** Which household registration an authorization address belongs to, if any. */
export function householdProvider(
  authUrl: string | undefined | null,
): 'google' | 'microsoft' | null {
  let host: string
  try {
    host = new URL(authUrl ?? '').hostname
  } catch {
    return null
  }
  if (host === 'accounts.google.com') return 'google'
  if (host === 'login.microsoftonline.com') return 'microsoft'
  return null
}

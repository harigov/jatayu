// Where the vault is, asked in one place. A browser, a window on another
// computer and a phone with its own vault each have a different answer, and a
// page that guesses it says "this computer" about somebody else's.
//
// `AppState` hands these the facts; this file imports nothing, so the answers
// can be checked without a page.

export interface Where {
  /** A browser on web access. */
  web: boolean
  /** The phone app. */
  mobile: boolean
  /** A window or a phone on a vault on another computer. */
  remote: boolean
  /** What the boot answer said about holding the vault itself. Unsaid is yes. */
  local: boolean | undefined
}

/** The vault is on the device in the person's hand. */
export function vaultIsHere(w: Where): boolean {
  return !w.web && !w.remote && w.local !== false
}

/** Where the vault is, as words: the first time a page mentions it. */
export function vaultPlace(w: Where): string {
  if (!vaultIsHere(w)) return 'the computer that holds your vault'
  return w.mobile ? 'this phone' : 'this computer'
}

/** The same, where the page has already said which computer. */
export function vaultPlaceShort(w: Where): string {
  return vaultIsHere(w) ? vaultPlace(w) : 'that computer'
}

/**
 * What to say where `what` (where backups go, say) cannot be changed from
 * here. `shared` is a server holding several people's vaults, `computerShell`
 * the desktop app, and `lend` the label of the box that lets it change them.
 */
export function destinationNote(
  what: string,
  at: { shared: boolean; computerShell: boolean; lend: string },
): string {
  // On a shared server a phone or a browser may, once the password is typed
  // again, so this is somebody's own computer holding the vault.
  if (!at.computerShell) return `${what} can be changed only on the computer that holds your vault.`
  return at.shared
    ? `${what} can’t be changed from this connection. Sign in again and check “${at.lend}”.`
    : `${what} can’t be changed from this connection. Change it on that computer, or connect again with its “Connect a computer Jatayu can use” link.`
}

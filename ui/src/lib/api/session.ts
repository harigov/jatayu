import { call, invoke } from './transport'

export const sessionApi = {
  /** `user` is the name a browser signs in with on a server of several people. */
  unlock: (password: string, user?: string) => {
    // The service's `unlock` takes only the password; `user` is for the
    // browser's own sign-in (`web.ts`), which reads it off the same call.
    const args: { password: string } = user ? Object.assign({ password }, { user }) : { password }
    return call('unlock', args)
  },
  /**
   * Check a password without opening or closing anything.
   *
   * What a window asks when its own screen was locked and the vault behind it
   * never was. Costs the same Argon2 derivation an unlock costs and counts
   * against the same lockout, deliberately.
   */
  verifyPassword: (password: string) => call('verifyPassword', { password }),
  /** What the service would let this window do, so a page can say so first. */
  callerMay: () => call('callerMay', {}),
  /** How long before a client hides what it is showing. */
  setAutoLock: (seconds: number) => call('setAutoLock', { seconds }),
  /** How long before the machine holding the vault drops its key. 0 is never. */
  setForgetKey: (seconds: number) => call('setForgetKey', { seconds }),
  /**
   * Keep this vault's key in this machine's keychain, or take it out again.
   *
   * The password is asked for on the way *on*, and only then: this is the one
   * switch whose whole effect is that the password stops being needed, so
   * pressing it should cost the password once from somebody who knows it,
   * rather than being available to anybody who wandered past an unlocked
   * screen. Answers with what the setting now is.
   */
  setOpensItself: (on: boolean, password: string | null) =>
    invoke<boolean>('set_opens_itself', { on, password }),
  /**
   * For a window on a vault on another computer: say whether signing in to
   * this computer is the lock, so the window stops locking itself when left
   * alone. Nothing is kept but the choice; the vault on the other computer is
   * not changed. The password is asked for on the way on, as for
   * `setOpensItself`, and checked by the other computer. Answers with what
   * the setting now is.
   */
  setTrustsLogin: (on: boolean, password: string | null) =>
    invoke<boolean>('set_trusts_login', { on, password }),
  /** Defers the moment the key is dropped; called on real user interaction.
   *  `app` is the section on screen, for Activity, and left out where nobody
   *  is looking: see `touch` in `state.svelte.ts`. */
  touch: (app?: string) => call('touch', app ? { app } : {}),
  /** Returns true if the vault has just dropped its key. Polled on a timer. */
  pollAutoLock: () => call('pollAutoLock', {}),
}

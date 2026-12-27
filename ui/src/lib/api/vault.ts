import { callCommand, invoke } from './transport'
import type {
  Bootstrap,
  Connected,
  Connection,
  Enrolled,
  FoundServer,
  ModelSources,
  MyDevice,
  PickedFolder,
  VaultStatus,
} from '../types'
import type { WakeChange, WakeContact, WakeTest } from '../settings/wake'
import type { UsageSummary } from '../models/usage'

export const vaultApi = {
  bootstrap: () => invoke<Bootstrap>('bootstrap'),

  /**
   * `settings` is whatever the chosen backend asked for in its spec — a
   * connection URL, a schema name — and is omitted for a backend that needs
   * only a folder. It is sealed under the vault password on the way in, so
   * a database credential does not end up readable in the vault header.
   */
  createVault: (opts: {
    path: string
    name: string
    backend: string
    settings?: Record<string, string>
    password: string | null
  }) => invoke<VaultStatus>('create_vault', opts),

  openVault: (path: string) => invoke<VaultStatus>('open_vault', { path }),

  // ── OpenRouter, and the phone's folder picker ──────────────────────
  /** Android: the system's folder picker. Answers no uri when the person backed out. */
  pickPhoneFolder: () => invoke<PickedFolder>('phone_pick_folder'),

  // ── Another computer's vault ───────────────────────────────────────
  //
  // A remote client is this same application, with its own window, its own
  // tray and its own keyboard; only the machine the commands run on differs.
  // Everything below `api` is unchanged when one of these is in effect --
  // which is the whole claim, and why there is nothing here but connecting.

  /** Every server this copy has paired with. */
  remotes: () => invoke<Connection[]>('list_remotes'),
  /** Jatayu servers nearby (this network, the tailnet). Desktop shell only. */
  findServers: () => invoke<FoundServer[]>('find_servers'),

  /**
   * Pair from a link somebody copied, and connect.
   *
   * One call rather than pair-then-connect: a pairing that succeeded and a
   * connection that then failed would leave a row in the picker whose token
   * there is no way to know is good.
   */
  connectRemote: (link: string, password: string, desktop: boolean) =>
    invoke<Connected>('connect_remote', { link, password, desktop }),

  /** Reconnect to one already paired with. */
  reconnectRemote: (id: string) => invoke<Connected>('reconnect_remote', { id }),

  /**
   * Sign in to a server holding several people's vaults, by the name and
   * password the person chose when they joined. `desktop` is their yes to
   * Jatayu there using this computer. Answers as `connectRemote` does.
   */
  connectRemoteLogin: (link: string, user: string, password: string, desktop: boolean) =>
    invoke<Connected>('connect_remote_login', { link, user, password, desktop }),

  /**
   * Join a server with an invitation: the code the administrator gave, and
   * the password this person chooses. Answers as `connectRemote` does plus the
   * recovery code, which is shown once and never kept.
   */
  enrollRemote: (link: string, code: string, password: string, desktop: boolean) =>
    invoke<Enrolled>('enroll_remote', { link, code, password, desktop }),

  /**
   * Whether the computer `link` names takes a new password set with the
   * recovery code, as things stand.
   */
  remoteCanRecover: (link: string) => invoke<boolean>('remote_can_recover', { link }),

  /**
   * Set a new password with the recovery code from a device that is not
   * paired, and connect. Answers as `enrollRemote` does, with the code that
   * replaces the one used.
   */
  recoverRemote: (
    link: string,
    user: string,
    code: string,
    password: string,
    desktop: boolean,
    signOutOthers: boolean,
  ) => invoke<Enrolled>('recover_remote', { link, user, code, password, desktop, signOutOthers }),

  // ── Your own paired devices ────────────────────────────────────────
  //
  // Answered by the server a window is connected to, so only a remote window
  // or a browser has them.

  /** Every device paired to you, the one asking marked. */
  myDevices: () => callCommand<MyDevice[]>('list_my_devices', {}),
  /** Unpair one of them; its keyboard goes with it. */
  removeMyDevice: (id: string) => callCommand<void>('remove_my_device', { id }),
  /** Unpair every device and browser of yours but the one asking. */
  signOutOtherDevices: () => callCommand<{ removed: number }>('sign_out_other_devices', {}),

  /**
   * Let this device send its half of the key back when the server restarts,
   * so the vault opens without a password. Asks the password. True when it
   * is now on.
   */
  enableRemoteUnlock: (password: string) => invoke<boolean>('enable_remote_unlock', { password }),

  /** Take this device's half of the key away again. True when it is now off. */
  disableRemoteUnlock: () => invoke<boolean>('disable_remote_unlock'),

  /** Make (or replace) the recovery code. Shown once; the password is asked. */
  setRecoveryCode: (password: string) =>
    callCommand<{ code: string }>('set_recovery_code', { password }),

  /** Remove the recovery code. The password is asked. */
  clearRecoveryCode: (password: string) => callCommand<void>('clear_recovery_code', { password }),

  /**
   * Choose a new password with the recovery code, from the lock screen. The
   * answer carries a NEW recovery code: the old one is spent.
   */
  resetPasswordWithRecovery: (code: string, next: string) =>
    callCommand<{ code: string }>('reset_password_with_recovery', { code, next }),

  /**
   * Whose each model slot is -- the server's or the person's own. Answers
   * nothing on a personal installation, and a build without the command
   * answers the same: callers treat a failure as "all their own".
   */
  modelSources: () => callCommand<ModelSources>('model_sources', {}),

  /** Look at a vault in this process again. The pairing survives. */
  disconnectRemote: () => invoke<void>('disconnect_remote'),

  /** Say whether Jatayu on the computer the connection `id` is to may use
   *  this one. */
  setLendsDesk: (id: string, on: boolean) => invoke<void>('set_lends_desk', { id, on }),

  /** Forget a pairing: the connection and its token. */
  forgetRemote: (id: string) => invoke<void>('forget_remote', { id }),

  // ── When the server restarts ───────────────────────────────────────

  /** How the server reaches this person while their vault is locked. */
  wakeContact: () => invoke<WakeContact>('get_wake_contact'),
  setWakeContact: (change: WakeChange) => invoke<WakeContact>('set_wake_contact', { ...change }),
  /** A new topic; the old one stops working. */
  rotateWakeTopic: () => invoke<WakeContact>('rotate_wake_topic'),
  /** Send the fixed test notice over every channel that is on. */
  testWakeContact: () => invoke<WakeTest>('test_wake_contact'),

  // ── This month's share of the server's models ──────────────────────

  /** Counts only. A personal installation answers `shared: false`. */
  usageThisMonth: () => callCommand<UsageSummary>('usage_this_month', {}),
}

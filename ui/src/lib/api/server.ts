import { invoke } from './transport'
import type { AdminOp, AdminStatus, AdminWhoami } from '../admin/admin'
import type { MirrorSettings, MirrorStatus } from '../files/mirror'

export const serverApi = {
  // ── Administering a server ─────────────────────────────────────────
  //
  // Shell commands, not service commands: they act on the server, not on this
  // person's vault, and the administrator's token stays in the shell. The page
  // names an operation (`AdminOp`) and never a path.

  /** Whether this window can offer the page, and whether a token is held. No network. */
  adminStatus: () => invoke<AdminStatus>('admin_status'),
  /** Check a pasted token with the server and keep it only if it is accepted. */
  setAdminToken: (token: string) => invoke<AdminWhoami>('set_admin_token', { token }),
  /** Forget the token this computer holds for the server. */
  clearAdminToken: () => invoke<void>('clear_admin_token'),
  /** One administration request; answers the route's JSON as it came. */
  adminCall: <T>(op: AdminOp) => invoke<T>('admin_call', { op }),

  // ── A copy of your files on this computer ──────────────────────────

  mirrorStatus: () => invoke<MirrorStatus>('mirror_status'),
  /** Save the settings. `adoptExisting` agrees to upload what is already in a folder that is not empty. */
  mirrorSaveSettings: (settings: MirrorSettings, adoptExisting = false) =>
    invoke<MirrorStatus>('mirror_save_settings', { settings, adoptExisting }),
  /** Ask where the copy should live; null if cancelled. */
  mirrorPickRoot: () => invoke<string | null>('mirror_pick_root'),
  mirrorSyncNow: () => invoke<void>('mirror_sync_now'),
  /** Go ahead with removals a pass held back. */
  mirrorConfirmHeldBack: () => invoke<void>('mirror_confirm_held_back'),
  /** Show the folder in the file manager. */
  mirrorReveal: () => invoke<void>('mirror_reveal'),
}

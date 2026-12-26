import { call, invoke } from './transport'
import type {
  BackupAccessKey,
  BackupLook,
  BackupProgress,
  BroughtBack,
  Destination,
  OtherVault,
  VaultStatus,
} from '../types'

export const backupsApi = {
  // ── Backups ──────────────────────────────────────────────────────────
  //
  // Settings → Backup: sealed, date-stamped copies of the vault, to a folder
  // or a bucket, on a schedule. Every call but the last three answers the
  // whole `BackupView`, so the pane is told what was stored and what is
  // running rather than what it asked for. `lib/settings/backup.svelte.ts` is the
  // one caller.

  /**
   * Store the access key an S3 destination with `credentials: 'stored'`
   * signs with, sealed in the vault. There is deliberately no call that
   * reads it back: `BackupView.hasKeys` says only that one is there.
   */
  setBackupKeys: (accessKeyId: string, secretAccessKey: string) =>
    call('setBackupKeys', { accessKeyId, secretAccessKey }),

  /**
   * "Back up now": starts one in the background and answers at once with
   * `running` set. Rejects with `busy` when one is running already.
   */
  runBackup: () => call('runBackup', {}),
  /** What it had sent stays at the destination and is used by the next one. */
  cancelBackup: () => call('cancelBackup', {}),
  /** Write to the saved destination from now on, though another computer has
   *  been writing there. Starts nothing by itself. */
  takeOverBackups: () => call('takeOverBackups', {}),
  /** Let backups go on after a restore that left files out (`BackupView.held`). */
  carryOnBackups: () => call('carryOnBackups', {}),

  /** The copies kept at the saved destination, newest first. Asks the
   *  destination, so it can fail the way a backup would. */
  backupSnapshots: () => call('backupSnapshots', {}),

  /**
   * Try a destination before it is saved: write a small file there, read it
   * back, delete it, and say whether this vault's backups are there already.
   * A destination that does not work is `ok: false` and a message, not a
   * rejection.
   */
  checkBackupDestination: (destination: Destination) =>
    call('checkBackupDestination', { destination }),

  /**
   * Ask the shell for a folder: the platform's own picker, titled `title`.
   * Desktop only -- a browser on web access has no shell to ask. Answers
   * `null` when the dialog was dismissed, which is not an error. Only the
   * path comes back; nothing is read or written there.
   */
  pickFolder: (title: string) => invoke<string | null>('pick_folder', { title }),

  // ── Restoring ────────────────────────────────────────────────────────
  //
  // The shell's, not the service's: they put a different vault in front of
  // this window, on a computer or phone that may not have one yet. See
  // `commands/restore.rs`; `lib/settings/restore.svelte.ts` is the caller.

  /** What the backups at a place are of, and which copies there are. */
  lookAtBackup: (destination: Destination, accessKey: BackupAccessKey | null) =>
    invoke<BackupLook>('look_at_backup', { destination, accessKey }),
  /** Copy a vault out of a backup into a folder of its own. Takes as long as
   *  the download does; the vault open now stays open. */
  restoreBackup: (opts: {
    destination: Destination
    accessKey: BackupAccessKey | null
    /** `null` for the newest. */
    snapshot: string | null
    password: string | null
    recoveryCode: string | null
    allowUnencrypted: boolean
  }) => invoke<BroughtBack>('restore_backup', opts),
  /** How far it is, or `null` when none is going on. */
  restoreProgress: () => invoke<BackupProgress | null>('restore_progress'),
  /** Stop it. `restoreBackup` then rejects, with nothing left behind. */
  cancelRestore: () => invoke<void>('cancel_restore'),
  /** Open the vault at `path` in place of this one, which is remembered. */
  switchVault: (path: string) => invoke<VaultStatus>('switch_vault', { path }),
  /** The vaults here that are not the one open: those a restore took the place
   *  of, and any restored and not opened yet. The last one left is first. */
  otherVaults: () => invoke<OtherVault[]>('other_vaults'),
}

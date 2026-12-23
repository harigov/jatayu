import { call, invoke } from './transport'
import type { BackupSettings, Destination } from '../types'

export const backupsApi = {
  // ── Backups ──────────────────────────────────────────────────────────
  //
  // Settings → Backup: sealed, date-stamped copies of the vault, to a folder
  // or a bucket, on a schedule. Every call but the last three answers the
  // whole `BackupView`, so the pane is told what was stored and what is
  // running rather than what it asked for. `lib/settings/backup.svelte.ts` is the
  // one caller.

  backupSettings: () => call('backupSettings', {}),
  saveBackupSettings: (settings: BackupSettings) => call('saveBackupSettings', { settings }),

  /**
   * Store the access key an S3 destination with `credentials: 'stored'`
   * signs with, sealed in the vault. There is deliberately no call that
   * reads it back: `BackupView.hasKeys` says only that one is there.
   */
  setBackupKeys: (accessKeyId: string, secretAccessKey: string) =>
    call('setBackupKeys', { accessKeyId, secretAccessKey }),
  clearBackupKeys: () => call('clearBackupKeys', {}),

  /**
   * "Back up now": starts one in the background and answers at once with
   * `running` set. Rejects with `busy` when one is running already.
   */
  runBackup: () => call('runBackup', {}),
  /** What it had sent stays at the destination and is used by the next one. */
  cancelBackup: () => call('cancelBackup', {}),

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
}

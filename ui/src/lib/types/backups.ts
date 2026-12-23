// ── Backups ──────────────────────────────────────────────────────────────
//
// Mirrors `jatayu_core::backup` and `jatayu_service::domains::backup`.
// A destination holds a repository: every file cut into sealed chunks, and
// one sealed, date-stamped manifest per copy. Copies share the chunks that
// did not change, so keeping seven costs about one vault plus a week.

/** Hours between backups that Settings offers. */
export const BACKUP_FREQUENCIES = [1, 6, 24, 168] as const

/** Where an S3 destination's credentials come from. */
export type S3Credentials =
  /** `AWS_*` variables, `~/.aws` profiles, or what the AWS CLI exports. */
  | 'thisComputer'
  /** An access key pasted into Settings, sealed in the vault. */
  | 'stored'

/** Where backups go. */
export type Destination =
  | { type: 'folder'; path: string }
  /** A folder the person picked on this phone (Android's document tree). */
  | { type: 'phoneFolder'; uri: string; label: string }
  | {
      type: 's3'
      bucket: string
      /** Folder inside the bucket, no leading or trailing slash. */
      prefix: string
      region?: string | null
      /** Base URL of an S3-compatible service (R2, B2, MinIO…); null for Amazon. */
      endpoint?: string | null
      /** `~/.aws` profile; null for `AWS_PROFILE`, then `default`. */
      profile?: string | null
      credentials: S3Credentials
    }
  | {
      type: 'gcs'
      bucket: string
      prefix: string
      /** A key file to use instead of the application default credentials. */
      credentialsFile?: string | null
    }

export interface BackupSettings {
  enabled: boolean
  destination: Destination | null
  /** One of `BACKUP_FREQUENCIES`. */
  everyHours: number
  /** Copies kept, 1–100. */
  keep: number
  /** Also copy this computer's own settings folder. */
  includeConfig: boolean
}

/** What one backup did. */
export interface BackupReport {
  snapshot: string
  files: number
  bytes: number
  uploadedBytes: number
  uploadedChunks: number
  removedSnapshots: number
  removedChunks: number
  seconds: number
  /** Files that went away between being listed and being read. */
  skipped: string[]
  /** The files folder was set up but not there (a locked volume, a drive
   *  not mounted), so this copy carries the last one's copy of it forward. */
  filesFolderUnavailable?: boolean
}

export interface BackupStatus {
  /** The destination this is about, as `label` names it. */
  destination: string | null
  lastAttempt: string | null
  lastSuccess: string | null
  lastError: string | null
  failingSince: string | null
  lastReport: BackupReport | null
  /** When somebody last pressed Stop; the schedule then waits an interval. */
  stoppedAt?: string | null
  /** Every destination a backup has been made to, by `label`. */
  used?: string[]
}

export type BackupPhase = 'preparing' | 'listing' | 'copying' | 'pruning'

/** A backup in progress. */
export interface BackupProgress {
  phase: BackupPhase
  /** Started from the button rather than by the clock. */
  manual: boolean
  filesDone: number
  filesTotal: number
  bytesDone: number
  bytesTotal: number
  uploadedBytes: number
  uploadedChunks: number
  started: string
}

/** What every backup command answers with. */
export interface BackupView {
  settings: BackupSettings
  status: BackupStatus
  running: BackupProgress | null
  nextDue: string | null
  /** An S3 access key is stored. */
  hasKeys: boolean
  /** False for a vault whose database is on a server. */
  supported: boolean
  /** False: backups are no more private than the vault. */
  encrypted: boolean
  /** The folder "this computer's settings" means. */
  configDir: string
}

/** One copy kept at the destination. */
export interface SnapshotInfo {
  name: string
  created: string
}

/** What trying a destination came to. */
export interface DestinationCheck {
  ok: boolean
  message: string
}

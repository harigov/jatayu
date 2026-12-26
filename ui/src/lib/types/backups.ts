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
  /** When the oldest copy still kept was made. */
  oldest?: string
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
  /** Set after a restore that left files out, until the person says to carry
   *  on: no backup is made while it is. */
  held?: RestoredProblem[]
}

/** A file a copy holds that a restore could not put back. */
export interface RestoredProblem {
  path: string
  why: string
}

/** A file a restore put back under a name this computer can hold. */
export interface RenamedFile {
  from: string
  to: string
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

/** An S3 access key typed to reach a backup. Never stored by the restore. */
export interface BackupAccessKey {
  accessKeyId: string
  secretAccessKey: string
}

/** What a place holds, as far as can be told without the password
 *  (`backup::bring_back::BackupLook`). */
export interface BackupLook {
  /** The vault's name, when the copies were made. */
  name: string
  /** False for a vault with no password: its copies need none. */
  encrypted: boolean
  /** The recovery code opens these copies too. */
  recoveryCode: boolean
  /** Newest first. */
  copies: SnapshotInfo[]
}

/** A vault brought back into a folder of its own, not opened yet. */
export interface BroughtBack {
  path: string
  report: {
    snapshot: string
    /** Newer copies that would not open, when the newest was asked for. */
    passedOver: string[]
    files: number
    bytes: number
    /** Where the files folder's files were put, if the copy had any. */
    filesFolder: string | null
    filesFolderRestored: number
    /** Files left as they were, because one was already there. */
    filesFolderKept: number
    /** Files in the copy that could not be put back. */
    skipped: RestoredProblem[]
    renamed: RenamedFile[]
  }
}

/** A vault here that is not the one open (`commands/restore.rs`). */
export interface OtherVault {
  path: string
  name: string
  /** When it was last left for another; `null` for one restored and not
   *  opened yet. */
  until: string | null
}

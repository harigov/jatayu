// ── The vault, its backend and other computers ───────────────────────────

export interface StoreStats {
  journals: number
  entries: number
  blobs: number
  blobBytes: number
  /** How many of `entries` are pages of the assistant's own journal. */
  assistantEntries?: number
}

/**
 * What a backend can and cannot do, in the order `store::Capabilities`
 * declares it. The interface reads this to hide an app a backend cannot
 * carry, rather than to surface an error when somebody clicks it.
 */
export interface Capabilities {
  blobs: boolean
  transactional: boolean
  humanReadable: boolean
  maxBlobBytes?: number | null
  /** Backend carries the task domain, so the todo app can be offered. */
  tasks: boolean
  /**
   * Backend carries the calendar domain.
   *
   * The calendar app needs *both*: it draws time blocks, which belong to the
   * task domain, over events, which belong to this one. `app.supportsCalendar`
   * is the pair, and is what the sidebar reads.
   */
  calendars: boolean
  /**
   * Backend carries the library domain, so the library app can be offered.
   *
   * Independent of the other two, unlike the calendar: nothing in the library
   * reads a task or an event, so it is offered on any backend that carries
   * this alone.
   */
  library: boolean
  /**
   * Backend carries the tracking domain, so readings have somewhere to live.
   *
   * False hides tracking entirely, settings included: offering to configure
   * what cannot then be recorded is worse than not offering it.
   */
  trackers: boolean
  /**
   * Backend carries the purpose domain, so areas and goals have somewhere to
   * live and the balance report can be asked for.
   *
   * False hides the Overview app and every purpose picker with it: offering
   * to file a task under a goal that cannot be stored is worse than not
   * offering it.
   */
  purpose: boolean
  /**
   * Backend carries the note domain, so writing that is not filed under a day
   * has somewhere to live. False hides the Notes app, and takes the
   * assistant's note tools with it.
   */
  notes: boolean
  /**
   * Backend carries the routine domain, so the assistant can have standing
   * work and a log of what it did.
   *
   * False hides the routines. The rail still works: talking to it needs
   * nothing from there.
   */
  routines: boolean
  /**
   * Backend carries background jobs, so the assistant can take on a question
   * that needs more time than a turn and come back with the answer.
   */
  jobs?: boolean
  /**
   * Backend keeps writing help: each use of the writing shortcut over text
   * selected in another application, and what came of it.
   */
  writing?: boolean
  /**
   * Backend carries proposals: work the assistant prepared for the person to
   * accept or decline. False hides dreaming and every ghost.
   */
  proposals?: boolean
  /**
   * Backend carries the assistant's own domain, so its settings, threads and
   * memory have somewhere to live.
   *
   * False hides the chat panel entirely rather than offering one whose
   * conversation vanishes when the window closes.
   */
  agent: boolean
  /**
   * Backend implements `accounts::AccountStore`, so a mailbox provider can be
   * signed in to at all. False hides Settings → Accounts, the Mail app and
   * the calendar's "other people's calendars".
   */
  accounts: boolean
  /**
   * Backend implements `mail::MailStore`, so a synced mailbox has somewhere
   * to keep its mailboxes, messages, threads, bodies, drafts and outbox.
   *
   * False hides the Mail app entirely, the way `library` hides the library
   * app. A backend that carries this in practice carries `accounts` too --
   * see `app.supportsMail`.
   */
  mail: boolean
  /**
   * Backend implements `news::NewsStore`, so the sources somebody follows in
   * the Feed and the stories they bring have somewhere to live. False hides
   * the Feed app. Newsletters are offered only when `mail` is true as well.
   */
  news?: boolean
  /**
   * Backend implements `money::MoneyStore`, so linked banks, accounts kept
   * by hand, their transactions, categories and budgets have somewhere to
   * live. False hides the Money app.
   */
  money?: boolean
  /** The Screen time app: heartbeats and reports. */
  screentime?: boolean
  /** The files catalog: the Files app, and apps keeping files in the
   *  files folder rather than as blobs inside their own records. */
  files?: boolean
  /** The Health app: samples, medications, conditions, labs, meals. */
  health?: boolean
  /** Practice: topics, and the cards and cases in them. */
  practice?: boolean
}

export interface VaultStatus {
  name: string
  backend: string
  unlocked: boolean
  encrypted: boolean
  /** Seconds of idleness before a client hides what it is showing. */
  autoLockSeconds: number
  /**
   * Seconds of idleness before the machine holding the vault drops its key.
   * 0 is never, which is the default: that machine serves this vault to other
   * windows and to the assistant, and none of them should lose it because one
   * keyboard went quiet.
   */
  forgetKeySeconds: number
  path: string
  /**
   * False when another process holds this vault's write lock — a second copy
   * of the app, or the CLI. Reads work; every write is refused with
   * `vault_in_use`.
   */
  writable: boolean
  stats?: StoreStats
  capabilities?: Capabilities
  /**
   * Whether this vault has a recovery code: a second way in, made when the
   * person joined a server or when they asked for one. Left out by a build
   * that has none, which reads as not set.
   */
  recoverySet?: boolean
}

/**
 * One field a backend must be told before it can be opened.
 *
 * The setup screen renders whatever the backend declares rather than knowing
 * which backends exist — so a backend that later needs two fields, or none,
 * changes in Rust and nowhere here.
 */
export interface SettingSpec {
  key: string
  label: string
  /** Shown greyed in the empty field. Never a real credential. */
  placeholder: string
  required: boolean
  /** Masked on entry, and never sent back to the interface afterwards. */
  secret: boolean
}

/** A storage backend as the vault-creation screen sees it. */
export interface BackendInfo {
  id: string
  /** Short human name, e.g. "On this computer". */
  name: string
  description: string
  /** Empty for a backend that needs nothing but a folder. */
  settings: SettingSpec[]
}

/** What the app knows before any vault is opened. */
export interface Bootstrap {
  vaultExists: boolean
  defaultPath: string
  backends: BackendInfo[]
  status: VaultStatus | null
  /** The command surface this build speaks. For bug reports, not for logic. */
  protocol: number
  /** Vaults on other computers this copy has paired with. */
  remotes: Connection[]
  /** The one this window is looking at, if it is looking at one. */
  remote: Connection | null
  /**
   * Whether this machine holds the key, so the vault opens without a password
   * when the process starts. Off unless somebody turned it on.
   */
  opensItself: boolean
  /**
   * A window on a vault on another computer: the person said that signing in
   * to this computer is the lock, so the window does not lock itself when
   * left alone. Always false on a vault here (that is `opensItself`), on a
   * phone (the app lock) and in a browser.
   */
  trustsLogin: boolean
  /**
   * The windows here are locked (`windowlock.rs`) though the vault may be
   * open. Always false on a phone, absent in a browser.
   */
  windowsLocked?: boolean
  /**
   * The phone shell: always a remote client, so setup offers pairing and
   * never a vault of its own. Absent from a browser on web access.
   */
  mobile?: boolean
  /**
   * What the program hosting the service can do at all. A boot that does not
   * say cannot: a shared server says nothing until somebody signs in.
   */
  capabilities?: HostCapabilities
  /**
   * This shell holds the vault itself (a phone that keeps its own vault, or
   * the desktop). Absent from an old shell: read as "not on a phone".
   */
  local?: boolean
  /**
   * A phone that keeps a vault of its own and is using a computer's instead:
   * its own is closed until it goes back. Absent from an old shell and a
   * browser.
   */
  ownVaultAside?: boolean
  /**
   * The name on this computer's account, which setup starts its name field
   * from. Only the desktop shell sends it, for a vault on this computer.
   */
  personName?: string
}

/**
 * What the host running the service can do at all
 * (`jatayu_service::host::Capabilities`). Not a backend's `Capabilities`.
 */
export interface HostCapabilities {
  runPrograms: boolean
  driveBrowser: boolean
  /**
   * Whether a page can be opened in a browser nobody sees and read there: a
   * computer's Chrome, or a phone's own web view. Absent from an older one.
   */
  readInBrowser?: boolean
  localModels: boolean
  recordMeetings: boolean
  serveOthers: boolean
}

/** A folder the person chose through the system's picker; empty when they backed out. */
export interface PickedFolder {
  uri?: string | null
  label?: string | null
}

/**
 * What connecting to another computer answers with.
 *
 * Both halves, because neither can be derived from the other. The interface
 * used to match the new connection out of the list by comparing the vault's
 * *name*, which is wrong the moment somebody has two machines each holding a
 * vault called "Journal" -- and that is the default name.
 */
export interface Connected {
  status: VaultStatus
  connection: Connection
}

/**
 * A vault on another computer that this copy has paired with.
 *
 * The token is deliberately not here. It is a bearer credential to an unlocked
 * vault and lives in the operating system's keychain; this is what the picker
 * needs to draw a row and what the client needs to pin a certificate.
 */
export interface Connection {
  id: string
  /** What that vault calls itself. */
  name: string
  /** `host:port`, as dialled. */
  host: string
  /** The certificate's SHA-256, hex. */
  fingerprint: string
  certPem: string
  paired: string
  /**
   * Whose vault this is on a server holding several people's: their sign-in
   * name. Absent for a personal computer's vault, which has no name but its
   * own.
   */
  user?: string
  /**
   * Whether the person at this computer lets Jatayu on that one use it.
   * Absent: never asked, which is a no.
   */
  lendsDesk?: boolean
}

/**
 * What a server says about itself before anybody has signed in -- the part
 * of its hello this interface reads. `multiUser` is true on a server holding
 * several people's vaults, where a person signs in by name and password
 * rather than pairing with a code; absent from a personal server and from one
 * older than the field.
 */
export interface RemoteHello {
  multiUser?: boolean
}

/**
 * What joining a server with an invitation answers: the same as connecting,
 * and the recovery code -- shown once, never kept by the server.
 */
export interface Enrolled extends Connected {
  recoveryCode: string
}

/**
 * A recovery code, as `set_recovery_code` and `reset_password_with_recovery`
 * answer it: shown to the person once, never kept anywhere else.
 */
export interface RecoveryIssued {
  code: string
}

/** What a paired device is, as the list of your own names it. */
export type MyDeviceKind = 'computer' | 'device' | 'keyboard' | 'tool' | 'collector'

/** One of your own paired devices, as `list_my_devices` answers it. */
export interface MyDevice {
  id: string
  name: string
  kind: MyDeviceKind
  created: string
  lastSeen: string
  /** Unused for long enough that it has to be connected again. */
  expired: boolean
  /** The one asking. */
  current: boolean
}

/**
 * What the service would let this caller do, answered by the same checks that
 * would refuse it (`caller_may`).
 */
export interface CallerMay {
  /** Change where data is sent: a model, a backup, an account, a connection. */
  changeDestinations: boolean
  /** Add a connection that runs a program on the computer. */
  addPrograms: boolean
}

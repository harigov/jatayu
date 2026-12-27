// ---- Screen time ---------------------------------------------------------
//
// Mirrors `jatayu_core::screentime`. See `docs/plans/screentime.md`.

export type ScreenSpanId = string
export type ScreenAppId = string
export type ScreenCategoryId = string

/** What a span is of: a desktop app, or a website in a browser. */
export type SpanKind = 'app' | 'site'

/** A person's label for one app or site, by its item key
 *  (`app:firefox`, `site:youtube.com`). */
export interface ScreenApp {
  id: ScreenAppId
  key: string
  kind: SpanKind
  /** Empty keeps the collector's name. */
  name: string
  /** Absent falls back to the suggested category, unless `uncategorized`. */
  category?: ScreenCategoryId | null
  uncategorized: boolean
  /** Left out of every total. */
  ignored: boolean
  /** Sites only: count each host under this domain separately. */
  split: boolean
  createdAt: string
  updatedAt: string
}

export interface ScreenCategory {
  id: ScreenCategoryId
  name: string
  /** `#rrggbb`, or empty for the default. */
  color: string
  /** The starter category this began as (`work`, `social`, ...), or empty. */
  builtin: string
  sortOrder: number
  createdAt: string
  updatedAt: string
}

export interface ScreenTimeSettings {
  /** 1..60. Collectors stop counting after this long without input. */
  idleMinutes: number
  keepTitles: boolean
  /** Clear titles from spans older than this many days; the time itself is
   *  kept. 0 keeps titles as long as the spans. */
  titleDays: number
  /** App ids that are browsers, beyond the ones already known. */
  browsers: string[]
  /** Limits on websites, enforced by the browser extension. Saved through
   *  `jatayu_core::screentime::limits::clean_limits`, which tidies and
   *  checks them (see `SiteLimit`). Absent from a vault that never saved
   *  any; left out of a save, the vault keeps the ones it has. */
  limits?: SiteLimit[] | null
}

/** A limit on some websites, which the browser extension enforces. Mirrors
 *  `jatayu_core::screentime::SiteLimit`; what each field means exactly is
 *  documented there. */
export interface SiteLimit {
  /** Made by the interface and kept: `[A-Za-z0-9_-]`, at most 64. */
  id: string
  /** What the person calls it. Empty: the sites, joined. */
  name: string
  /** Bare lower-case hosts (`youtube.com`); each covers its subdomains.
   *  The browser extension enforces these. */
  sites: string[]
  /** App ids as a phone reports them -- an Android package
   *  (`com.instagram.android`) or an iOS bundle id -- lower case. The phone
   *  app enforces these on Android; an iPhone enforces what was chosen on
   *  it instead (`PhoneStatus.guard.picked`). Absent when there are none.
   *  Left out of a save, the vault keeps the apps it has for the limit (a
   *  client older than apps knows nothing of them); `[]` clears them. */
  apps?: string[]
  enabled: boolean
  /** Minutes of use a day across all the sites; 0 blocks them. */
  dailyMinutes: number | null
  /** The sites open only in sessions this many minutes long. */
  sessionMinutes: number | null
  /** At most this many sessions a day (needs `sessionMinutes`). */
  sessionsPerDay: number | null
  /** At least this long between sessions (needs `sessionMinutes`). */
  cooldownMinutes: number | null
  /** ISO weekdays, 1 = Monday to 7 = Sunday. Empty: every day. */
  days: number[]
  /** `HH:MM`, local. Both or neither: the limit is in force only between. */
  windowStart: string | null
  windowEnd: string | null
}

export interface ScreenQuery {
  /** First day, `YYYY-MM-DD`, inclusive. */
  from: string
  /** Last day, `YYYY-MM-DD`, inclusive. */
  to: string
  /** IANA zone; empty is the vault's system zone. */
  tz: string
  /** Empty is every device. */
  devices: string[]
  category?: ScreenCategoryId | null
  item?: string | null
}

export interface ScreenItem {
  key: string
  kind: SpanKind
  name: string
  category: ScreenCategoryId | null
  /** `category` is a suggestion, not the person's choice. */
  suggested: boolean
  secs: number
  /** A browser's own time, no site claimed -- "Firefox (other)". */
  browserRest: boolean
  appId: ScreenAppId | null
}

export interface ScreenCategoryTotal {
  category: ScreenCategoryId | null
  secs: number
}

export interface ScreenDayTotal {
  date: string
  secs: number
  categories: ScreenCategoryTotal[]
}

export interface ScreenDeviceTotal {
  device: string
  secs: number
}

export interface ScreenReport {
  from: string
  to: string
  totalSecs: number
  items: ScreenItem[]
  categories: ScreenCategoryTotal[]
  /** Every day of the range, empty ones included. */
  days: ScreenDayTotal[]
  /** 24 numbers: seconds in each wall-clock hour, summed over the range. */
  hours: number[]
  devices: ScreenDeviceTotal[]
  previousTotalSecs: number
}

export interface TimelineRun {
  start: string
  end: string
  key: string
  kind: SpanKind
  name: string
  category: ScreenCategoryId | null
  device: string
  /** Empty when titles are not kept. */
  title: string
}

export interface ScreenTimeline {
  date: string
  runs: TimelineRun[]
}

export interface ScreenAppRow {
  key: string
  kind: SpanKind
  defaultName: string
  label: ScreenApp | null
  suggested: ScreenCategoryId | null
  /** Hosts seen under a site's domain, most used first. */
  hosts: string[]
  /** Seconds in the last 30 days. */
  recentSecs: number
  lastSeen: string | null
}

export interface ScreenDevice {
  device: string
  collectors: string[]
  lastSeen: string
}

export interface IngestReport {
  accepted: number
  rejected: number
  spans: number
}

/** This machine's collector, as the shell reports it (`screentime_status`).
 *  Not a vault record: each machine has its own. */
export interface ScreenTimeStatus {
  /** Is this computer recording its screen time? */
  tracking: boolean
  /** What this machine is called in reports. */
  device: string
  /** How focus is watched here: `gnome`, `kde`, `wlroots`, `x11`,
   *  `windows`, `macos` or `unsupported`. */
  backend: string
  /** A sentence about the backend when something is off, else empty. */
  note: string
  /** GNOME only: the Shell extension that does the watching there. */
  extension: ScreenExtensionStatus | null
  /** Where browser extensions send heartbeats (`http://127.0.0.1:7399`),
   *  when that listener is up. */
  listening: string | null
  /** When this machine's own heartbeats last reached the vault. */
  lastSent: string | null
  /** The last failure sending them, if the latest attempt failed. */
  lastError: string | null
  /** Collectors (browser extensions, the GNOME extension) heard from on
   *  this machine's listener, most recent first. */
  clients: ScreenClient[]
  /** A Mac hides window titles until Screen Recording is allowed. */
  titlesNeedPermission: boolean
}

export interface ScreenExtensionStatus {
  installed: boolean
  enabled: boolean
  /** Heard from in the last two minutes. */
  active: boolean
  /** Installed and enabled but not running: GNOME loads a new extension at
   *  the next login. */
  needsLogin: boolean
}

export interface ScreenClient {
  /** The collector's name as it reports itself: `chrome`, `firefox`,
   *  `gnome`. */
  collector: string
  lastSeen: string
}

/** What a browser extension is set up with, shown once. */
export interface BrowserConnection {
  /** One string to paste into the extension: endpoint, token and device. */
  code: string
  endpoint: string
  device: string
}

/** The folder in the home folder that a browser loads the extension from. */
export interface BrowserExtensionFolder {
  /** The whole path, there or not. */
  path: string
  /** `none`: not there. `taken`: something else is in a folder of that name. */
  state: 'none' | 'current' | 'older' | 'newer' | 'taken'
  /** The version in the folder, as a person reads it ("1.0.0-alpha.13"). */
  version: string | null
  /** The version this app would put there. */
  offered: string
}

/** One observation or run a collector sends (`record_screen_time`). */
export interface Heartbeat {
  kind: SpanKind
  app: string
  name?: string
  host?: string
  title?: string
  start: string
  end?: string | null
}

/** What a collector is told when it connects. */
export interface CollectorConfig {
  idleMinutes: number
  keepTitles: boolean
  limits: SiteLimit[]
  /** Screen time is switched off as an app in this vault, so a computer's
   *  own collector records nothing. Absent while it is on. */
  off?: boolean
}

import type { BlobId } from './ids'

// ---- Files -------------------------------------------------------------------
// Mirrors `jatayu_core::files` and `jatayu_service::domains::files`.
// See `docs/plans/files.md`.

export type FileId = string
export type AlbumId = string

/** Where a file's bytes are: a plain file in the files folder (`path` is
 *  relative to it, `/`-separated), or sealed in the vault. */
export type FileStorage = { kind: 'plain'; path: string } | { kind: 'sealed'; blob: BlobId }

export type StorageKind = 'plain' | 'sealed'

export type FileKind = 'image' | 'video' | 'audio' | 'document' | 'other'

/** Which app put a file in the catalog. `found` is the reconciler: put in the
 *  folder by another program or a sync tool. */
export type FileOrigin =
  | 'files'
  | 'found'
  | 'journal'
  | 'notes'
  | 'assistant'
  | 'mail'
  | 'jobs'
  /** A clinical document's page or a meal's photograph, sealed by Health. */
  | 'health'
  /** Kept by the Feed: episodes, transcripts, articles kept, the daily podcast. */
  | 'feed'
  /** A deck's pictures and sound, sealed and hidden like Health's. */
  | 'practice'

export type FileStatus =
  | { state: 'present' }
  | { state: 'missing'; since: string }
  | { state: 'trashed'; at: string; from: string }

export interface GeoPoint {
  lat: number
  lon: number
  alt?: number
}

/** What a file says about itself (EXIF, a movie header). */
export interface MediaInfo {
  width?: number
  height?: number
  durationMs?: number
  /** An instant (RFC 3339). */
  takenAt?: string
  /** The wall-clock time the camera wrote, as it wrote it. */
  takenLocal?: string
  cameraMake?: string
  cameraModel?: string
  lens?: string
  fNumber?: number
  exposureTime?: string
  iso?: number
  focalLengthMm?: number
  /** EXIF orientation, 1..8. */
  orientation?: number
  gps?: GeoPoint
  codec?: string
  pages?: number
}

export type PropValue =
  | { type: 'text'; value: string }
  | { type: 'number'; value: number }
  | { type: 'bool'; value: boolean }
  | { type: 'date'; value: string }
  | { type: 'list'; value: string[] }

/** One file in the catalog. */
export interface FileEntry {
  id: FileId
  storage: FileStorage
  name: string
  kind: FileKind
  mime: string
  size: number
  /** BLAKE3, hex; empty until read. */
  hash: string
  modifiedAt: string
  addedAt: string
  updatedAt: string
  origin: FileOrigin
  status: FileStatus
  media: MediaInfo
  thumbnail?: BlobId
  caption: string
  tags?: string[]
  /** 1..5. */
  rating?: number
  favourite: boolean
  hidden: boolean
  people?: string[]
  place?: string
  /** The top of the stack this file is under. */
  stack?: FileId
  /** Namespaced keys: `user.*`, `<app>.*`, `index.*`. */
  properties?: Record<string, PropValue>
  /**
   * A sealed file's place in the tree the person sees -- what the copy on a
   * computer is laid out by: `''` is the top. Only on a server holding several
   * people's vaults, where every file is sealed; absent everywhere else.
   */
  folder?: string
}

export interface Album {
  id: AlbumId
  name: string
  description: string
  cover?: FileId
  createdAt: string
  updatedAt: string
}

export interface AlbumView {
  album: Album
  count: number
  cover?: FileEntry
}

export interface FilesSettings {
  /** Absolute; absent until set up. */
  folder?: string
  /** Apps whose new files are sealed rather than written to the folder. */
  encrypted: FileOrigin[]
  /** 0 keeps trashed files until the trash is emptied. */
  trashDays: number
  assistantAccess: boolean
  /** Send a photo's coordinates to OpenStreetMap to name the place. */
  namePlaces: boolean
  /** Read the folder's documents into the search index. On by default. */
  indexDocuments: boolean
  /** Folders (relative to the files folder) whose documents are indexed,
   *  each with everything under it; empty indexes the whole folder. */
  indexFolders: string[]
  /** Folders left out of the index even inside an indexed one. */
  skipFolders: string[]
  /** Transcribe recordings and films in the indexed folders (podcasts,
   *  audiobooks, voice memos, videos) with the transcriber chosen in
   *  Settings → Models. On by default; only while `indexDocuments` is on. */
  transcribeRecordings: boolean
  /** Transcribe music too. Off by default: its tags and lyrics are indexed
   *  either way. */
  transcribeMusic: boolean
  /** Describe pictures in the indexed folders with a model that can see
   *  (Small, else Medium), so they can be found by what is in them. On by
   *  default; only while `indexDocuments` is on. */
  describePictures: boolean
  /** Put books, journal articles, audiobooks, films, TV shows' episodes,
   *  podcasts' episodes and albums found in the folder on the Library's
   *  shelves by themselves. On by default; independent of `indexDocuments`,
   *  and limited to the same folders (`indexFolders`, `skipFolders`). */
  catalogueFiles: boolean
  /** On a server of several people, folders made but still empty: kept in
   *  the sealed settings, since no directory is made for them. Read-only. */
  emptyFolders?: string[]
  /** Whether the person has said if pictures and recordings may be read by a
   *  model by themselves. False only in a new vault, until Files has asked. */
  readingAsked: boolean
}

export type FolderState =
  | { state: 'notSetUp'; suggested: string }
  | { state: 'available'; path: string }
  | { state: 'unavailable'; path: string; reason: string }

export type StatusFilter = 'live' | 'present' | 'missing' | 'trashed' | 'all'

export type FileSort = 'when' | 'added' | 'name' | 'size'

/** A listing: what the store filters on, plus what only the sealed record
 *  answers (`text`, `tag`, `person`, `place`, `unused`). Every field is
 *  optional. */
export interface FileQuery {
  kinds?: FileKind[]
  /** Plain files directly in this folder (`''` is the top). */
  dir?: string | null
  /** Plain files anywhere under this folder. */
  under?: string | null
  album?: AlbumId | null
  ids?: FileId[] | null
  favourite?: boolean
  minRating?: number | null
  origin?: FileOrigin | null
  /** None of these origins. */
  excludeOrigins?: FileOrigin[]
  status?: StatusFilter
  storage?: StorageKind | null
  from?: string | null
  to?: string | null
  includeHidden?: boolean
  stackTopsOnly?: boolean
  /** Only this stack: its top and every file under it. */
  stack?: FileId | null
  sort?: FileSort
  descending?: boolean
  limit?: number | null
  offset?: number
  text?: string | null
  tag?: string | null
  person?: string | null
  place?: string | null
  unused?: boolean
}

export interface FilePage {
  files: FileEntry[]
  total: number
  /** How many files are under each listed file that tops a stack. */
  stackCounts?: Record<FileId, number>
}

export interface FolderInfo {
  name: string
  path: string
  items: number
  modifiedAt?: string | null
}

export interface FolderListing {
  dir: string
  state: FolderState
  folders: FolderInfo[]
  files: FileEntry[]
}

export interface UploadTicket {
  upload: string
  received: number
}

/** How far an upload got, for resuming it after a dropped connection. */
export interface UploadState {
  upload: string
  received: number
  size: number
  name: string
}

/** A change to what the person added. Fields left out are left alone. */
export interface FileUpdate {
  caption?: string | null
  tags?: string[] | null
  addTags?: string[]
  removeTags?: string[]
  /** 1..5; 0 clears it. */
  rating?: number | null
  favourite?: boolean | null
  hidden?: boolean | null
  people?: string[] | null
  addPeople?: string[]
  removePeople?: string[]
  /** `''` clears it. */
  place?: string | null
  /** Set a property, or remove it with null. */
  properties?: Record<string, PropValue | null>
  /** RFC 3339 to correct when it was taken; `''` goes back to the file's own. */
  takenAt?: string | null
}

export type RefKind =
  | 'entry'
  | 'note'
  | 'message'
  | 'healthDocument'
  | 'meal'
  | 'bodyCheckin'
  | 'item'
  | 'story'
  | 'practiceItem'
  | 'customCard'

export interface RefOwner {
  kind: RefKind
  id: string
}

/** "Used in": one record that refers to a file. */
export interface FileUse {
  owner: RefOwner
  title: string
  when?: string
  /** The conversation a message is in. */
  parent?: string
}

export interface KindUsage {
  kind: FileKind
  files: number
  bytes: number
}

export interface FilesUsage {
  files: number
  bytes: number
  byKind: KindUsage[]
  sealedFiles: number
  sealedBytes: number
  trashedFiles: number
  trashedBytes: number
  missingFiles: number
}

export interface Facet {
  name: string
  count: number
}

export interface FilesFacets {
  tags: Facet[]
  people: Facet[]
  places: Facet[]
  years: Facet[]
  cameras: Facet[]
}

export interface ScanReport {
  added: number
  changed: number
  moved: number
  missing: number
  returned: number
  unchanged: number
  unavailable?: boolean
  /** So much vanished at once that nothing was marked missing. */
  heldBack?: boolean
  errors?: string[]
}

/** `files_status`. */
export interface FilesStatus {
  supported: boolean
  state: FolderState
  settings: FilesSettings
  usage: FilesUsage
  scanning: boolean
  lastScan: string | null
  lastReport: ScanReport | null
  /** This caller is the shell on the vault's own machine: it may pick files
   *  by path and open them in another program. */
  local: boolean
  /** The server seals every file and never keeps one plain in a folder (a
   *  server holding several people's vaults): there is no "keep in folder"
   *  choice to offer. Absent from an older server. */
  sealsEverything?: boolean
  /** The journal’s and the notes’ files that are still ordinary files. This
   *  and the three below are absent from an older server. */
  plain?: PlainFiles
  /** How encrypting them is going, or went, since Jatayu was started. */
  sealing?: Sealing | null
  /** Where a picture and a recording would be sent to be read. */
  readers?: Readers
  /** What there is to ask about reading, until `readingAsked` is set. */
  unread?: UnreadMedia
}

/** One origin’s files that are not encrypted: those in the folder, and those
 *  in Recently deleted. */
export interface PlainCount {
  present: number
  trashed: number
}

export interface PlainFiles {
  journal: PlainCount
  notes: PlainCount
}

/** `seal_origin_files` as it goes, or as it ended. */
export interface Sealing {
  running: boolean
  total: number
  done: number
  /** Not in the folder, so there was nothing to encrypt. */
  missing: number
  failed: number
}

/** What reads a picture, or a recording. */
export interface Reader {
  /** The model is on the computer that keeps the vault. */
  local: boolean
  /** The address what is read is sent to; empty when it is not sent. */
  endpoint: string
}

export interface Readers {
  pictures: Reader | null
  recordings: Reader | null
}

export interface UnreadMedia {
  pictures: boolean
  recordings: boolean
}

/** `get_file`. */
export interface FileDetail {
  file: FileEntry
  uses: FileUse[]
  albums: Album[]
}

/** One file as the desktop mirror compares it with its own folder. */
export interface MirrorRow {
  id: string
  /** The mirror path, `/`-separated and relative. */
  path: string
  size: number
  /** BLAKE3 of the contents, lowercase hex; empty when never read. */
  hash: string
  sealed: boolean
  /** A plain file the server's folder has lost: never acted on from either side. */
  missing: boolean
}

/** One page of the mirror index (`list_file_index`), ordered by id. */
export interface MirrorPage {
  rows: MirrorRow[]
  /** The id to pass as `after` for the next page; `null` on the last. */
  next?: string | null
  /** Whether sealed files are in the index: true only on a shared server. */
  includeSealed: boolean
}

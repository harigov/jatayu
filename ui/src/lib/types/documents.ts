import type { FileId } from './files'

// ── Documents -- docs/plans/reading.md, docs/plans/extraction.md ───────
// A PDF, an EPUB, Markdown, text, a web page, an office file, a recording's
// transcript or a picture's description, in the files catalog, read into
// blocks. A block's index is the address of a place in a document:
// the reader marks every block it draws with it, the assistant reads by it,
// a search hit points at it. See `jatayu-core/src/documents.rs`.

export const DOC_FORMATS = [
  'pdf',
  'epub',
  'markdown',
  'text',
  'html',
  'docx',
  'pptx',
  'xlsx',
  'odt',
  'odp',
  'ods',
  'csv',
  'rtf',
  'audio',
  'video',
  'image',
] as const
export type DocFormat = (typeof DOC_FORMATS)[number]

/** How a format's words are got: parsed, listened to (a transcript), or
 *  looked at (a picture's description). Rust's `documents::Reading`; named
 *  apart here, where `Reading` is a tracker's recorded value. */
export type ReadingMode = 'parse' | 'listen' | 'look'

/** What a recording, a film or a picture is. */
export type ContentKind = 'music' | 'podcast' | 'audiobook' | 'recording' | 'video' | 'picture'

/** About a recording, a film or a picture. The file's tags are somebody
 *  else's words. */
export interface MediaFacts {
  kind: ContentKind
  durationMs?: number | null
  album?: string
  track?: number | null
  genre?: string
  /** How the words were got: "Transcribed by Parakeet V3". */
  source?: string
  /** False while a transcription is saved partway, or stopped early. */
  complete: boolean
  /** How far a transcription has listened, in ms. */
  doneMs: number
  /** What a picture is, in one word: "photo", "screenshot", "receipt"… */
  picture?: string
  people?: number | null
}

export const DOC_BLOCK_KINDS = [
  'heading',
  'paragraph',
  'quote',
  'listItem',
  'code',
  'image',
  'rule',
] as const
export type DocBlockKind = (typeof DOC_BLOCK_KINDS)[number]

/** One entry of a document's table of contents. Its title is the
 *  document's own words. */
export interface DocSection {
  title: string
  /** 1 for a top-level entry. */
  level: number
  page: number
  /** The block it starts at. */
  block: number
  /** The section it is inside, by index; absent at the top level. */
  parent?: number | null
  /** Where a recording's chapter begins, in ms. */
  atMs?: number | null
}

/** One file of an EPUB's reading order, or the whole of a Markdown, text or
 *  HTML document: what the reader loads at a time. A PDF has none. */
export interface DocChapter {
  firstBlock: number
  blocks: number
  href?: string
}

/** What a document says about itself. Somebody else's words, every one. */
export interface DocMeta {
  title: string
  authors: string[]
  language: string
  publisher: string
  published: string
  /** With their scheme: `isbn:9780141439518`, `doi:10.1038/nature12373`. */
  identifiers: string[]
  description: string
  subjects: string[]
  /** An EPUB's cover, as a path inside the file. */
  cover: string
}

/** Where somebody left off, kept in the file's properties. */
export interface ReaderPlace {
  page: number
  block?: number | null
}

/** What the reader opens on: everything about a document but its blocks. */
export interface DocOutline {
  file: FileId
  format: DocFormat
  pages: number
  meta: DocMeta
  sections: DocSection[]
  chapters: DocChapter[]
  /** How many blocks it has. */
  blocks: number
  words: number
  warnings: string[]
  position?: ReaderPlace | null
  /** Whether it is in the search index now. */
  indexed: boolean
  /** About a recording, a film or a picture. */
  media?: MediaFacts | null
}

/** One block as the reader draws it. */
export interface DocBlockView {
  index: number
  kind: DocBlockKind
  /** A heading's level; absent for anything else. */
  level?: number
  page: number
  /** HTML the service wrote itself from a fixed set of inline elements,
   *  with the file's own text escaped -- safe to put in the page as it is. */
  html: string
  /** A picture as a `data:` address; absent for anything else. */
  src?: string
  /** Where in a recording the block begins, in ms: shown as a time to play
   *  from. */
  atMs?: number | null
}

/** One chapter's blocks. */
export interface DocChapterView {
  file: FileId
  chapter: number
  firstBlock: number
  blocks: DocBlockView[]
}

/** One place a search found in one document. */
export interface DocHit {
  block: number
  page: number
  section?: number | null
  snippet: string
  score: number
  /** Where in a recording it was said, in ms. */
  atMs?: number | null
}

/** One passage the index found, in any document. */
export interface DocSearchHit {
  file: FileId
  block: number
  page: number
  /** The innermost section, as the document names it. */
  section: string
  snippet: string
  score: number
  /** Where in a recording it was said, in ms. */
  atMs?: number | null
}

export interface DocSearchPage {
  hits: DocSearchHit[]
  total: number
  /** Indexing is still under way, so more may match later. */
  indexing: boolean
  /** The offset to ask for the next page from -- not `offset + hits.length`,
   *  since hits for files no longer indexed are left out after the index
   *  answers. */
  nextOffset: number
}

export interface DocFailure {
  file: FileId
  reason: string
}

/** How the documents' search index stands. */
export interface DocIndexStatus {
  enabled: boolean
  indexed: number
  pending: number
  failed: DocFailure[]
  running: boolean
  lastPass?: string | null
  /** Recordings, films and pictures. */
  media: MediaIndexStatus
}

/** How transcribing recordings and describing pictures stand. */
export interface MediaIndexStatus {
  transcribed: number
  described: number
  waitingRecordings: number
  /** How long the waiting recordings are together, in ms. */
  waitingMs: number
  waitingPictures: number
  failed: number
  working: MediaWork[]
  /** Why recordings are not being transcribed now, when they cannot be. */
  listenBlocked?: string | null
  /** Why pictures are not being described now, when they cannot be. */
  lookBlocked?: string | null
}

/** One recording, film or picture being read now. */
export interface MediaWork {
  file?: FileId | null
  name: string
  reading: ReadingMode
  doneMs: number
  totalMs: number
}

/** Where one file's words stand, for its inspector. */
export type ContentsState = 'unsupported' | 'ready' | 'notYet' | 'waiting' | 'working' | 'failed'

/** What `file_contents` and `extract_file` answer. */
export interface FileContents {
  file: FileId
  format?: DocFormat | null
  state: ContentsState
  /** Why it is off, refused or failed. */
  reason?: string
  media?: MediaFacts | null
  /** The first words of its text (a description, a transcript's start).
   *  Somebody else's words. */
  excerpt?: string
  /** The words a picture shows. */
  textInPicture?: string
  /** A recording's chapters or a document's top sections. */
  sections: DocSection[]
  words: number
  doneMs: number
  totalMs: number
  indexed: boolean
}

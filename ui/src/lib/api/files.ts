import type {
  Album,
  AlbumId,
  FileEntry,
  FileId,
  FileOrigin,
  FileQuery,
  FileUpdate,
  FilesSettings,
  KindId,
} from '../types'
import { call, invoke } from './transport'
import { uploadChunk } from './media'

export const filesApi = {
  // ── Files ──────────────────────────────────────────────────────────
  //
  // The files catalog and the files folder -- see `docs/plans/files.md`.
  // Available when `status.capabilities.files` is true. Named as the
  // commands are, bar the shell's own at the end.

  // ── Documents ──────────────────────────────────────────────────────
  //
  // A PDF, an EPUB, Markdown, text or a web page in the files catalog, read
  // into blocks -- see `docs/plans/reading.md`. Scope Files.

  /** What the reader opens on: format, pages, contents, where they left off. */
  documentOutline: (id: FileId) => call('documentOutline', { id }),
  /** One chapter's blocks, pictures as `data:` addresses. */
  documentChapter: (id: FileId, chapter: number) => call('documentChapter', { id, chapter }),
  /** Search one document. */
  searchDocument: (id: FileId, query: string, limit?: number) =>
    call('searchDocument', { id, query, limit }),
  /** Search every indexed document. */
  searchDocuments: (query: string, limit?: number, offset?: number) =>
    call('searchDocuments', { query, limit, offset }),
  /** Remember where they are, so it opens there next time. */
  saveReaderPosition: (id: FileId, page: number, block?: number | null) =>
    call('saveReaderPosition', { id, page, block: block ?? undefined }),
  documentsStatus: () => call('documentsStatus', {}),
  /** Empty the index and read every document into it again. */
  reindexDocuments: () => call('reindexDocuments', {}),
  /** Where one file's words stand (transcript, description, text). */
  fileContents: (id: FileId) => call('fileContents', { id }),
  /** "Read now": transcribe, describe or parse this file first. */
  extractFile: (id: FileId) => call('extractFile', { id }),
  /** Put a document on a shelf, filled from what the file says about itself. */
  createItemFromFile: (file: FileId, kindId?: KindId) =>
    call('createItemFromFile', { file, kindId }),

  filesStatus: () => call('filesStatus', {}),
  saveFilesSettings: (settings: FilesSettings) => call('saveFilesSettings', { settings }),
  /** Set the folder up at `path` (absolute), or at the default when absent. */
  setUpFilesFolder: (path?: string) => call('setUpFilesFolder', { path }),
  listFiles: (query: FileQuery) => call('listFiles', { query }),
  /** One folder: subfolders from the disk, files from the catalog. */
  listFolder: (dir: string) => call('listFolder', { dir }),
  getFile: (id: FileId) => call('getFile', { id }),
  filesFacets: () => call('filesFacets', {}),
  beginUpload: (
    name: string,
    size: number,
    opts: { dir?: string; origin?: FileOrigin; encrypted?: boolean } = {},
  ) => call('beginUpload', { name, size, ...opts }),
  /**
   * One chunk of an upload, as raw bytes. Answers the bytes received so far.
   * Not a service command (its body is bytes, as `put_blob`'s is): the shell
   * has `upload_chunk`, reading the upload and the offset from headers; web
   * access posts to `/v1/files/upload/{upload}?offset=`.
   */
  uploadChunk: (upload: string, offset: number, bytes: Uint8Array) =>
    uploadChunk(upload, offset, bytes),
  finishUpload: (upload: string) => call('finishUpload', { upload }),
  cancelUpload: (upload: string) => call('cancelUpload', { upload }),
  createFolder: (dir: string, name: string) => call('createFolder', { dir, name }),
  renameFile: (id: FileId, name: string) => call('renameFile', { id, name }),
  moveFiles: (ids: FileId[], dir: string) => call('moveFiles', { ids, dir }),
  renameFolder: (path: string, name: string) => call('renameFolder', { path, name }),
  moveFolder: (path: string, into: string) => call('moveFolder', { path, into }),
  updateFiles: (ids: FileId[], update: FileUpdate) => call('updateFiles', { ids, update }),
  stackFiles: (top: FileId, others: FileId[]) => call('stackFiles', { top, others }),
  unstackFiles: (ids: FileId[]) => call('unstackFiles', { ids }),
  trashFiles: (ids: FileId[]) => call('trashFiles', { ids }),
  /** Answers how many files went to the trash. */
  trashFolder: (path: string) => call('trashFolder', { path }),
  restoreFiles: (ids: FileId[]) => call('restoreFiles', { ids }),
  deleteFilesForever: (ids: FileId[]) => call('deleteFilesForever', { ids }),
  emptyFilesTrash: () => call('emptyFilesTrash', {}),
  forgetMissingFiles: (ids: FileId[]) => call('forgetMissingFiles', { ids }),
  setFileEncrypted: (id: FileId, encrypted: boolean) => call('setFileEncrypted', { id, encrypted }),
  /** A film's poster frame, drawn here: a JPEG or PNG, base64. */
  setFileThumbnail: (id: FileId, image: string) => call('setFileThumbnail', { id, image }),
  rescanFiles: () => call('rescanFiles', {}),
  listAlbums: () => call('listAlbums', {}),
  saveAlbum: (album: Album) => call('saveAlbum', { album }),
  deleteAlbum: (id: AlbumId) => call('deleteAlbum', { id }),
  addToAlbum: (id: AlbumId, files: FileId[]) => call('addToAlbum', { id, files }),
  removeFromAlbum: (id: AlbumId, files: FileId[]) => call('removeFromAlbum', { id, files }),
  saveMailPartToFiles: (messageId: string, part: string, dir?: string) =>
    call('saveMailPartToFiles', { messageId, part, dir }),
  restoreFileFromBackup: (id: FileId) => call('restoreFileFromBackup', { id }),

  // This machine's half: pickers, a drop's paths, opening a file in another
  // program. By name, not through `call`: they are the shell's own, and only
  // a window on the vault's machine (`FilesStatus.local`) can use them.
  /**
   * Import files from paths on this computer, a drop's. The shell reads them
   * and, on a vault held by a server, uploads them; the vault never reads a
   * path of its own for a caller that is not its host.
   */
  importPaths: (
    paths: string[],
    opts: { dir?: string; origin?: FileOrigin; encrypted?: boolean } = {},
  ) => invoke<FileEntry[]>('import_paths', { paths, ...opts }),
  /** Ask the system file picker for files and import them; `[]` if cancelled. */
  pickAndImportFiles: (opts: { dir?: string; origin?: FileOrigin; encrypted?: boolean } = {}) =>
    invoke<FileEntry[]>('pick_and_import_files', opts),
  /** Ask the system folder picker for a folder; null if cancelled. */
  pickFilesFolder: () => invoke<string | null>('pick_files_folder'),
  /** Open a file in the program the system uses for it. */
  openFileExternally: (id: FileId) => invoke<void>('open_file_externally', { id }),
  /** Show a plain file in the system file manager. */
  revealFile: (id: FileId) => invoke<void>('reveal_file', { id }),
  /** Ask where to save copies of these files, and save them; how many were saved. */
  exportFiles: (ids: FileId[]) => invoke<number>('export_files', { ids }),
}

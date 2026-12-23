import { call, invoke } from './transport'
import type { ImportMode, PickedFile } from '../types'

export const transferApi = {
  // ── Taking your data out, and putting it back ────────────────────────
  //
  // Nine calls rather than two because an archive does not fit in a reply:
  // both directions are a handle and a series of chunks, exactly as an
  // attachment is. `lib/settings/transfer.svelte.ts` owns both loops; nothing else in
  // the interface should be calling these by hand.

  /** What this vault can hand over, and how much of it there is. */
  exportableParts: () => call('listParts', {}),

  /** Build the archive. The bytes stay on the vault's machine until read. */
  startExport: (parts: string[], media: boolean) => call('startExport', { parts, media }),
  readExport: (handle: string, offset: number) => call('readExport', { handle, offset }),
  /** For a download that was abandoned; a finished one drops itself. */
  endExport: (handle: string) => call('endExport', { handle }),

  startImport: (name: string, bytes: number) => call('startImport', { name, bytes }),
  writeImport: (handle: string, offset: number, data: string) =>
    call('writeImport', { handle, offset, data }),
  /** What is in it, changing nothing. The dry run the dialog shows. */
  readImport: (handle: string) => call('readImport', { handle }),
  runImport: (handle: string, parts: string[], mode: ImportMode) =>
    call('runImport', { handle, parts, mode }),
  endImport: (handle: string) => call('endImport', { handle }),

  /**
   * Ask the shell to save an already-built export where the user picks.
   *
   * Desktop only, and the reason it exists is that the bytes then never come
   * through here at all: the shell pulls the chunks from the session straight
   * into the file. A browser attached to a paired vault assembles them itself
   * instead -- see `transfer.svelte.ts`. Answers false when the dialog was
   * dismissed, which is not an error.
   */
  saveExport: (handle: string, name: string) => invoke<boolean>('save_export', { handle, name }),

  /**
   * Ask the shell where to put one part of a message, and write it there. The
   * bytes never come through here. Answers false when the dialog was dismissed,
   * which is not an error.
   */
  saveMailPart: (messageId: string, identifier: string, name: string) =>
    invoke<boolean>('save_mail_part', { messageId, identifier, name }),

  /**
   * Ask the shell for a file to import, and hand it to the vault.
   *
   * Nothing has been read into the vault when this returns: what comes back
   * is the handle to inspect and then, separately, to import with. `null`
   * means the picker was dismissed.
   */
  openImport: () => invoke<PickedFile | null>('open_import'),
}

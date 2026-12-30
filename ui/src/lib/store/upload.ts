// Sending a file to the vault in pieces, for something that reads the whole
// of it there: an archive of somebody's data, a deck of cards. The vault holds
// what arrives in memory and nowhere else, for half an hour or until it locks
// (`jatayu_service::transfers`), and knows it by a handle.

import { api } from '../api'

/** Send `file`. Answers the handle it is known by, which is the caller's to
 *  drop with `dropUpload`; one that was not sent whole is dropped here. */
export async function sendFile(
  file: File,
  progress?: (done: number, total: number) => void,
): Promise<string> {
  const { handle, chunk } = await api.startImport(file.name, file.size)
  try {
    // Read a piece at a time: a phone runs out of memory holding an archive.
    for (let offset = 0; offset < file.size; offset += chunk) {
      const slice = new Uint8Array(await file.slice(offset, offset + chunk).arrayBuffer())
      await api.writeImport(handle, offset, encode(slice))
      progress?.(offset + slice.length, file.size)
    }
    return handle
  } catch (e) {
    dropUpload(handle)
    throw e
  }
}

/** Tell the vault to drop what was sent. Nothing waits for it, and a failure
 *  means it had already gone. The vault holds only a few at once, so one that
 *  is forgotten about is a page that refuses the next four files. */
export function dropUpload(handle: string | null): void {
  if (handle) void api.endImport(handle).catch(() => {})
}

/**
 * Bytes as base64, a block at a time: spreading a four-megabyte array into
 * arguments overflows the call stack, which is a crash rather than a slowdown.
 */
export function encode(bytes: Uint8Array): string {
  let binary = ''
  const BLOCK = 0x8000
  for (let i = 0; i < bytes.length; i += BLOCK) {
    binary += String.fromCharCode(...bytes.subarray(i, i + BLOCK))
  }
  return btoa(binary)
}

// Opening what a `files:` link names: a chip in a reply, and where a card in
// Practice was kept from. One place, so that both do the same thing with a
// recording, a document and a file that has gone.

import { isReadable } from './documents'
import { lookupFiles } from './file-lookup'
import { notify } from '../ui/notify.svelte'
import { player } from '../player/player.svelte'
import { reader, type ReaderPlaceRequest } from '../reader/reader.svelte'
import { handle } from '../state.svelte'
import type { FileEntry, FileId } from '../types'

/**
 * The file is looked up afresh: what is wanted is the file as it is now, and
 * it may have been trashed since it was named. A recording with a time plays
 * from there, a document opens in the reader at the place named, and anything
 * else is handed to `view`, since the viewer belongs to whoever draws it.
 */
export async function openFileLink(
  id: FileId,
  place: ReaderPlaceRequest,
  atMs: number | null,
  view: (file: FileEntry) => void,
): Promise<void> {
  try {
    const [file] = await lookupFiles([id], { fresh: true })
    if (!file) notify.warn('That file is no longer in Files.')
    // A time in a recording (`#t=`) plays it from there; the player says
    // so itself when the file is not one it can play.
    else if (atMs !== null && (await player.playFileAt(file, atMs))) return
    else if (isReadable(file)) await reader.openFile(id, place)
    else view(file)
  } catch (e) {
    await handle(e)
  }
}

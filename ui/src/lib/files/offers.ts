// The sentences of two offers about the files folder: encrypting what the
// journal and the notes left there as ordinary files, and reading what is in
// pictures and recordings. Settings → Files, the journal, the notes and Files
// draw them.

import { providerLabel } from '../accounts/accounts'
import { GOOGLE_API_URL, OPENAI_BASE_URL } from '../models/vendors'
import type { Reader, Readers, Sealing, UnreadMedia } from '../types'

/** What encrypting a file that is in the folder does, said before it starts. */
export const LEAVES_FOLDER =
  'They leave your Files folder, so other programs and sync tools no longer see them. ' +
  'Backups and copies made before still have them.'

/** How much of the journal or the notes is still ordinary files. */
export function stillPlain(count: number, where: 'journal' | 'notes'): string {
  return count === 1
    ? `1 photo or file in your ${where} is still an ordinary file in your folder.`
    : `${count.toLocaleString()} photos and files in your ${where} are still ordinary files in your folder.`
}

/** What is in Recently deleted and not encrypted, and how long it stays. */
export function trashedPlain(count: number, trashDays: number): string {
  const are =
    count === 1
      ? '1 file that isn’t encrypted is'
      : `${count.toLocaleString()} files that aren’t encrypted are`
  const until =
    trashDays > 0
      ? `deleted for good within ${trashDays === 1 ? '1 day' : `${trashDays} days`}`
      : 'kept until you empty it'
  return `${are} in Recently deleted, ${until}.`
}

/** How encrypting is going, or how it ended. Null when there is nothing to
 *  say. */
export function sealingLine(s: Sealing | null | undefined): string | null {
  if (!s) return null
  if (s.running) {
    return `Encrypting: ${s.done.toLocaleString()} of ${s.total.toLocaleString()} done…`
  }
  if (s.done + s.missing + s.failed === 0) return null
  return [
    `${s.done.toLocaleString()} encrypted.`,
    s.missing > 0 ? `${s.missing.toLocaleString()} not found in your Files folder.` : '',
    s.failed > 0 ? `${s.failed.toLocaleString()} couldn’t be encrypted.` : '',
  ]
    .filter(Boolean)
    .join(' ')
}

/** What a model that is sent nothing runs on, in a sentence. `onDevice` is a
 *  phone's app holding its own vault; `local` a window on the vault's own
 *  computer. */
export function whereHere(onDevice: boolean, local: boolean): string {
  if (onDevice) return 'this device'
  return local ? 'this computer' : 'the computer that keeps your vault'
}

/** Where what is read goes, in a sentence: the provider's name, or `here` for
 *  a model that is sent nothing. */
export function readerName(reader: Reader, here: string): string {
  if (reader.local) return here
  if (reader.endpoint === OPENAI_BASE_URL) return 'OpenAI'
  if (reader.endpoint === GOOGLE_API_URL) return 'Google'
  return providerLabel(reader.endpoint)
}

/** The question Files asks once about reading: which switches it would turn
 *  on, and who would read. Null when there is nothing to ask: nothing in the
 *  folder that something set up could read. */
export function readingOffer(
  readers: Readers | undefined,
  unread: UnreadMedia | undefined,
  here: string,
): { pictures: boolean; recordings: boolean; body: string } | null {
  if (!readers || !unread) return null
  const { pictures, recordings } = readers
  if (!((unread.pictures && pictures) || (unread.recordings && recordings))) return null
  const seeing = pictures ? readerName(pictures, here) : null
  const hearing = recordings ? readerName(recordings, here) : null
  const who =
    seeing && hearing && seeing !== hearing
      ? `${seeing} would read each picture in your Files folder and ${hearing} each recording, once.`
      : `${seeing ?? hearing} would read each one in your Files folder, once.`
  return {
    pictures: pictures !== null,
    recordings: recordings !== null,
    body: `${who.charAt(0).toUpperCase()}${who.slice(1)} Encrypted files are never sent by themselves.`,
  }
}

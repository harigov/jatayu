// How a page gives a file to the device it is on. A browser downloads it, the
// desktop app asks where to save it and a phone puts it up in the share sheet.
// A shell's webview has nowhere to put a download of its own, so there the
// shell is asked instead.

import { api, mediaUrl, mobileShell } from '../api'
import { inShell } from '../platform'

/** A phone hands a file to another app rather than saving it. */
export const sharesFiles: boolean = mobileShell

/** What a press that gives a file out is called: a copy of the person's own
 *  things, or one part of something on screen. */
export const giveWord: 'Share' | 'Export' = sharesFiles ? 'Share' : 'Export'
export const saveWord: 'Share' | 'Save' = sharesFiles ? 'Share' : 'Save'

/** Have the webview download an address. Only where it can: a browser. */
export function downloadHref(name: string, href: string): void {
  const link = document.createElement('a')
  link.href = href
  link.download = name
  link.click()
}

/** The same for bytes the page holds. */
export function downloadData(name: string, data: BlobPart, type: string): void {
  const url = URL.createObjectURL(new Blob([data], { type }))
  downloadHref(name, url)
  // Not at once: revoking in the same tick can cancel the download.
  setTimeout(() => URL.revokeObjectURL(url), 60_000)
}

/** Give out text the page made. True when it was saved somewhere worth saying
 *  so: not when the dialog was dismissed, nor on a phone, where the share
 *  sheet speaks for itself. */
export async function giveText(name: string, text: string, type: string): Promise<boolean> {
  if (inShell) return api.saveText(name, text)
  downloadData(name, text, type)
  return true
}

/** The same for a blob: an attachment of an entry, a note or a record. */
export async function giveBlob(blob: string, name: string): Promise<boolean> {
  if (inShell) return api.saveBlob(blob, name)
  downloadHref(name, mediaUrl(blob))
  return true
}

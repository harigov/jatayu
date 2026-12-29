// How a window of one app names a record of another app's to whoever opens it:
// the `open` of `showInMain`. Rules only; `handed-over.ts` sends it.
//
// `item` is what `openRecord` takes. The kinds the shell and the panel's cards
// already use (`task`, `thread`, `note`, `event`, `entry`) keep their names;
// anything else is named by its app, with the whole item as the id.

import type { OpenItem } from '../api/transport'
import { APP_ORDER, type Section } from '../apps'

const NAMED: Readonly<Record<string, Section>> = {
  thread: 'mail',
  note: 'notes',
  event: 'calendar',
  entry: 'journal',
}

export function handover(section: Section, item: string): OpenItem {
  const colon = item.indexOf(':')
  // A task is named by its id alone, and everything else in Tasks has a colon.
  if (colon < 0) {
    if (section === 'todo') return { kind: 'task', id: item }
  } else {
    const kind = item.slice(0, colon)
    const id = item.slice(colon + 1)
    if (id && NAMED[kind] === section) return { kind, id }
  }
  return { kind: section, id: item }
}

/** What `openRecord` is to be given for `open`, or null for a kind it does not
 *  know. An app named with no item is the app alone. */
export function handedRecord(
  open: OpenItem | null | undefined,
): { section: Section; item: string | null } | null {
  if (!open) return null
  const { kind, id } = open
  if (kind === 'task') return { section: 'todo', item: id }
  if (Object.hasOwn(NAMED, kind)) return { section: NAMED[kind]!, item: `${kind}:${id}` }
  const section = APP_ORDER.find((s) => s === kind)
  return section ? { section, item: id || null } : null
}

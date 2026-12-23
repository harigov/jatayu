// Taking a notification off the phone's list once the page has dealt with
// what it was about, as the web app closes its own (`calls.svelte.ts`).
// Apart from the stores so any of them can say it without importing the
// others. Only the phone app has such a list; elsewhere this does nothing.

import { api, mobileShell } from '../api'

/** Clear the notifications with these keys, and never fail the caller: a
 *  notification left in the list is a nuisance, not a lost write. */
export function clearOnPhone(keys: readonly string[]): void {
  if (!mobileShell || keys.length === 0) return
  void api.clearNotifications([...keys]).catch(() => {})
}

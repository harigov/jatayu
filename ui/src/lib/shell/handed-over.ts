// The half of a link that a window of one app cannot follow itself.
//
// `app.goTo` answers false there for any other app, and only brings that app
// forward: what was to be opened in it is lost. So whatever follows a link
// asks this first.

import { api } from '../api'
import type { Section } from '../apps'
import { app } from '../state.svelte'
import { pinned } from './appwindow'
import { handover } from './handover'

/**
 * In a window of another app, send `item` to be opened where `section` is
 * shown, and answer true: the caller is done. False in the main window, in the
 * app's own window, and where `goTo` would refuse for a reason of its own.
 */
export function handedOver(section: Section, item: string): boolean {
  if (!pinned || section === pinned) return false
  if (app.screen !== 'main' || !app.canShow(section)) return false
  void api.showInMain({ section, open: handover(section, item) }).catch(() => {})
  return true
}

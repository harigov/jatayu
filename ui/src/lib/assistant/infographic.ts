// Helpers for `draw_infographic`: an interactive page the assistant wrote,
// drawn live inside a conversation, with a picture of it kept beside it for
// the places a page cannot go.

import type { FileId } from '../types'
import { inShell, schemeOrigin } from '../platform'
import { mediaBase } from '../web'

/** The tool's name, as it appears on a call card. */
export const INFOGRAPHIC_TOOL = 'draw_infographic'

/** The part of a call card this module reads; `ToolCard` satisfies it. */
export interface InfographicCard {
  name: string
  state: string
  files: FileId[]
}

/** The path of a page under the files route, with its cache-busting version. */
export function pagePath(id: string, version = ''): string {
  const v = version ? `?v=${encodeURIComponent(version)}` : ''
  return `page/${id}${v}`
}

/**
 * URL of an infographic's page: `jatayu://files/page/{id}` in the desktop and
 * phone shells, `/v1/files/page/{id}` over web access -- the same two forms
 * `fileUrl` gives a file, for the route that serves an HTML file under a
 * sandboxing policy instead of as the app's own. Empty in the browser-only
 * development mock, which has no pages to serve; the frame then shows the
 * still.
 */
export function pageUrl(id: string, version = ''): string {
  if (inShell) return `${schemeOrigin('files')}/${pagePath(id, version)}`
  if (import.meta.env.DEV) return ''
  return `${mediaBase()}/v1/files/${pagePath(id, version)}`
}

/**
 * A finished `draw_infographic` card's two files -- its picture first, its
 * page second -- or null for any other card, or one that did not finish with
 * both.
 */
export function infographicOf(card: InfographicCard): { still: FileId; page: FileId } | null {
  const [still, page] = card.files
  if (card.name !== INFOGRAPHIC_TOOL || card.state !== 'done' || !still || !page) return null
  return { still, page }
}

/** Clamp a height an infographic reports to what the frame will take. */
export function frameHeight(reported: unknown): number | null {
  if (typeof reported !== 'number' || !Number.isFinite(reported)) return null
  return Math.min(1600, Math.max(120, Math.round(reported)))
}

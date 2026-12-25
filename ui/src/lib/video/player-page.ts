// Where a video plays: a page of the website's, framed.

import { SITE } from '../help/videos'
import { formatDuration } from '../player/podcast'
import type { LinkVideo } from '../types'
import { YOUTUBE_ID } from './youtube'

/**
 * The page a video plays in, which frames YouTube's player. YouTube refuses
 * to play on a page that will not say where it is, and the app's windows on
 * Linux, a Mac and an iPhone cannot. The windows' policies (`tauri.conf.json`,
 * `jatayu-server/src/web/routes.rs`) let this page be framed and no other.
 */
export const PLAYER = `${SITE}watch/`

/** What the player page is told to pause it. */
export const PAUSE = 'jatayu-pause'

/**
 * Where `video` plays, or null when this version cannot play it -- a player
 * added since, an id that is not one -- and it is a link instead.
 *
 * The video is named after the `#`, which is never sent to the website.
 */
export function playerUrl(video: LinkVideo | null | undefined): string | null {
  if (video?.provider !== 'youtube' || !YOUTUBE_ID.test(video.id)) return null
  const start = Math.floor(video.start ?? 0)
  return `${PLAYER}#youtube=${video.id}${start > 0 ? `&start=${start}` : ''}`
}

/** `1:04`, `1:02:03`; empty when nobody said how long it is. */
export function lengthOf(video: LinkVideo | null | undefined): string {
  return video?.seconds ? formatDuration(video.seconds * 1000) : ''
}

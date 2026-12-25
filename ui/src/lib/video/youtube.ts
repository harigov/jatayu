// A video, from its address: the same rules as `video_at` in
// `jatayu-core/src/websearch/videos.rs`, written once in each language and
// held to one table by a test on both sides
// (`jatayu-core/tests/fixtures/video-addresses.json`).

/** A video, and where in it to start. */
export interface VideoAt {
  id: string
  /** Seconds in, when the address names a moment. */
  start: number | null
}

/** Eleven letters, digits, `-` and `_`: about to be part of an address. */
export const YOUTUBE_ID = /^[\w-]{11}$/

const HOSTS = new Set([
  'youtube.com',
  'www.youtube.com',
  'm.youtube.com',
  'music.youtube.com',
  'youtube-nocookie.com',
  'www.youtube-nocookie.com',
])

/** The video `address` opens, if it opens one: every shape YouTube hands out,
 *  and no other site however its address is dressed. */
export function videoAt(address: string): VideoAt | null {
  // Before the parsing: this is asked of every link in a document.
  if (!/youtu/i.test(address)) return null
  let url: URL
  try {
    url = new URL(address.trim())
  } catch {
    return null
  }
  if (url.protocol !== 'https:' && url.protocol !== 'http:') return null
  const path = url.pathname.split('/').filter(Boolean)
  let id: string | null | undefined
  if (url.hostname === 'youtu.be') id = path[0]
  else if (!HOSTS.has(url.hostname)) return null
  else if (path[0] === 'watch') id = url.searchParams.get('v')
  else if (/^(shorts|embed|live|v)$/.test(path[0] ?? '')) id = path[1]
  if (!id || !YOUTUBE_ID.test(id)) return null
  const moment =
    url.searchParams.get('t') ?? url.searchParams.get('start') ?? /^#t=(.*)$/.exec(url.hash)?.[1]
  return { id, start: moment ? secondsIn(moment) : null }
}

/** A moment as an address writes it: "90", "90s", "1m30s", "1h2m3s". */
function secondsIn(text: string): number | null {
  const parts = /^(?:(\d+)|(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?)$/i.exec(text.trim())
  if (!parts) return null
  const [alone, h, m, s] = [1, 2, 3, 4].map((n) => Number(parts[n] ?? 0))
  const seconds = alone! + h! * 3600 + m! * 60 + s!
  return seconds > 0 && seconds <= 0xffffffff ? seconds : null
}

/** The page a video is watched on. */
export function watchUrl({ id, start }: VideoAt): string {
  return `https://www.youtube.com/watch?v=${id}${start ? `&t=${start}s` : ''}`
}

/** The most players put under one text. More than this is a list of links. */
export const MAX_VIDEOS = 4

/** The videos a plain text links to, in its order and each once. */
export function videosIn(text: string | null | undefined): VideoAt[] {
  if (!text || !/youtu/i.test(text)) return []
  const found = new Map<string, VideoAt>()
  for (const [address] of text.matchAll(/https?:\/\/[^\s<>"'`\]]+/gi)) {
    // What closes a sentence is not part of the address before it.
    const at = videoAt(address.replace(/[.,;:!?)]+$/, ''))
    if (at && !found.has(at.id)) found.set(at.id, at)
    if (found.size === MAX_VIDEOS) break
  }
  return [...found.values()]
}

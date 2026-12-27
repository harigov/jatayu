// Addresses for the bytes: pictures, files, what is playing, and the upload
// of a file a piece at a time.

import {
  MOCK,
  WEB,
  invoke,
  mockFileUrl,
  mockMediaUrl,
  mockPlayUrl,
  mockUploadChunk,
} from './transport'
import { mediaBase as webMediaBase, webUploadChunk } from '../web'
import { schemeOrigin } from '../platform'
import { VaultError, type ListenSource } from '../types'

/**
 * The scaled copies a picture's blob address offers (`mediaUrl`'s `w`),
 * smallest first, and the stored picture as the largest -- an `<img
 * srcset>`. Each is described by its longer side, and `sizes` by the longer
 * side as drawn, so the webview takes the smallest copy that fills the frame
 * at the screen's density.
 */
export function scaledSet(blob: string): string {
  return [
    `${mediaUrl(blob, 96)} 96w`,
    `${mediaUrl(blob, 200)} 200w`,
    `${mediaUrl(blob, 400)} 400w`,
    `${mediaUrl(blob)} 800w`,
  ].join(', ')
}

/**
 * URL for an attachment.
 *
 * Media is served by a custom protocol handler in the Rust shell rather than
 * as a data: URL, so a 400 MB video streams and seeks instead of being
 * base64-encoded into the document.
 */
export function mediaUrl(blob: string, w?: number): string {
  if (MOCK) return mockMediaUrl(blob)
  // `w`: a picture scaled down to that width tier for a small slot (a cover
  // in a grid, an icon in a list); anything that is not a picture, or a
  // width the server does not offer, comes back as the original.
  const scaled = w ? `?w=${w}` : ''
  if (WEB) return `${webMediaBase()}/v1/blob/${blob}${scaled}`
  // Tauri maps custom schemes to an http origin on Windows and Android.
  return `${schemeOrigin('localhost')}/${blob}${scaled}`
}

/**
 * URL for a file in the files catalog: `jatayu://files/file/{id}` in the
 * desktop window, answered with ranges from the folder (or the vault, for a
 * sealed file); `/v1/files/file/{id}` over web access.
 *
 * Unlike a blob, a file's bytes can change under the same id -- something
 * else may edit it in the folder -- so `version` (its hash, or its modified
 * time when not yet hashed) is added for the webview's cache to tell them
 * apart. `fileVersion` gives it.
 */
export function fileUrl(id: string, version = ''): string {
  const v = version ? `?v=${encodeURIComponent(version)}` : ''
  if (MOCK) return mockFileUrl(id)
  if (WEB) return `${webMediaBase()}/v1/files/file/${id}${v}`
  return `${schemeOrigin('files')}/file/${id}${v}`
}

/**
 * The page a video from YouTube plays in: `jatayu://video/` in the app's
 * windows, `/web/video` over web access (`jatayu-server/src/routes/video.rs`).
 * With no app behind it, the page of the website's that it would frame.
 */
export function videoPageUrl(): string {
  if (MOCK) return 'https://getjatayu.app/watch/'
  if (WEB) return '/web/video'
  return `${schemeOrigin('video')}/`
}

/** The most one ranged read asks for: as much as the server answers a range
 *  with (`media::MAX_CHUNK`). */
const WHOLE_PIECE = 8 * 1024 * 1024

/** `Content-Range: bytes 0-8388607/70000000` as its first byte and the file's
 *  length, or null when it says neither. */
export function contentRange(value: string | null): { start: number; total: number } | null {
  const m = /^bytes\s+(\d+)-\d+\/(\d+)\s*$/i.exec(value ?? '')
  return m ? { start: Number(m[1]), total: Number(m[2]) } : null
}

/**
 * All of a file's bytes, for what has to have them all at once -- pdf.js.
 *
 * A file past `WHOLE_FILE_BYTES` (64 MB) is answered with its first eight
 * megabytes and a 206, since a response is a buffer in memory in the shell,
 * and a 206 is `ok`: read as the whole file, a long PDF was its first few
 * pages and then "could not be read". So the rest is asked for a range at a
 * time, each piece checked to start where the last ended, into one buffer of
 * the length the first answer gave. A smaller file is one read, as before.
 */
export async function fetchWhole(url: string): Promise<Uint8Array> {
  const first = await fetch(url)
  if (!first.ok) throw new Error(`${first.status} ${await first.text()}`)
  const head = new Uint8Array(await first.arrayBuffer())
  if (first.status !== 206) return head
  const range = contentRange(first.headers.get('Content-Range'))
  if (!range || range.start !== 0) throw new Error('a part of the file, without its length')
  const { total } = range
  if (head.length >= total) return head.subarray(0, total)
  const whole = new Uint8Array(total)
  whole.set(head)
  let at = head.length
  while (at < total) {
    const end = Math.min(at + WHOLE_PIECE, total) - 1
    const response = await fetch(url, { headers: { Range: `bytes=${at}-${end}` } })
    const part =
      response.status === 206 ? contentRange(response.headers.get('Content-Range')) : null
    // The same file, from where the last piece ended: anything else is a file
    // that changed while it was read, or an answer to some other question.
    if (!part || part.start !== at || part.total !== total) {
      throw new Error(`${response.status}: not bytes ${at}-${end} of ${total}`)
    }
    const piece = new Uint8Array(await response.arrayBuffer())
    if (piece.length === 0 || at + piece.length > total) {
      throw new Error(`${piece.length} bytes at ${at} of ${total}`)
    }
    whole.set(piece, at)
    at += piece.length
  }
  return whole
}

/**
 * Where the player plays a file from. On Linux the shell's own loopback
 * address (`media_address`, see `crates/jatayu-app/src/player.rs`):
 * WebKitGTK plays no media from `jatayu://`, and refuses it with "The
 * operation is not supported". Elsewhere, and if the shell has none to give,
 * the same address as `fileUrl`. Both answer `Range`, so a long episode seeks
 * without being read whole. The mock has no sound to serve and answers a
 * silent recording as long as the file says it is.
 */
export async function playUrl(id: string, version = ''): Promise<string> {
  if (MOCK) return mockPlayUrl(id)
  const base = WEB ? null : await playbackAddress()
  // No `?v=` on the shell's address: it only says whether an answer may be
  // kept, and that server keeps none.
  return base ? `${base}/file/${encodeURIComponent(id)}` : fileUrl(id, version)
}

/**
 * Where a recording or a film kept inside a note or an entry plays from: the
 * loopback address `playUrl` uses, where there is one, and otherwise
 * `mediaUrl`.
 */
export async function playBlobUrl(blob: string): Promise<string> {
  if (MOCK) return mockMediaUrl(blob)
  const base = WEB ? null : await playbackAddress()
  return base ? `${base}/blob/${encodeURIComponent(blob)}` : mediaUrl(blob)
}

/**
 * The shell's answer to `media_address`. Kept once there is one; no answer is
 * asked again next time, since the shell starts its server on any ask.
 */
let playback: Promise<string | null> | null = null

function playbackAddress(): Promise<string | null> {
  playback ??= invoke<string | null>('media_address')
    .catch(() => null)
    .then((address) => {
      if (!address) playback = null
      return address
    })
  return playback
}

/**
 * Where a browser on web access reads a reading aloud from, as an audio file
 * still being made, beginning at sentence `from`; and where that stream's
 * timeline is. Media addresses, under the session's media token, because an
 * `<audio>` sends no headers. See `jatayu_server::listen_stream`.
 */
export function listenAudioUrl(source: ListenSource, from: number, stream: string): string {
  const [type, id] =
    source.type === 'story'
      ? ['story', source.storyId]
      : source.type === 'mailThread'
        ? ['mailThread', source.threadId]
        : source.type === 'mailMessage'
          ? ['mailMessage', source.messageId]
          : ['brief', source.runId]
  const q = new URLSearchParams({ type, id, from: String(from), stream })
  return `${webMediaBase()}/v1/listen/audio?${q}`
}

export function listenTimelineUrl(stream: string): string {
  return `${webMediaBase()}/v1/listen/timeline?${new URLSearchParams({ stream })}`
}

/** What `fileUrl` is versioned by. */
export function fileVersion(file: { hash: string; modifiedAt: string }): string {
  return file.hash || file.modifiedAt
}

/** A file's thumbnail, when one has been drawn: a blob like any other. */
export function thumbnailUrl(file: { thumbnail?: string }): string | null {
  return file.thumbnail ? mediaUrl(file.thumbnail) : null
}

export async function uploadChunk(
  upload: string,
  offset: number,
  bytes: Uint8Array,
): Promise<number> {
  if (MOCK) return mockUploadChunk(upload, offset, bytes)
  if (WEB) return webUploadChunk(upload, offset, bytes)
  const mod = await import('@tauri-apps/api/core')
  try {
    return await mod.invoke<number>('upload_chunk', bytes, {
      headers: { 'x-jatayu-upload': upload, 'x-jatayu-offset': String(offset) },
    })
  } catch (raw) {
    if (raw && typeof raw === 'object' && 'code' in raw && 'message' in raw) {
      throw new VaultError(String(raw.code), String(raw.message))
    }
    throw new VaultError('unknown', String(raw))
  }
}

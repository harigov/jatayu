// Which player plays a thing: the only place that asks what this is running
// on. A new platform is one more file and one more line here.

import { isMock, mobileShell } from '../api'
import type { EnclosureKind, FileId } from '../types'
import { upnext } from '../upnext.svelte'
import { NativeAudioPlayer, shellBridge } from './native'
import type { AudioPlayer } from './player'
import { WebAudioPlayer } from './web'

export interface Players {
  /** The one that plays this. */
  for(kind: EnclosureKind, fileId: FileId, isReading: boolean): AudioPlayer
  readonly all: AudioPlayer[]
  /** The phone's own player cannot play this file: the page does, from now on. */
  cannot(fileId: FileId): void
}

/** Files the phone's player could not play, for as long as the app runs. */
const unsupported = new Set<FileId>()

/** The phone app's own player; the mock standing in for a phone has none. */
function phonePlayer(): AudioPlayer | null {
  if (!mobileShell || isMock) return null
  return new NativeAudioPlayer(shellBridge(), {
    skips: () => ({
      backMs: (upnext.settings?.skipBackS ?? 15) * 1000,
      forwardMs: (upnext.settings?.skipForwardS ?? 30) * 1000,
    }),
    progress: (record) => upnext.took(record),
  })
}

export function choosePlayers(
  element: HTMLMediaElement,
  native: AudioPlayer | null = phonePlayer(),
): Players {
  const web = new WebAudioPlayer(element)
  return {
    for: (kind, fileId, isReading) =>
      native && kind === 'audio' && !isReading && !unsupported.has(fileId) ? native : web,
    all: native ? [web, native] : [web],
    cannot: (fileId) => void unsupported.add(fileId),
  }
}

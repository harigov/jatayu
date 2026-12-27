// Whether this window may use the microphone, asked for when it is wanted.
//
// On Android the microphone is the app's to use only once the person has
// allowed it, which is asked the first time it is wanted: the shell's
// `window.JatayuMic` (`MainActivity.kt`) says whether it has been and asks
// if not, answering with a `jatayu:mic` event. An iPhone or iPad asks through a
// shell command. Everywhere else the shell's own microphone needs no asking
// here (the desktop's operating system asks for itself, when it asks at all),
// and a browser asks as it opens the stream.
//
// Shared by voice mode and dictation, which both listen before anything else
// has been awaited.

import { api, mobileShell } from '../api'
import { isIOS } from '../platform'

export const MIC_REFUSED =
  'Jatayu needs the microphone to hear you. Allow it when asked, or in the phone’s settings for the app.'

/** The shell's microphone door, where there is one. */
type JatayuMic = { granted(): boolean; request(): void }

/**
 * Whether the microphone has yet to be asked for. Answered at once, so that
 * a caller inside a tap can start straight away when it is not: a browser
 * will begin recording from a gesture only if nothing was awaited before it.
 */
export function microphoneNeedsAsking(): boolean {
  // Only the shell knows whether an iPhone has been asked, so it is asked
  // each time: it answers at once where the person already has.
  if (mobileShell && isIOS()) return true
  const mic = (window as { JatayuMic?: JatayuMic }).JatayuMic
  return !!mic && !mic.granted()
}

export async function microphoneAllowed(): Promise<boolean> {
  // A shell that cannot answer leaves the recording itself to say why.
  if (mobileShell && isIOS()) return api.phoneMicrophone().catch(() => true)
  const mic = (window as { JatayuMic?: JatayuMic }).JatayuMic
  if (!mic || mic.granted()) return true
  return new Promise((resolve) => {
    window.addEventListener(
      'jatayu:mic',
      (e) => resolve((e as CustomEvent<boolean>).detail === true),
      { once: true },
    )
    mic.request()
  })
}

// A screen that is touched, told to the page.
//
// `data-touch` on <html> while the screen is worked by a finger, whatever its
// size: a tablet has it and a narrow window does not, which has `data-phone`. It
// goes while a mouse or a trackpad is being used with the tablet.
// What it changes is every `:hover` in the styles. A finger has nowhere to
// hover, so a browser gives the last thing tapped the look and leaves it on --
// a row that stays lit after coming back from it. On such a screen those looks
// are for what is being pressed, and only while it is
// (`scripts/touch-hover.mjs` rewrites them as the styles are built).

import { mobileShell } from '../api'

/** Called once, as the app starts. */
export function feelTouch(): void {
  const html = document.documentElement
  const finger = window.matchMedia('(hover: none) and (pointer: coarse)')
  let mouse = false
  // Android's web view may say that a phone's screen can hover.
  const apply = () => html.toggleAttribute('data-touch', !mouse && (mobileShell || finger.matches))
  apply()
  finger.addEventListener('change', apply)
  const heard = (e: PointerEvent) => {
    if (mouse === (e.pointerType === 'mouse')) return
    mouse = !mouse
    apply()
  }
  window.addEventListener('pointermove', heard, { capture: true, passive: true })
  window.addEventListener('pointerdown', heard, { capture: true, passive: true })

  // An iPhone gives nothing its pressed look until somebody listens.
  document.addEventListener('touchstart', () => {}, { passive: true })

  // The app is not a page to be zoomed: two fingers on a list would take its
  // bars and buttons off the screen with it. What is worth a closer look --
  // pictures, documents, wide mail -- does it for itself (`zoom.ts`). In a
  // phone's browser the page can still be: that is somebody's way of reading it.
  if (!mobileShell) return
  const viewport = document.querySelector<HTMLMetaElement>('meta[name="viewport"]')
  if (viewport && !viewport.content.includes('user-scalable')) {
    viewport.content += ', maximum-scale=1, user-scalable=no'
  }
  // WebKit's own name for a pinch; nothing else has it.
  document.addEventListener('gesturestart', (e) => e.preventDefault())
}

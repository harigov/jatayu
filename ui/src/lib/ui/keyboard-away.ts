// Putting an iPhone's keyboard away.
//
// The app takes off the bar iOS draws above the keyboard for a web page, with
// its arrows and Done (`disableInputAccessoryView` in `tauri.conf.json`): it
// cost a row of the screen. Done was also the sure way to close the keyboard,
// since a tap on an empty part of a page does not always take the focus from
// a field in an iPhone's webview -- it makes no click on what is not
// clickable. So here a tap that lands on nothing in particular does.

import { mobileShell } from '../api'
import { isIOS } from '../platform'

/** How far a finger moves before it is a scroll and not a tap, in pixels. */
const TAP_SLOP = 10

/** What a tap means something to: the field itself, another one, or a button,
 *  which may be the field's own (bold, a microphone) and wants it kept. */
const ANSWERS =
  'input, textarea, select, button, a[href], label, summary, iframe, [contenteditable]:not([contenteditable="false"]), ' +
  '[role="button"], [role="menuitem"], [role="option"], [role="tab"], [role="toolbar"], ' +
  '[tabindex]:not([tabindex="-1"])'

/** Whether a tap on `target` should put the keyboard away. */
export function tapPutsAway(target: EventTarget | null): boolean {
  const element = target as Partial<Element> | null
  return typeof element?.closest === 'function' && element.closest(ANSWERS) === null
}

/** Listen, in the iPhone app alone: everywhere else the keyboard has a way of
 *  its own to go. Called once, as the app starts. */
export function putKeyboardAwayOnTap(): void {
  if (!mobileShell || !isIOS()) return
  let began: { x: number; y: number } | null = null
  window.addEventListener(
    'touchstart',
    (e) => {
      const touch = e.touches[0]
      began = e.touches.length === 1 && touch ? { x: touch.clientX, y: touch.clientY } : null
    },
    { passive: true },
  )
  window.addEventListener(
    'touchend',
    (e) => {
      const touch = e.changedTouches[0]
      if (!began || !touch) return
      const moved = Math.hypot(touch.clientX - began.x, touch.clientY - began.y)
      began = null
      if (moved > TAP_SLOP || !tapPutsAway(e.target)) return
      const field = document.activeElement
      if (field instanceof HTMLElement && field.matches('input, textarea, [contenteditable]')) {
        field.blur()
      }
    },
    { passive: true },
  )
}

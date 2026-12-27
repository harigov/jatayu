// Where a pressed link goes. An email address opens a new message here, where
// there is an account to write it from; everything else is the browser's or
// the system's (`open-external.ts`).

import { mail } from '../mail/mail.svelte'
import { mailtoContent } from '../mail/mailto'
import { sendByMail } from '../mail/send-by-mail'
import { app } from '../state.svelte'
import { pinned } from './appwindow'
import { openExternal } from './open-external'

/** Open `url`. Answers whether anything did. */
export async function openLink(url: string): Promise<boolean> {
  const content = mailtoContent(url)
  // A window of one app other than Mail cannot carry a message over to the
  // main window, so its addresses go to the system.
  if (content && app.canShow('mail') && (!pinned || pinned === 'mail')) {
    if (await mail.canCompose().catch(() => false)) {
      await sendByMail(content)
      return true
    }
  }
  return openExternal(url)
}

/**
 * Listen for presses on links the page itself holds: every `mailto:` one, and
 * web and telephone links in something being written, which the editor does
 * not follow. On `document`, so it runs before the opener plugin's own
 * listener on `window`. Answers how to stop.
 *
 * In a message or a signature being written (`data-writing-mail`), a press on
 * an address only puts the caret there.
 */
export function followLinks(): () => void {
  const follow = (e: MouseEvent) => {
    if (e.button !== 0 || e.defaultPrevented) return
    const anchor = (e.target as Element | null)?.closest?.('a[href]')
    const href = anchor?.getAttribute('href')
    if (!anchor || !href) return
    if (/^mailto:/i.test(href)) {
      // Prevented either way, or the opener plugin hands it to the system.
      e.preventDefault()
      if (!anchor.closest('[data-writing-mail]')) void openLink(href)
    } else if (/^(https?|tel):/i.test(href) && anchor.closest('[contenteditable="true"]')) {
      e.preventDefault()
      void openExternal(href)
    }
  }
  document.addEventListener('click', follow)
  return () => document.removeEventListener('click', follow)
}

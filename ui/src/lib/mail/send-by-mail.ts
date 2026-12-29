// Something from another app, sent by mail: a note, or a message to everyone
// at an event. Opens Mail with the message written and nobody having sent
// anything -- it is read over, and Send is pressed there, as for any other.

import { mail } from './mail.svelte'
import { notify } from '../ui/notify.svelte'
import { app, handle } from '../state.svelte'
import type { DraftAttachment, MailAddress } from '../types'
import { handedOver } from '../shell/handed-over'

export interface MailContent {
  to?: MailAddress[]
  cc?: MailAddress[]
  subject?: string
  /** The editor's own lines; see `Mail.composeWith`. */
  bodyHtml?: string
  attachments?: DraftAttachment[]
}

/** Whether sending by mail is offered at all: Mail is one of the apps here. */
export function canSendByMail(): boolean {
  return app.canShow('mail')
}

/** Open Mail on a new message holding `content`. */
export async function sendByMail(content: MailContent): Promise<void> {
  try {
    if (handedOver('mail', `compose:${JSON.stringify(content)}`)) return
    if (!(await app.goTo('mail'))) return
    if (await mail.composeWith(content)) return
    notify.info('Add a mail account first in Settings → Accounts.', { key: 'send-by-mail' })
  } catch (e) {
    await handle(e)
  }
}

// What a phone's reply bar decides without being asked: whether the answer to
// the newest message is to one person or to all of them.
//
// Pure, so it can be checked on its own (`scripts/mail-reply.test.mjs`).

import type { MailAddress } from '../types'

/** The parts of a message this looks at. */
export interface Addressed {
  from: Pick<MailAddress, 'email'>
  to: Pick<MailAddress, 'email'>[]
  cc: Pick<MailAddress, 'email'>[]
}

/**
 * Whether "Reply all" is the likelier answer to `message`: it was sent to
 * somebody besides the person (`own`, lower-cased) and its sender. A message
 * to the person alone, or to them and one other who is the sender, is
 * answered by a plain Reply; the bar then offers the other from its menu.
 *
 * One the person sent themself reads the same way -- its sender is them, so
 * what is left is whoever they wrote to: several of them, and the answer
 * most likely goes to all, as `mail.reply(id, true)` does for any message.
 */
export function defaultReplyAll(message: Addressed, own: ReadonlySet<string>): boolean {
  const sender = message.from.email.trim().toLowerCase()
  const others = new Set<string>()
  for (const who of [...message.to, ...message.cc]) {
    const email = who.email.trim().toLowerCase()
    if (email && email !== sender && !own.has(email)) others.add(email)
  }
  // Written to by the sender and nobody else: a Reply. One sent by the person
  // to two people has both; to one person, that one is the Reply's.
  const ownSender = own.has(sender)
  return ownSender ? others.size > 1 : others.size > 0
}

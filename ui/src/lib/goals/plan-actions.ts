// What a plan, the list of them and a link to a page do, for the components
// that draw them.

import { agent } from '../assistant/agent.svelte'
import { notify } from '../ui/notify.svelte'
import { toWire } from '../shell/onscreen'
import { phone } from '../phone/phone.svelte'
import { onScreenNow } from '../shell/screen.svelte'
import { app } from '../state.svelte'
import type { EntryId } from '../types'

/** Said when a question asked from elsewhere could not be put to an everyday
 *  chat, so that it is not taken for sent. */
export function sayNotSent(): void {
  notify.info('That was not sent', {
    body: 'Jatayu is busy. Try again when it has finished.',
    key: 'plan-ask',
  })
}

/**
 * Open the assistant beside what is on screen and say something to it.
 *
 * `about: 'screen'` carries on the everyday chat, with the open page as its
 * context; `'new'` begins one, for planning that starts from nothing.
 */
export async function askAssistant(message: string, about: 'screen' | 'new'): Promise<void> {
  if (!agent.supported) return
  // What is read has to be what is typed.
  if (!(await app.settle())) return
  const now = onScreenNow()
  const onScreen = about === 'screen' ? toWire(now.app, now.showing) : null
  if (!agent.open && app.section !== 'assistant') await agent.toggle()
  else await agent.load()
  if (about === 'new') await agent.startThread()
  // A new one that could not be begun leaves a pinned chat on screen, which
  // this must not land in.
  const there = about === 'new' ? agent.onRegular : await agent.openRegular()
  if (!there || !(await agent.send(message, onScreen))) sayNotSent()
}

/** Open the page an `entry:` link names, with the assistant still beside it --
 *  except on a phone, where the rail would cover the page asked for. */
export async function openEntryLink(id: EntryId): Promise<void> {
  const beside = !phone.on
  if (phone.on && agent.open) await agent.toggle()
  const where = await app.revealEntry(id)
  if (where === 'gone') notify.warn('That page is no longer in your journal.')
  if (where !== 'shown') return
  if (beside && !agent.open && agent.supported) await agent.toggle()
}

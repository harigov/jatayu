// Going to sessions: to the one under way, wherever that is shown, or to the page
// in Tasks that lists them. Apart from the store, which knows nothing of Tasks.

import { app } from '../state.svelte'
import { todo } from '../todo/todo.svelte'
import { sessions } from './sessions.svelte'

/** The page of sessions in Tasks. */
export async function openSessionsPage(): Promise<void> {
  sessions.close()
  if (await app.goTo('todo')) await todo.setScope({ kind: 'sessions' })
}

/** What the shortcut, the command bar and a notification mean by "sessions": the
 *  one under way where you are, or with none the page. */
export async function openSessions(): Promise<void> {
  await sessions.show()
  if (!sessions.front) await openSessionsPage()
}

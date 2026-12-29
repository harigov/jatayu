// Going to sessions: to the one under way, wherever that is shown, or to the page
// in Tasks that lists them. Apart from the store, which knows nothing of Tasks.

import { app } from '../state.svelte'
import { todo } from '../todo/todo.svelte'
import { sessions } from './sessions.svelte'
import { handedOver } from '../shell/handed-over'

/** The page of sessions in Tasks. With Tasks put away, or a vault without
 *  tasks, there is no such page, and the pane lists them instead. */
export async function openSessionsPage(): Promise<void> {
  if (app.screen === 'main' && !app.canShow('todo')) return sessions.showList()
  sessions.close()
  if (handedOver('todo', 'scope:sessions')) return
  if (await app.goTo('todo')) await todo.setScope({ kind: 'sessions' })
}

/** What the shortcut, the command bar and a notification mean by "sessions": the
 *  one under way where you are, or with none the page. */
export async function openSessions(): Promise<void> {
  await sessions.show()
  if (!sessions.front) await openSessionsPage()
}

// What a session's row and its own screen both offer, written once.

import { api } from '../../lib/api'
import { health } from '../../lib/health/health.svelte'
import { sessions } from '../../lib/sessions/sessions.svelte'
import { app, handle } from '../../lib/state.svelte'
import { todo } from '../../lib/todo/todo.svelte'
import type { SittingFrom } from '../../lib/types'
import { notify } from '../../lib/ui/notify.svelte'
import { handedOver } from '../../lib/shell/handed-over'

/** A task that starts it, to be given a day where tasks are. */
export async function addToTasks(name: string, from: SittingFrom) {
  if (from.type !== 'saved' && from.type !== 'workout') return
  try {
    const task = await api.newTask({ projectId: null, parentId: null, status: null })
    task.title = name
    task.starts = { type: from.type, id: from.id }
    await api.saveTask(task)
    notify.success(`Added “${name}” to your tasks.`)
    void todo.refresh()
  } catch (e) {
    await handle(e)
  }
}

/** A workout is Health's, and is changed on its training page. */
export async function editInHealth() {
  sessions.close()
  health.setView('training')
  if (handedOver('health', 'view:training')) return
  await app.goTo('health')
}

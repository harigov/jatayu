// Where a card's row leads, for the rows more than one card has.

import { purpose } from '../goals/purpose.svelte'
import { library } from '../library/library.svelte'
import { app } from '../state.svelte'
import { todo } from '../todo/todo.svelte'
import { handedOver } from '../shell/handed-over'

/**
 * Follow a meter through to the goal it measures.
 *
 * The selection is set *before* the scope, so the pane draws with its rail
 * already open on the right goal rather than opening it a frame later.
 */
export async function openGoal(id: string) {
  if (handedOver('todo', `goal:${id}`)) return
  if (!(await app.goTo('todo'))) return
  purpose.selected = id
  await todo.setScope({ kind: 'goals' })
}

export async function openItem(id: string) {
  if (handedOver('library', `item:${id}`)) return
  if (!(await app.goTo('library'))) return
  await library.open(id)
}

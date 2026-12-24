// What the bars on screen offer right now, for a key to press.
//
// "Delete" is a button in the action pane of every app, and each has its own
// way of doing it: one asks first, one offers Undo, one is not there at all
// for a calendar somebody else owns. A key for it that called the stores would
// be all of that written a second time, and would drift. So the panes and the
// list bars say what they have for as long as they are drawn, and the key
// presses that -- whether it is a button just now or a row behind the ⋯.
//
// No Svelte and no store, like `key-hints.ts`: checked by
// `scripts/offers.test.mjs`.

import { startsNew, type TopBarAction } from './topbar'

type Offer = () => readonly (TopBarAction | false | null | undefined)[]

const offers: Offer[] = []

/** Offer a bar's actions until the returned function is called. */
export function offer(actions: Offer): () => void {
  offers.push(actions)
  return () => {
    const at = offers.indexOf(actions)
    if (at >= 0) offers.splice(at, 1)
  }
}

/** The action called `id`, if a bar on screen has one that can be pressed.
 *  The bar drawn last wins: a page is drawn over its list. */
export function offered(id: string): TopBarAction | null {
  for (let i = offers.length - 1; i >= 0; i--) {
    for (const action of offers[i]!()) {
      if (action && action.id === id) return action.disabled ? null : action
    }
  }
  return null
}

/** The + of the bar on screen, pressable or not: what `C` starts here. */
export function offeredNew(): TopBarAction | null {
  for (let i = offers.length - 1; i >= 0; i--) {
    for (const action of offers[i]!()) if (action && startsNew(action)) return action
  }
  return null
}

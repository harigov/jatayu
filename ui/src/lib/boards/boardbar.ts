// "Add a card" and "Arrange this page" for the bar over a page of cards, the
// same two buttons in the same order on every page that has a bar: the
// Overview, Health's dashboard, Screen time's summary. A page with no bar of
// its own (the mail home, the Feed's home) draws them with `BoardTools`.

import type { Board } from './board.svelte'
import type { IconName } from '../icons'
import type { TopBarAction } from '../ui/topbar'

/** `add` opens the catalogue: it sets what the page binds to `BoardGrid`'s `adding`. */
export function boardActions(board: Board, add: () => void): (TopBarAction & { icon: IconName })[] {
  return [
    { id: 'add', label: 'Add a card', icon: 'plus', run: add },
    {
      id: 'arrange',
      label: board.editing ? 'Done arranging' : 'Arrange this page',
      icon: 'grip',
      on: board.editing || undefined,
      run: () => (board.editing = !board.editing),
    },
  ]
}

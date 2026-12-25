// "Add a card" and "Arrange this page" for the bar over a page of cards, the
// same two rows in the same order on every page that has a bar: the Overview,
// Health's dashboard, Money's, Screen time's summary. They are in the ⋯,
// since a page is arranged once and read every day; while it is being
// arranged, the way out stands in the bar. A page with no bar of its own (the
// mail home, the Feed's home) has the ⋯ from `BoardTools`.

import type { Board } from './board.svelte'
import type { IconName } from '../icons'
import type { TopBarAction } from '../ui/topbar'

/** `add` opens the catalogue: it sets what the page binds to `BoardGrid`'s `adding`. */
export function boardActions(board: Board, add: () => void): (TopBarAction & { icon: IconName })[] {
  return [
    { id: 'add', label: 'Add a card', icon: 'plus', tucked: true, run: add },
    {
      id: 'arrange',
      label: board.editing ? 'Done arranging' : 'Arrange this page',
      icon: board.editing ? 'check' : 'grip',
      // A tick alone is what "Log" wears too.
      word: board.editing ? 'Done' : undefined,
      on: board.editing || undefined,
      tucked: !board.editing,
      run: () => (board.editing = !board.editing),
    },
  ]
}

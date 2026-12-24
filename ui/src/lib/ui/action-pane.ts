// What can be done with what is open, or ticked, and how it is fitted into the
// action pane.
//
// The pane is the one place to act on it, in every app: the same strip, the
// same buttons in the same order, icons alone. An app says what can be done
// and never how it looks; `components/ui/ActionPane.svelte` draws it, straight
// above the item beside a pointer, floating at the foot of a phone. The order
// is fixed, so a hand learns it once:
//
//   back · listen · main (and its variants) · voice · actions … · ⋯
//
// A slot an item has no use for stays, dimmed, so the ones after it do not
// move from one app to the next. The rules for using it are in
// docs/mobile.md, "The action pane".

import { tidyMenu, SEP, type MenuItem } from './menu'
import { asMenuItem, type TopBarAction } from './topbar'

export interface ActionPaneSpec {
  /** Several things ticked rather than one open: how many, said beside the
   *  way back. A phone's top bar says it. */
  selected?: number
  /** Beside a pointer, the way back to the list. A phone's is in its top bar. */
  back?: { label: string; run: () => unknown; shortcut?: string }
  /** Read it aloud. */
  listen?: TopBarAction | null
  /** The one thing somebody opens this to do, and other ways to do it. */
  main?: TopBarAction | null
  variants?: () => MenuItem[]
  /** Answer, add or ask by speaking. */
  voice?: TopBarAction | null
  /** The rest, the most wanted first. Those that do not fit are in the ⋯. */
  actions: (TopBarAction | false | null | undefined)[]
  /** Rows only ever in the ⋯. */
  more?: () => MenuItem[]
}

/** How wide one slot is, its gap included. */
export const SLOT = 44
/** Narrower than this -- a phone, a desktop's side panel -- the gaps go. */
export const TIGHT = 420

/** The actions drawn in `width`, and those left for the ⋯ menu. Listen, main
 *  and voice come first where there is one, and ⋯ is always there. */
export function fitPane(spec: ActionPaneSpec, width: number) {
  const all = spec.actions.filter((a): a is TopBarAction => !!a)
  const slot = width < TIGHT ? 40 : SLOT
  const first = [spec.listen, spec.main, spec.voice, spec.back].filter(Boolean).length
  const fixed = slot * (first + 1) + 24
  const room = Math.max(0, Math.floor((width - fixed) / slot))
  return { shown: all.slice(0, room), rest: all.slice(room) }
}

export function paneMenu(spec: ActionPaneSpec, rest: TopBarAction[], section?: string): MenuItem[] {
  const named = new Set(
    [spec.listen, spec.main, spec.voice, ...spec.actions].map((a) => (a ? a.label : '')),
  )
  // What deletes is last in every menu, whichever slot it had in the pane.
  const row = (a: TopBarAction) => asMenuItem(a, section)
  return tidyMenu([
    ...rest.filter((a) => !a.danger).map(row),
    SEP,
    ...(spec.more?.() ?? []).filter((r) => r.kind || !named.has(r.label)),
    SEP,
    ...rest.filter((a) => a.danger).map(row),
  ])
}

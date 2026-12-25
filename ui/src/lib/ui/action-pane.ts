// What can be done with what is open, or ticked, and how it is fitted into the
// action pane.
//
// The pane is the one place to act on it, in every app: the same strip, the
// same buttons in the same order. An app says what can be done and never how it
// looks; `components/ui/ActionPane.svelte` draws it, straight above the item
// beside a pointer, floating at the foot of a phone. The order is fixed, so a
// hand learns it once:
//
//   back · title · listen · main (and its variants) · voice · actions … · ⋯
//
// The main one says its word, so what the screen is for is read and not
// guessed. Beside it stand few icons (`MOST`): eight in a row, each a guess,
// were why an open thing looked crowded. The rest are in the ⋯ by name, and
// what deletes is always there, away from a thumb. The rules for using it are in
// docs/mobile.md, "The action pane".

import { tidyMenu, SEP, type MenuItem } from './menu'
import { asMenuItem, wordOf, type TopBarAction } from './topbar'

export interface ActionPaneSpec {
  /** Several things ticked rather than one open: how many, said beside the
   *  way back. A phone's top bar says it. */
  selected?: number
  /** Beside a pointer, the way back to the list. A phone's is in its top bar. */
  back?: { label: string; run: () => unknown; shortcut?: string }
  /** Its name, or its kind and where it is kept, where the item is a page of
   *  its own and says no name of its own: the row is then its heading too,
   *  and there is no other bar over it. Beside a pointer only -- a phone's top
   *  bar has it. */
  title?: string
  detail?: string
  /** Read it aloud. */
  listen?: TopBarAction | null
  /** The one thing somebody opens this to do, and other ways to do it. */
  main?: TopBarAction | null
  variants?: () => MenuItem[]
  /** The main thing is a choice that is taken back with a second press (Save,
   *  Up next): neutral on a phone too, so that its own mark says which way it
   *  stands. */
  plain?: boolean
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

/** How many icons stand beside the main button, listen and voice among them:
 *  in a phone's bar or a side panel, and over a page with room. */
export const MOST = { narrow: 3, wide: 5 }

/** What the main button's word takes besides its icon. */
export const mainWidth = (spec: ActionPaneSpec) =>
  spec.main ? (wordOf(spec.main)?.length ?? 0) * 8 + (spec.variants ? 20 : 0) : 0

/** What a name at the head of the row needs to be read: all of a short one
 *  ("Movie"), the start of a long one. */
const titleWidth = (title: string) => Math.min(title.length * 9 + 16, 140)

/** The actions drawn in `width`, and those left for the ⋯ menu. Listen, main
 *  and voice come first where there is one, and ⋯ is always there. `titled`
 *  where the row says the thing's name too, as a desktop's does. */
export function fitPane(spec: ActionPaneSpec, width: number, titled = false) {
  const given = spec.actions.filter((a): a is TopBarAction => !!a)
  const all = given.filter((a) => !a.danger)
  const narrow = width < TIGHT
  const slot = narrow ? 40 : SLOT
  const beside = [spec.listen, spec.voice].filter(Boolean).length
  const first = beside + [spec.main, spec.back].filter(Boolean).length
  const name = titled && spec.title ? titleWidth(spec.title) : 0
  const fixed = slot * (first + 1) + 24 + mainWidth(spec) + name
  const most = Math.max(0, (narrow ? MOST.narrow : MOST.wide) - beside)
  const room = Math.min(most, Math.max(0, Math.floor((width - fixed) / slot)))
  return { shown: all.slice(0, room), rest: [...all.slice(room), ...given.filter((a) => a.danger)] }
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

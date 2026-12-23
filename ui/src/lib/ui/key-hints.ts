// The keys an action has, by the action's name, for whatever draws a hint of
// them: a tooltip, a menu's row, a button.
//
// The table is `shortcuts.svelte.ts`, which reads every store in the
// application. A menu row or an icon button that imported it for one letter
// would pull all of that in with it -- into the windows that have no table at
// all (the panel, writing help) and into tests that draw one component. So the
// table hands over its lookup here when it loads, and a window without one
// simply has no keys to show.

let lookup: (id: string) => string | undefined = () => undefined

/** Called once, by the shortcut table. */
export function provideKeys(find: (id: string) => string | undefined) {
  lookup = find
}

/** The keys of `id` ("mail:archive"), as the table spells them, or nothing.
 *  Several, with spaces between: the first of them that has keys. */
export function keysFor(id: string | null | undefined): string | undefined {
  for (const one of id?.split(' ') ?? []) {
    const keys = lookup(one)
    if (keys) return keys
  }
  return undefined
}

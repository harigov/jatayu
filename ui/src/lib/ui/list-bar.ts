// The one bar over every app's list: what is being looked at, which way
// through time, narrowed how, in what order, laid out how, the one thing done
// most from here, and the rest. The same slots in the same order in every
// app, so the place to look is learned once. `components/ui/ListBar.svelte`
// draws it beside a pointer; on a phone the same spec is the top bar
// (`toTopBar`), so the two cannot drift apart. Rules in docs/mobile.md, "The
// list bar".
//
// Types and arithmetic only, like `topbar.ts`, so `scripts/list-bar.test.mjs`
// can check them without a page.

import type { IconName } from '../icons'
import { SEP, tidyMenu, type MenuItem } from './menu'
import type { TopBarAction, TopBarSpec, TopBarStep } from './topbar'

/** One way to look at the list: a category, a shelf, a range, a page. */
export interface ListBarView {
  id: string
  label: string
  /** With one, a view that is not the open one may be drawn as its icon
   *  alone (`compact`); the open one always says its name. */
  icon?: IconName
  /** How many are under it. A string is drawn as it is ("99+"). */
  count?: number | string
  /** The count in the accent: something under it is new. With no count, a
   *  dot on a view that is not open. */
  fresh?: boolean
  /** Said on hover and to a screen reader in place of the label. */
  title?: string
  /** Something for this view is being made (a brief being written). */
  busy?: boolean
  /** A colour of its own, as a dot before the label: a shelf's. */
  dot?: string
  on: boolean
  run: () => unknown
  /** Opens this menu instead of running: a chip standing for more views
   *  than fit as chips (Mail's More). A phone's title menu lists its rows
   *  in its place. */
  menu?: () => MenuItem[]
}

/** A filter in force, drawn as a chip with an × beside the bar. */
export interface ListBarActive {
  id: string
  label: string
  clear: () => unknown
}

export interface ListBarSpec {
  /** Where this is: "All inboxes", "Today". */
  title?: string
  /** The quiet line under it: how many, which week. */
  detail?: string
  /** What the list is looked at as. Chips beside a pointer, the title's
   *  menu on a phone. Leave out with fewer than two. */
  views?: ListBarView[]
  /** Said for the chips as a group: "Mail categories". */
  viewsLabel?: string
  /** Chips as their icon only, but the open one: for a row of many in a
   *  narrow column (Mail's categories). */
  compact?: boolean
  /** Earlier and later, and back to now, for a list of one day, week or
   *  month of many. `today` is left out while already there. */
  step?: { prev: TopBarStep; next: TopBarStep; today?: TopBarStep; label?: string }
  /** What narrows it: the menu under the Filter button. */
  filter?: () => MenuItem[]
  /** The filters in force, each with its way out. Their count is the Filter
   *  button's badge; beside a pointer they are chips too. */
  active?: ListBarActive[]
  /** Every filter off at once. Shown with two or more in force. */
  clear?: () => unknown
  /** The order, and grouping, it is in: `label` says the current one
   *  ("Newest"), and the menu offers the others. `name` where it is not
   *  "Sort": "Group". */
  sort?: { label: string; menu: () => MenuItem[]; name?: string }
  /** One icon that turns the list into another shape: list, board, covers.
   *  A `menu` for more than two. */
  layout?: TopBarAction
  /** The one thing most done from here: write, add, mark all read. */
  main?: TopBarAction
  /** A few more, drawn after the main one where there is room and in the ⋯
   *  where there is not. Keep to what is used often; the rest is `more`. */
  actions?: (TopBarAction | false | null | undefined)[]
  /** Rows only ever in the ⋯ menu: sync, cleanup, settings. */
  more?: () => MenuItem[]
  /** What went wrong with something done from the bar. */
  problem?: string | null
}

/** The Filter button: its badge is how many are in force. */
export function filterAction(spec: ListBarSpec): TopBarAction | null {
  if (!spec.filter) return null
  const n = spec.active?.length ?? 0
  return {
    id: 'filter',
    label: n > 0 ? `Filter (${n} on)` : 'Filter',
    row: { label: 'Filter', hint: n === 1 ? spec.active![0]!.label : undefined },
    icon: 'filter',
    on: n > 0 || undefined,
    count: n > 0 ? n : undefined,
    menu: () =>
      tidyMenu([
        ...spec.filter!(),
        n > 0 && spec.clear && SEP,
        n > 0 && spec.clear && { label: 'Clear filters', icon: 'close', run: () => spec.clear!() },
      ]),
  }
}

/** The Sort button, saying the order it is in. */
export function sortAction(spec: ListBarSpec): TopBarAction | null {
  if (!spec.sort) return null
  const { name = 'Sort', label, menu } = spec.sort
  return {
    id: 'sort',
    label: `${name}: ${label}`,
    row: { label: name, hint: label },
    icon: 'sort',
    menu,
  }
}

/** The views as rows of a menu, the open one ticked. */
export function viewsMenu(views: ListBarView[]): MenuItem[] {
  return views.flatMap((v) =>
    v.menu
      ? v.menu()
      : [
          {
            label: v.label,
            icon: v.icon,
            dot: v.dot,
            checked: v.on || undefined,
            hint: v.count !== undefined && v.count !== 0 ? String(v.count) : undefined,
            run: () => void v.run(),
          },
        ],
  )
}

/** The buttons after the step. The main one leads, so a phone's top bar
 *  keeps it when space runs out; `ListBar` draws it after Filter, Sort and
 *  the layout. */
export function barActions(spec: ListBarSpec): TopBarAction[] {
  const seen = new Set<string>()
  return [
    spec.main && { ...spec.main, primary: true },
    filterAction(spec),
    sortAction(spec),
    spec.layout,
    ...(spec.actions ?? []),
  ].filter((a): a is TopBarAction => {
    if (!a || seen.has(a.id)) return false
    seen.add(a.id)
    return true
  })
}

/** The same bar as a phone's top bar: the views behind the title, the
 *  filters in force said under it. */
export function toTopBar(spec: ListBarSpec): TopBarSpec {
  const views = spec.views && spec.views.length > 1 ? spec.views : null
  // A filter the title already says (Favorites) is not said again.
  const active = spec.active?.map((a) => a.label).filter((label) => label !== spec.title) ?? []
  const today = spec.step?.today
  return {
    title: spec.title,
    detail: [...active, spec.detail].filter(Boolean).join(' · ') || undefined,
    views: views ? () => viewsMenu(views) : undefined,
    step: spec.step ? { prev: spec.step.prev, next: spec.step.next } : undefined,
    actions: [
      ...barActions(spec),
      today &&
        !today.disabled && { id: 'today', label: today.label, icon: 'calendar', run: today.run },
    ],
    more: spec.more,
    problem: spec.problem,
  }
}

/** The other way round: a page that already said its bar for a phone
 *  (`inTopBar`) has the same one beside a pointer, so it says it once. */
export function fromTopBar(bar: TopBarSpec): ListBarSpec {
  const actions = (bar.actions ?? []).filter((a): a is TopBarAction => !!a)
  const now = actions.find((a) => a.id === 'today')
  const main = actions.find((a) => a.primary)
  return {
    title: bar.title,
    detail: bar.detail,
    views: bar.views?.().flatMap((v) =>
      v.kind
        ? []
        : [
            {
              id: v.label,
              label: v.label,
              icon: v.icon,
              count: v.hint,
              on: !!v.checked,
              run: () => v.run?.(),
            },
          ],
    ),
    // "Today" is a button among a phone's; here it stands between the arrows,
    // and is still there, off, on the day itself.
    step: bar.step && {
      ...bar.step,
      today: { label: 'Today', run: () => now?.run?.(), disabled: !now },
    },
    main,
    actions: actions.filter((a) => a !== main && a !== now),
    more: bar.more,
    problem: bar.problem,
  }
}

/** A page's bar with what its open pane adds (`alsoInTopBar`): the pane's main
 *  action where the page has none, and its others ahead of the page's. */
export function withAdded(spec: ListBarSpec, added: TopBarAction[]): ListBarSpec {
  if (added.length === 0) return spec
  const main = spec.main ?? added.find((a) => a.primary)
  return { ...spec, main, actions: [...added.filter((a) => a !== main), ...(spec.actions ?? [])] }
}

// What an app can put in a phone's top bar, and how it is fitted there.
//
// Types and arithmetic only, with no Svelte state and no store, so the two
// things worth getting wrong quietly -- which of an app's actions are drawn
// and which go behind the ⋯, and what that menu then holds -- are checked by
// `scripts/topbar.test.mjs` rather than by turning a phone on its side.
//
// The store, and `inTopBar`, which an app calls, are in `topbar.svelte.ts`;
// the bar itself is `components/shell/TopBar.svelte` and `TopBarApp.svelte`. The
// rules for using it are in docs/mobile.md, "The top bar is the app's
// header".

import type { Snippet } from 'svelte'
import type { IconName } from '../icons'
import { SEP, tidyMenu, type MenuItem } from './menu'

/** One thing to do from the top bar: a button, or a row of the ⋯ menu when
 *  there is no room for one. */
export interface TopBarAction {
  /** What tells one from another while the list changes, and what a check
   *  finds the button by (`[data-action="compose"]`). */
  id: string
  /** Said aloud for an icon, and the row's words in the ⋯ menu. */
  label: string
  /** The row's words in the ⋯ menu, where the label also says a state ("Sort:
   *  Newest"): there the state is the quiet text on the right. */
  row?: { label: string; hint?: string }
  /** Its row in the shortcut table, where that is not the app and the `id`:
   *  an `archive` in Mail finds `mail:archive` by itself. */
  shortcut?: string
  /** What is drawn. Without one the label is, as a word -- "Save". */
  icon?: IconName
  /** The one word drawn beside the icon where this is the main button and there
   *  is room: "Reply", "Log", "Join call". Not for something new, whose + says
   *  it. Left out, a short label is its own word. */
  word?: string
  /** Pressed. `e` is for a menu or a sheet raised from the button; an action
   *  chosen in the ⋯ menu has no button, and passes none. */
  run?: (e?: MouseEvent) => unknown
  /** Opens this menu under the button instead -- a submenu, in the ⋯. Built
   *  when it is opened. */
  menu?: () => MenuItem[]
  /** In force: a filter that is narrowing the list, a star given. Leave it
   *  out, rather than false, for an action that is never "on". */
  on?: boolean
  /** A number on the button's corner: how many filters, how many waiting. */
  count?: number
  /** Going on now: the icon turns. */
  busy?: boolean
  disabled?: boolean
  /** Removes something. Styled so in the ⋯ menu. */
  danger?: boolean
  /** Only ever a row of the ⋯: something about the page, not about what is on
   *  it -- arranging its cards. */
  tucked?: boolean
  /** The one thing somebody comes here to do -- write, add, save. At most
   *  one, and first in the list. */
  primary?: boolean
  /** The page has a filled button of its own, for what is waiting on it: this
   *  one is drawn neutral, so that there is one. */
  quiet?: boolean
}

/** What a main button says beside its icon, if anything short enough does. */
export function wordOf(action: TopBarAction): string | null {
  return action.word ?? (action.label.length <= 12 ? action.label : null)
}

/** One direction of `TopBarSpec.step`. */
export interface TopBarStep {
  label: string
  run: () => unknown
  disabled?: boolean
}

/** What one screen puts in the top bar. */
export interface TopBarSpec {
  /** Where this is: "Today", "All inboxes". A page that says its own name in
   *  large type -- a thread, a note -- leaves it out. */
  title?: string
  /** The quiet line under it: how much is here, or which week. */
  detail?: string
  /** Drawn before the title: an emoji, or a snippet for anything more. */
  mark?: string | Snippet
  /** Other ways to look at this same place -- day, week, month; unread, all,
   *  saved. The title becomes the button that opens them. */
  views?: () => MenuItem[]
  /** This is a page over a list: the way back to it takes the place of the
   *  button that opens the sidebar, and the search steps aside. `disabled`
   *  while leaving would lose the answer to something being saved. */
  back?: { label: string; run: () => unknown; disabled?: boolean }
  /** Earlier and later, for a screen that is one day, week or month of many. */
  step?: { prev: TopBarStep; next: TopBarStep }
  /** What can be done here, the most wanted first: those that fit are drawn,
   *  the rest are the ⋯ menu. Falsy ones are skipped, so a list can be
   *  written with its conditions inline. */
  actions?: (TopBarAction | false | null | undefined)[]
  /** Rows only ever in the ⋯ menu, under the actions that did not fit. The
   *  thing's own right-click menu will do: a row with the name of one of the
   *  actions is left out. Leave `more` out when there are no rows, or the ⋯
   *  opens nothing. */
  more?: () => MenuItem[]
  /** What went wrong with something done from the bar, in a sentence. It is
   *  said under the bar and not on the page, which may be scrolled far from
   *  wherever the page would say it. */
  problem?: string | null
  /** `false` gives the search button's room to this screen's actions, and
   *  puts finding a command in the ⋯ menu. Left out, that is done wherever
   *  the app has nothing to search. `true` keeps the button on a page with a
   *  way back, for one that is itself a list: a folder in a folder. See
   *  `settleSearch`. */
  search?: boolean
}

/** One icon button. A fingertip covers about this much. */
export const BUTTON = 40
/** One of the pair of chevrons that step through days. Tighter, being two
 *  halves of one control. */
export const STEP = 34

/** How wide an action is drawn. A word is measured by its length: close
 *  enough to lay out by, and the bar clips nothing either way -- the title
 *  gives up the difference. */
export function actionWidth(action: TopBarAction): number {
  return action.icon ? BUTTON : Math.max(BUTTON, Math.round(action.label.length * 8.5) + 28)
}

/** How many buttons a phone's bar draws at most: the search and the ⋯ are one
 *  each, and so is the pair of chevrons. A row of six round icons is six
 *  guesses: the thing the screen is for is drawn, and what is left over has
 *  its name, in the menu. */
const SLOTS = 3
/** And the fewest it is given, however much else is up there: the main button
 *  and the ⋯. */
const SLOTS_LEAST = 2

/** The least a title is left with: a short name, or the start of a long one. */
const TITLE_LEAST = 72
/** And the most it may keep from the actions, however long it is. */
const TITLE_MOST = 140

/**
 * The room the title is owed before the actions are dealt any: enough for a
 * short one whole, and for a long one enough to be recognised by. The line
 * under it counts for less: it is the first thing to be cut short.
 */
export function titleRoom(spec: TopBarSpec): number {
  if (!spec.title && !spec.detail) return 0
  const beside = 10 + (spec.views ? 16 : 0) + (spec.mark ? 30 : 0)
  const title = Math.round((spec.title?.length ?? 0) * 9) + beside
  const detail = Math.min(110, Math.round((spec.detail?.length ?? 0) * 6))
  return Math.min(TITLE_MOST, Math.max(TITLE_LEAST, title, detail))
}

/**
 * `spec` with `search` decided: the button is drawn where there is something
 * to search, and its room given up where it would only find a command -- but
 * not for a ⋯ menu with that one row in it. A page with a way back has no
 * search button, and no row standing in for it: the list it is over has --
 * unless it asks, being a list too.
 */
export function settleSearch(spec: TopBarSpec, searchable: boolean): TopBarSpec {
  if (spec.back) return { ...spec, search: (spec.search && searchable) || undefined }
  if (spec.search !== undefined) return spec
  const bare = !spec.more && !spec.actions?.some(Boolean)
  return { ...spec, search: searchable || bare }
}

/** The actions there are: the falsy ones gone, and one only of each id. A
 *  pane on its way out and the one taking its place are both heard for a
 *  moment, and the bar draws each action by its id. */
function told(spec: TopBarSpec): TopBarAction[] {
  const seen = new Set<string>()
  return (spec.actions ?? []).filter((a): a is TopBarAction => {
    if (!a || seen.has(a.id)) return false
    seen.add(a.id)
    return true
  })
}

/** The drawn buttons, and what is left for the ⋯ menu. */
export interface Fitted {
  shown: TopBarAction[]
  /** Not drawn for want of room, in order. */
  rest: TopBarAction[]
  /** Draw the ⋯ button. */
  more: boolean
}

/**
 * Which actions are drawn in `width` pixels: the way back, the title, the
 * search button and the chevrons have their share of it first.
 *
 * In the order given, and none skipped for a later, narrower one: the list
 * is the app's own order of importance, and a button that stays put while
 * the one before it comes and goes is what a thumb learns. The ⋯ is only
 * drawn when it holds something, and its room comes out of theirs. `⋯` alone
 * is the least there is, so no action can be lost to a narrow screen -- and
 * the title gives up room of its own before the primary action goes there.
 */
export function fit(spec: TopBarSpec, width: number): Fitted {
  const tucked = told(spec).filter((a) => a.tucked)
  const actions = told(spec).filter((a) => !a.tucked)
  const room =
    width -
    titleRoom(spec) -
    (spec.step ? STEP * 2 : 0) -
    (spec.back ? BUTTON : 0) -
    (spec.search ? BUTTON : 0)
  const wide = (list: TopBarAction[]) => list.reduce((sum, a) => sum + actionWidth(a), 0)
  const always = !!spec.more || spec.search === false || tucked.length > 0
  const slots = Math.max(SLOTS_LEAST, SLOTS - (spec.step ? 1 : 0) - (spec.search ? 1 : 0))
  if (actions.length + (always ? 1 : 0) <= slots && wide(actions) + (always ? BUTTON : 0) <= room) {
    return { shown: actions, rest: tucked, more: always }
  }
  let count = 0
  const most = Math.min(actions.length, slots - 1)
  while (count < most && wide(actions.slice(0, count + 1)) + BUTTON <= room) count++
  if (count === 0 && actions[0]?.primary) {
    const least = room + titleRoom(spec) - Math.min(TITLE_LEAST, titleRoom(spec))
    if (actionWidth(actions[0]) + BUTTON <= least) count = 1
  }
  if (actions.length === 0) return { shown: [], rest: tucked, more: always }
  // One action and no menu to join it: the ⋯ would take the same room, and a
  // second press, to show the same thing.
  if (count === 0 && actions.length === 1 && !always) {
    return { shown: actions, rest: [], more: false }
  }
  return { shown: actions.slice(0, count), rest: [...actions.slice(count), ...tucked], more: true }
}

/** An action as a row of the ⋯ menu. */
export function asMenuItem(action: TopBarAction, section?: string): MenuItem {
  return {
    label: action.row?.label ?? action.label,
    icon: action.icon,
    shortcut: section ? shortcutOf(action, section) : action.shortcut,
    // One that opens a menu keeps its icon: the tick is inside, on the choice.
    checked: (!action.menu && action.on) || undefined,
    hint: action.row?.hint ?? (action.count ? String(action.count) : undefined),
    danger: action.danger,
    disabled: action.disabled || undefined,
    ...(action.menu ? { items: tidyMenu(action.menu()) } : { run: () => action.run?.() }),
  }
}

/** Is this a bar's main button and a +? Then `C` presses it, and it says so.
 *  A plus is what every app draws for making something new. */
export function startsNew(action: TopBarAction): boolean {
  return !!action.primary && (action.icon ?? 'plus') === 'plus'
}

/** Is this the one filled button of its screen? Making something new is, and
 *  writing a message; anything else that leads a bar -- mark all read, log a
 *  habit -- is drawn neutral, so the eye is not sent to it first. */
export function isFilled(action: TopBarAction): boolean {
  return !action.quiet && (startsNew(action) || (!!action.primary && action.id === 'compose'))
}

/** The row of the shortcut table for what `action` does in `section`: its own
 *  word, or the app and its id. Whether there is such a row is the table's to
 *  say (`key-hints.ts`): most actions have no key. */
export function shortcutOf(action: TopBarAction, section: string): string {
  return action.shortcut ?? `${section}:${action.id}`
}

/** What the ⋯ menu holds: the actions there was no room for, the screen's
 *  own rows, and -- where the search button gave up its room -- finding a
 *  command. */
export function moreMenu(
  spec: TopBarSpec,
  rest: TopBarAction[],
  command: MenuItem | null = null,
): MenuItem[] {
  const named = new Set(told(spec).map((a) => a.label))
  return tidyMenu([
    ...rest.filter((a) => !a.danger).map((a) => asMenuItem(a)),
    SEP,
    ...(spec.more?.() ?? []).filter((row) => row.kind || !named.has(row.label)),
    SEP,
    ...rest.filter((a) => a.danger).map((a) => asMenuItem(a)),
    SEP,
    spec.search === false && command,
  ])
}

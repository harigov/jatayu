// What a tooltip says, and where it goes.
//
// No Svelte and no store, so the rules in docs/plans/consistency.md that are
// easy to get wrong quietly -- a button whose words are already on it says
// nothing, a cut-short title says the whole of it -- are checked by
// `scripts/tooltip.test.mjs`. The host that listens and draws is
// `components/ui/Tooltips.svelte`.

/** What the host read off an element the pointer is resting on. */
export interface TipSource {
  /** Its `title`, as written. */
  title: string
  /** Its `aria-label`. */
  name: string
  /** The words drawn on it, as one line. */
  words: string
  /** Something that is pressed: a button, a link, a tab. */
  control: boolean
  /** Some of its words do not fit where they are drawn. */
  cut: boolean
  /** The keys of what it does, as the shortcut table spells them. */
  keys?: string
}

export interface Tip {
  text: string
  keys?: string
}

const flat = (s: string) => s.replace(/\s+/g, ' ').trim()

/** Are there words on it, rather than an icon, a count or somebody's
 *  initials? Three letters in a row is a word for this purpose. */
export function hasWords(text: string): boolean {
  return /\p{L}{3,}/u.test(text)
}

/**
 * What to say about `source`, or nothing.
 *
 * - An icon says its name.
 * - Words cut short are said whole; words that fit are not repeated.
 * - Anything else its `title` says is said.
 * - A key is shown wherever there is one, with the name of what it does.
 */
export function tipFor(source: TipSource): Tip | null {
  const title = flat(source.title)
  const name = flat(source.name)
  const words = flat(source.words)
  const keys = source.keys || undefined
  const spoken = hasWords(words)

  let text = ''
  if (title && (title !== words || source.cut)) text = title
  else if (!title && source.control && name && !spoken) text = name

  if (text) return { text, keys }
  // Its words are already on it, so only the key is news -- and a key alone
  // reads as nothing, so it goes with the name.
  if (keys && source.control) return { text: name || words, keys }
  return null
}

export interface Box {
  left: number
  top: number
  width: number
  height: number
}

/** Between the element and its tooltip, and from the window's edge. */
export const TIP_GAP = 6
export const TIP_EDGE = 8

/** Wider than this, and the tooltip goes by the pointer: the middle of a
 *  whole row is nowhere near what is being looked at. */
const WIDE = 220

/**
 * Where it goes: under the element and centred on it, above it when there is
 * no room below, and never past the window's edge.
 */
export function placeTip(
  over: Box,
  size: { width: number; height: number },
  viewport: { width: number; height: number },
  pointerX: number | null = null,
): { left: number; top: number } {
  const middle =
    pointerX !== null && over.width > WIDE
      ? Math.min(Math.max(pointerX, over.left), over.left + over.width)
      : over.left + over.width / 2
  const left = Math.max(
    TIP_EDGE,
    Math.min(middle - size.width / 2, viewport.width - size.width - TIP_EDGE),
  )
  const below = over.top + over.height + TIP_GAP
  const above = over.top - TIP_GAP - size.height
  const fits = below + size.height <= viewport.height - TIP_EDGE
  return { left: Math.round(left), top: Math.round(fits || above < TIP_EDGE ? below : above) }
}

// How fast the film moves, in frames at 30 fps. The review of v3 was that the
// pictures moved slightly too fast; these are the numbers that answer it, and
// a scene takes them from here instead of making up its own.
export const PACE = {
  /** The shortest camera move, across a small distance. */
  move: 40,
  /** A camera move that changes what the shot is about. */
  bigMove: 54,
  /** Between the end of one move and the start of the next thing. */
  rest: 15,
  /** A finished state (an answer, a card, a sent message) stays this long, at least. */
  hold: 48,
  /** Something arriving: a card, a window, a panel. */
  arrive: 28,
  /** A caption, from its first word to all of it (what `<Caption>` does by itself). */
  caption: 24,
  /** Typing, characters a second. */
  cps: 12,
} as const

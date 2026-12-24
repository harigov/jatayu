// A shortcut chosen by pressing it: what a key press is called in the words
// the shell reads (`parse` in `crates/jatayu-app/src/hotkey.rs`), and whether
// it can be one. `KeysShortcutRow.svelte` listens; the rules are here, where
// `scripts/shortcut-press.test.mjs` can see them.
//
// What a page is told about a key differs by engine, and three things here are
// because of it:
//
//   * A letter is taken from `keyCode`, which is the letter on the keyboard's
//     own layout -- the one Windows and X11 claim -- and stays a letter with
//     Alt held. A Mac claims a key by where it is, which is `code`.
//   * WebKitGTK does not say `metaKey` of the Super key. It does say that the
//     key itself went down and up, so what is held is remembered.
//   * Fn is not reported at all. The shell listens for that one.

/** What is read of a `KeyboardEvent`. */
export type KeyPress = Pick<
  KeyboardEvent,
  'key' | 'code' | 'keyCode' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'
>

export type Modifier = 'Ctrl' | 'Alt' | 'Shift' | 'Super'

/** In the order they are written, which is the shell's. */
const MODIFIERS: Modifier[] = ['Ctrl', 'Alt', 'Shift', 'Super']

const GLYPHS: Record<Modifier, string> = { Ctrl: '⌃', Alt: '⌥', Shift: '⇧', Super: '⌘' }

/** The modifier a key is, or `null` when it is not one. */
export function modifierOf(e: Pick<KeyPress, 'key' | 'code' | 'shiftKey'>): Modifier | null {
  // Alt with Shift held is called Meta by some X11 layouts. Without Shift it is
  // a keyboard whose Alt and Super were swapped, and means Super.
  if (e.key === 'Meta' && e.shiftKey && /^Alt/.test(e.code)) return 'Alt'
  if (e.key === 'Control' || /^Control/.test(e.code)) return 'Ctrl'
  if (e.key === 'Shift' || /^Shift/.test(e.code)) return 'Shift'
  if (/^(Meta|Super|OS|Hyper)$/.test(e.key) || /^(Meta|OS)(Left|Right)$/.test(e.code)) {
    return 'Super'
  }
  if (e.key === 'Alt' || (e.key !== 'AltGraph' && /^Alt/.test(e.code))) return 'Alt'
  return null
}

/** Keys called by their `code`, besides letters, digits and F-keys. */
const NAMED = new Set([
  'Space',
  'Enter',
  'Tab',
  'Backspace',
  'Delete',
  'Insert',
  'Home',
  'End',
  'PageUp',
  'PageDown',
  'ArrowUp',
  'ArrowDown',
  'ArrowLeft',
  'ArrowRight',
  'Minus',
  'Equal',
  'BracketLeft',
  'BracketRight',
  'Backslash',
  'Semicolon',
  'Quote',
  'Backquote',
  'Comma',
  'Period',
  'Slash',
  'Pause',
  'PrintScreen',
  'Escape',
  'NumpadAdd',
  'NumpadDecimal',
  'NumpadDivide',
  'NumpadEnter',
  'NumpadEqual',
  'NumpadMultiply',
  'NumpadSubtract',
])

const F_KEY = /^F([1-9]|1\d|2[0-4])$/

/** The key itself, without what is held with it, or `null` for one that cannot be claimed. */
export function keyNameOf(e: KeyPress, mac: boolean): string | null {
  if (F_KEY.test(e.code)) return e.code
  if (F_KEY.test(e.key)) return e.key
  if (!mac && e.keyCode >= 65 && e.keyCode <= 90) return String.fromCharCode(e.keyCode)
  const letter = /^Key([A-Z])$/.exec(e.code)
  if (letter) return letter[1]!
  const digit = /^Digit(\d)$/.exec(e.code)
  if (digit) return digit[1]!
  if (/^Numpad\d$/.test(e.code) || NAMED.has(e.code)) return e.code
  return null
}

/** What a press comes to while a shortcut is being recorded. */
export type Recorded =
  /** A whole shortcut, in the shell's words. */
  | { type: 'shortcut'; accelerator: string }
  /** Only modifiers so far: what to show. */
  | { type: 'held'; modifiers: Modifier[] }
  /** Escape, or Tab on its own, which goes on to the next control. */
  | { type: 'cancel'; tab: boolean }
  /** It cannot be one, and why. */
  | { type: 'refused'; why: string }

/** Follows the keys that are down while a shortcut is recorded. */
export class ShortcutPresses {
  #mac: boolean
  /** Which modifier each key that is down was when it went down. */
  #held = new Map<string, Modifier>()

  constructor(mac: boolean) {
    this.#mac = mac
  }

  #modifiers(e: KeyPress): Modifier[] {
    const said: Record<Modifier, boolean> = {
      Ctrl: e.ctrlKey,
      Alt: e.altKey,
      Shift: e.shiftKey,
      Super: e.metaKey,
    }
    const held = new Set(this.#held.values())
    return MODIFIERS.filter((m) => said[m] || held.has(m))
  }

  down(e: KeyPress): Recorded {
    const modifier = modifierOf(e)
    if (modifier) {
      this.#held.set(e.code || e.key, modifier)
      return { type: 'held', modifiers: this.#modifiers(e) }
    }
    const modifiers = this.#modifiers(e)
    if (modifiers.length === 0 && (e.key === 'Escape' || e.key === 'Tab')) {
      return { type: 'cancel', tab: e.key === 'Tab' }
    }
    const key = keyNameOf(e, this.#mac)
    if (key === null) return { type: 'refused', why: 'That key can’t be a shortcut.' }
    // Shift alone does not count: Shift and A is how a capital A is typed.
    if (!modifiers.some((m) => m !== 'Shift') && !F_KEY.test(key)) {
      return {
        type: 'refused',
        why: `Hold ${this.#mac ? 'Control, Option or Command' : 'Ctrl, Alt or Super'} with it, or use a function key (F1 to F12).`,
      }
    }
    return { type: 'shortcut', accelerator: [...modifiers, key].join('+') }
  }

  /** What is still held once a key is let go. */
  up(e: KeyPress): Modifier[] {
    const name = e.code || e.key
    const modifier = this.#held.get(name) ?? modifierOf(e)
    this.#held.delete(name)
    // Its own flag may still be up in the very event that lets it go.
    return this.#modifiers(e).filter((m) => m !== modifier)
  }
}

/** Modifiers held so far, as the platform writes them: `Ctrl+Alt+`, `⌃⌥`. */
export function writtenModifiers(modifiers: Modifier[], mac: boolean): string {
  return mac ? modifiers.map((m) => GLYPHS[m]).join('') : modifiers.map((m) => `${m}+`).join('')
}

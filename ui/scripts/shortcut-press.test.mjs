// `lib/shell/shortcut-press.ts`: what a key press is called when a shortcut is
// chosen by pressing it. The names have to be ones the shell reads, and the
// differences between engines are only seen on the machine that has them.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const {
  modules: [press],
  close,
} = await load(['/src/lib/shell/shortcut-press.ts'])
const { ShortcutPresses, keyNameOf, modifierOf, writtenModifiers } = press

const key = (code, key, more = {}) => ({
  code,
  key,
  keyCode: 0,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...more,
})
const letter = (code, char, more = {}) =>
  key(code, char, { keyCode: char.toUpperCase().charCodeAt(0), ...more })

// ── A whole shortcut, its modifiers in the shell's order ─────────────────
{
  const on = new ShortcutPresses(false)
  const down = (e) => on.down(e)
  assert.deepEqual(down(key('AltLeft', 'Alt', { altKey: true })), {
    type: 'held',
    modifiers: ['Alt'],
  })
  assert.deepEqual(down(key('ControlLeft', 'Control', { altKey: true, ctrlKey: true })), {
    type: 'held',
    modifiers: ['Ctrl', 'Alt'],
  })
  const held = { altKey: true, ctrlKey: true }
  assert.deepEqual(down(letter('KeyM', 'm', held)), {
    type: 'shortcut',
    accelerator: 'Ctrl+Alt+M',
  })
  assert.deepEqual(down(key('Space', ' ', held)), {
    type: 'shortcut',
    accelerator: 'Ctrl+Alt+Space',
  })
}

// ── Super where the engine never says `metaKey` ──────────────────────────
{
  const on = new ShortcutPresses(false)
  assert.deepEqual(on.down(key('MetaLeft', 'Super')), { type: 'held', modifiers: ['Super'] })
  assert.equal(on.down(letter('KeyW', 'w')).accelerator, 'Super+W')
  assert.deepEqual(on.up(key('MetaLeft', 'Super')), [])
  assert.equal(on.down(letter('KeyW', 'w')).type, 'refused', 'let go, it is a bare letter')
}

// ── The letter of the layout, except on a Mac ────────────────────────────
{
  // The key marked A on a French keyboard, where Q is on an American one.
  const french = key('KeyQ', 'a', { keyCode: 65, ctrlKey: true })
  assert.equal(keyNameOf(french, false), 'A')
  assert.equal(keyNameOf(french, true), 'Q')
  // Option changes what a letter types on a Mac, not which key it is.
  assert.equal(keyNameOf(key('KeyO', 'ø', { altKey: true }), true), 'O')
  // A layout with no Latin letters may say no key code.
  assert.equal(keyNameOf(key('KeyF', 'а'), false), 'F')
}

// ── Keys that need nothing held, and those that do ───────────────────────
{
  const on = new ShortcutPresses(false)
  assert.equal(on.down(key('F9', 'F9')).accelerator, 'F9')
  assert.equal(on.down(key('F24', 'F24')).accelerator, 'F24')
  for (const e of [
    letter('KeyA', 'a'),
    letter('KeyA', 'A', { shiftKey: true }),
    key('Digit5', '5'),
    key('Space', ' '),
  ]) {
    const got = on.down(e)
    assert.equal(got.type, 'refused', e.key)
    assert.match(got.why, /Ctrl, Alt or Super/)
  }
  assert.match(new ShortcutPresses(true).down(key('Space', ' ')).why, /Command/)
  assert.equal(on.down(key('Digit5', '5', { ctrlKey: true })).accelerator, 'Ctrl+5')
  assert.equal(on.down(key('Numpad5', '5', { ctrlKey: true })).accelerator, 'Ctrl+Numpad5')
  assert.equal(on.down(key('Comma', ',', { altKey: true })).accelerator, 'Alt+Comma')
  assert.equal(on.down(key('IntlRo', '\\', { altKey: true })).type, 'refused')
}

// ── The way out ──────────────────────────────────────────────────────────
{
  const on = new ShortcutPresses(false)
  assert.deepEqual(on.down(key('Escape', 'Escape')), { type: 'cancel', tab: false })
  assert.deepEqual(on.down(key('Tab', 'Tab')), { type: 'cancel', tab: true })
  assert.equal(on.down(key('Escape', 'Escape', { ctrlKey: true })).accelerator, 'Ctrl+Escape')
}

// ── What is still held, and how it is written ────────────────────────────
{
  const on = new ShortcutPresses(false)
  on.down(key('ControlLeft', 'Control', { ctrlKey: true }))
  on.down(key('ShiftLeft', 'Shift', { ctrlKey: true, shiftKey: true }))
  // Chrome's flag is already down when a key is let go; WebKit's is not.
  assert.deepEqual(on.up(key('ShiftLeft', 'Shift', { ctrlKey: true, shiftKey: true })), ['Ctrl'])
  assert.deepEqual(on.up(key('ControlLeft', 'Control')), [])
  assert.equal(writtenModifiers(['Ctrl', 'Alt'], false), 'Ctrl+Alt+')
  assert.equal(writtenModifiers(['Ctrl', 'Super'], true), '⌃⌘')
  assert.equal(modifierOf(key('AltRight', 'AltGraph')), null, 'AltGr types letters')
}

// ── Alt under another name ───────────────────────────────────────────────
{
  const on = new ShortcutPresses(false)
  on.down(key('ShiftLeft', 'Shift', { shiftKey: true }))
  // Some X11 layouts call Alt "Meta" while Shift is held.
  on.down(key('AltLeft', 'Meta', { shiftKey: true, altKey: true }))
  assert.equal(
    on.down(key('KeyW', 'W', { shiftKey: true, altKey: true })).accelerator,
    'Alt+Shift+W',
  )
  // Let go of in the order that gives it its own name back.
  on.up(key('ShiftLeft', 'Shift', { altKey: true }))
  assert.deepEqual(on.up(key('AltLeft', 'Alt')), [])
  assert.equal(modifierOf(key('AltLeft', 'Meta')), 'Super', 'Alt and Super swapped')
}

await close()
console.log('shortcut-press: all good')

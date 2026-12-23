// That the editor still answers the keys the help sheet says it does.
//
// `lib/editor-keys.ts` is a list for people to read: TipTap answers the keys
// itself, and a new version of it that moved one would leave the sheet and the
// toolbar's tooltips telling everybody the old one. So each is looked for in
// the shortcuts the editor's own extensions register. The link's and Escape
// belong to this application's components, and are looked for there.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { getExtensionField } from '@tiptap/core'
import Blockquote from '@tiptap/extension-blockquote'
import Bold from '@tiptap/extension-bold'
import Code from '@tiptap/extension-code'
import Heading from '@tiptap/extension-heading'
import Highlight from '@tiptap/extension-highlight'
import Italic from '@tiptap/extension-italic'
import { BulletList, OrderedList, TaskList } from '@tiptap/extension-list'
import Strike from '@tiptap/extension-strike'
import Underline from '@tiptap/extension-underline'
import { UndoRedo } from '@tiptap/extensions'
import { load } from './harness.mjs'

const { modules, close } = await load(['/src/lib/editor-keys.ts', '/src/lib/keys.ts'])
const [{ EDITOR_KEYS }, { sequence }] = modules

const THEIRS = {
  'write:bold': Bold,
  'write:italic': Italic,
  'write:underline': Underline,
  'write:strike': Strike,
  'write:highlight': Highlight,
  'write:heading': Heading,
  'write:quote': Blockquote,
  'write:code': Code,
  'write:numbers': OrderedList,
  'write:bullets': BulletList,
  'write:checklist': TaskList,
  'write:undo': UndoRedo,
  'write:redo': UndoRedo,
}

const OURS = {
  'write:link': ['Toolbar.svelte', /'u' || !e\.shiftKey/],
  'write:leave': ['RichText.svelte', /'Escape'/],
  'write:send': ['Sheet.svelte', /'Enter'/],
}

for (const { id, keys } of EDITOR_KEYS) {
  if (OURS[id]) {
    const [file, there] = OURS[id]
    const source = readFileSync(new URL(`../src/components/${file}`, import.meta.url), 'utf8')
    assert.match(source, there, `${id}: ${file} no longer answers ${keys}`)
    continue
  }
  const extension = THEIRS[id]
  assert.ok(extension, `${id} is in the list and nothing says who answers it`)
  const shortcuts = getExtensionField(extension, 'addKeyboardShortcuts', {
    name: extension.name,
    options: extension.options,
    editor: {},
  })()
  // Theirs are spelled "Mod-Shift-s"; the table's, "mod+shift+s".
  const held = Object.keys(shortcuts).map((k) => sequence(k.replace(/-(?=.)/g, '+'))[0])
  for (const key of keys)
    assert.ok(held.includes(sequence(key)[0]), `${id}: ${key} is not one of ${held.join(', ')}`)
}

console.log('editor-keys: ok')
await close()

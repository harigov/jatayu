// The keys of the text editor, for the help sheet and the toolbar's tooltips.
//
// They are not rows of `shortcuts.svelte.ts`: the editor answers them itself,
// with the caret in it, before the window sees the press. Most are TipTap's
// own; the link's is `Toolbar.svelte`'s and Escape is `RichText.svelte`'s.
// `scripts/editor-keys.test.mjs` reads the
// editor's extensions and fails when one here is no longer theirs.

export interface EditorKey {
  /** What a button names it by, as `data-shortcut`. */
  id: string
  label: string
  /** As the shortcut table spells them. */
  keys: string[]
}

export const EDITOR_KEYS: EditorKey[] = [
  { id: 'write:bold', label: 'Bold', keys: ['mod+b'] },
  { id: 'write:italic', label: 'Italic', keys: ['mod+i'] },
  { id: 'write:underline', label: 'Underline', keys: ['mod+u'] },
  { id: 'write:strike', label: 'Strikethrough', keys: ['mod+shift+s'] },
  { id: 'write:highlight', label: 'Highlight', keys: ['mod+shift+h'] },
  { id: 'write:heading', label: 'Heading', keys: ['mod+alt+2'] },
  { id: 'write:quote', label: 'Quote', keys: ['mod+shift+b'] },
  { id: 'write:code', label: 'Code', keys: ['mod+e'] },
  // Slack's. Ctrl/Cmd K, which others use, finds a command here, wherever
  // the caret is.
  { id: 'write:link', label: 'Link', keys: ['mod+shift+u'] },
  { id: 'write:numbers', label: 'Numbered list', keys: ['mod+shift+7'] },
  { id: 'write:bullets', label: 'Bullet list', keys: ['mod+shift+8'] },
  { id: 'write:checklist', label: 'Checklist', keys: ['mod+shift+9'] },
  { id: 'write:undo', label: 'Undo', keys: ['mod+z'] },
  { id: 'write:redo', label: 'Redo', keys: ['mod+shift+z'] },
  { id: 'write:leave', label: 'Stop writing, so single keys work', keys: ['Escape'] },
  { id: 'write:send', label: 'Send, save or add what is written', keys: ['mod+Enter'] },
]

/**
 * Keys a screen answers itself, only while it has the keyboard: a file open over
 * the window, the senders waiting to be let in, a row of Up Next. Not in the
 * help sheet, which lists what works from anywhere in an app; here so that a
 * button's tooltip can show them, by the name in its `data-shortcut`.
 */
export const SCREEN_KEYS: Record<string, string> = {
  'mail:screener-allow': 'a',
  'mail:screener-block': 'b',
  'mail:write-ai': 'mod+g',
  'viewer:previous': 'ArrowLeft',
  'viewer:next': 'ArrowRight',
  'viewer:read': 'r',
  'viewer:info': 'i',
  'viewer:play': 'Space',
  'upnext:up': 'alt+ArrowUp',
  'upnext:down': 'alt+ArrowDown',
  'assistant:stop': 'Escape',
}

// A stored document this copy of the editor cannot hold whole.
//
// A note or an entry may have been written by a newer copy, with a kind of
// block, a mark or an attribute this one has no place for. ProseMirror either
// refuses such a document, and the editor shows an empty one in its place, or
// it drops the part it does not know without a word. Either would be saved
// over the original. So a document is looked over before it is shown, and one
// that would lose something is shown as its words alone, not to be typed in
// or saved.
//
// No DOM in here, so `scripts/unknown-parts.test.mjs` can check it.

import type { Schema } from '@tiptap/pm/model'

/** A node of a stored document, as far as it is read here. */
interface Stored {
  type?: unknown
  attrs?: Record<string, unknown> | null
  content?: unknown
  marks?: unknown
  text?: unknown
}

export interface UnknownPart {
  kind: 'node' | 'mark' | 'attribute'
  /** The type's name, or `type.attribute`. */
  name: string
}

/** The first of `given` that has a value and no place in `declared`. */
function extra(declared: object | undefined, given: Stored['attrs']): string | undefined {
  return Object.keys(given ?? {}).find(
    (name) => given![name] != null && !Object.hasOwn(declared ?? {}, name),
  )
}

/**
 * The first node type, mark type or attribute in `json` that `schema` does not
 * have, in the order they are written, or `null` when it has them all. An
 * attribute that is null or undefined says nothing and does not count.
 *
 * Names only. Which marks may share a run of text, and what a node may hold,
 * are not asked: documents already stored have `code` sharing with others.
 */
export function unknownParts(schema: Schema, json: unknown): UnknownPart | null {
  const waiting: unknown[] = [json]
  while (waiting.length > 0) {
    const node = waiting.pop() as Stored | null
    if (!node || typeof node !== 'object') continue
    const type = String(node.type)
    if (!Object.hasOwn(schema.nodes, type)) return { kind: 'node', name: type }
    const attr = extra(schema.nodes[type]!.spec.attrs, node.attrs)
    if (attr) return { kind: 'attribute', name: `${type}.${attr}` }
    for (const mark of Array.isArray(node.marks) ? (node.marks as Stored[]) : []) {
      const name = String(mark?.type)
      if (!Object.hasOwn(schema.marks, name)) return { kind: 'mark', name }
      const markAttr = extra(schema.marks[name]!.spec.attrs, mark.attrs)
      if (markAttr) return { kind: 'attribute', name: `${name}.${markAttr}` }
    }
    if (Array.isArray(node.content)) {
      // Last in first, so that they come off in the order they were written.
      for (let i = node.content.length - 1; i >= 0; i--) waiting.push(node.content[i])
    }
  }
  return null
}

/**
 * `node` without its empty text nodes, which hold nothing and which
 * ProseMirror refuses a whole document over. The same object when it has none.
 */
function withoutEmptyText(node: Stored): Stored {
  if (!Array.isArray(node.content)) return node
  let changed = false
  const content: unknown[] = []
  for (const child of node.content as (Stored | null)[]) {
    if (child?.type === 'text' && child.text === '') {
      changed = true
      continue
    }
    const next = child && typeof child === 'object' ? withoutEmptyText(child) : child
    if (next !== child) changed = true
    content.push(next)
  }
  return changed ? { ...node, content } : node
}

/** The words of `json` as plain paragraphs, one for each line of it. */
function plainDocument(json: unknown) {
  const lines: string[] = []
  let line = ''
  const end = () => {
    lines.push(...line.split('\n').filter(Boolean))
    line = ''
  }
  /** Marks on the stack where a block's own words stop. */
  const END = Symbol('end')
  const waiting: unknown[] = [json]
  while (waiting.length > 0) {
    const next = waiting.pop()
    if (next === END) {
      end()
      continue
    }
    if (!next || typeof next !== 'object') continue
    const node = next as Stored
    if (node.type === 'text') {
      if (typeof node.text === 'string') line += node.text
    } else if (node.type === 'hardBreak') {
      end()
    } else if (Array.isArray(node.content)) {
      end()
      waiting.push(END)
      for (let i = node.content.length - 1; i >= 0; i--) waiting.push(node.content[i])
    } else {
      // A picture's caption, or what else a thing with no text is called by.
      const attrs: Record<string, unknown> = node.attrs ?? {}
      const said = [attrs.caption, attrs.filename, attrs.label].find(
        (s): s is string => typeof s === 'string' && s !== '',
      )
      if (node.type === 'media') end()
      line += said ?? ''
      if (node.type === 'media') end()
    }
  }
  end()
  return {
    type: 'doc',
    content: lines.length
      ? lines.map((text) => ({ type: 'paragraph', content: [{ type: 'text', text }] }))
      : [{ type: 'paragraph' }],
  }
}

export interface Opened {
  /** What to hand the editor. */
  content: unknown
  /** Whether that is the whole document, and so may be typed in and saved. */
  whole: boolean
}

/**
 * The stored document `body`, ready for an editor of `schema`: itself, or its
 * words alone when the editor cannot hold all of it.
 */
export function openDocument(schema: Schema, body: unknown): Opened {
  // No document at all is an empty one, as the editor takes it.
  if (!body || typeof body !== 'object') return { content: body, whole: true }
  const stored = withoutEmptyText(body as Stored)
  if (!unknownParts(schema, stored)) {
    try {
      return { content: schema.nodeFromJSON(stored), whole: true }
    } catch {
      // Known names in a shape this editor cannot read: shown as words.
    }
  }
  return { content: plainDocument(stored), whole: false }
}

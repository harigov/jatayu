// A note, written as the message Mail's editor takes.
//
// Mail's editor keeps a line to a `<p>` and a gap between paragraphs as an
// empty `<p></p>` (`compose::editor_lines` in `jatayu-mail`), where a note
// keeps a paragraph to a block and spaces blocks apart itself. So each block
// here becomes its lines, with one empty line between blocks. The editor
// has no headings, so a heading is a bold line; it has lists, quotes, code,
// rules and tables, and keeps those as they are. A box to tick is a line
// beginning "☐" or "☑".
//
// What a message cannot hold is left out: a file kept in the Files app (the
// note holds only its address, not its bytes), highlighting, anything this
// does not know. Pictures and other files stored with the note travel as the
// message's attachments, the pictures also placed where they stood.
//
// Pure, so that `scripts/note-mail.test.mjs` can load it by itself.

import type { DraftAttachment, RichDoc } from '../types'

interface Node {
  type?: string
  attrs?: Record<string, unknown>
  content?: Node[]
  marks?: { type: string; attrs?: Record<string, unknown> }[]
  text?: string
}

/** What the editor's link accepts; anything else is left as plain text. */
const LINKS = /^(https?:|mailto:)/i

/** A step of indentation, in a form the editor does not trim. */
const INDENT = '&nbsp;&nbsp;&nbsp;&nbsp;'

export function escapeText(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

export interface NoteMail {
  /** The body, in the editor's lines. */
  html: string
  /** The note's own pictures and files, each once. Pictures are in `html` too. */
  attachments: DraftAttachment[]
  /** Files kept in the Files app that the message could not carry. */
  left: number
}

/** A node's attribute as text; empty when it is not any. */
const attr = (node: Node, name: string): string => {
  const value = node.attrs?.[name]
  return typeof value === 'string' ? value : ''
}

const text = (node: Node) => escapeText(node.text ?? '')

/** Inline content, marks and all. */
function inline(nodes: Node[] | undefined): string {
  let out = ''
  for (const node of nodes ?? []) {
    if (node.type === 'hardBreak') {
      out += '<br>'
      continue
    }
    if (node.type !== 'text') {
      out += inline(node.content)
      continue
    }
    let html = text(node)
    const has = (type: string) => node.marks?.find((m) => m.type === type)
    if (has('code')) html = `<code>${html}</code>`
    if (has('strike')) html = `<s>${html}</s>`
    if (has('underline')) html = `<u>${html}</u>`
    if (has('italic')) html = `<em>${html}</em>`
    if (has('bold')) html = `<strong>${html}</strong>`
    const link = has('link')
    const href = link?.attrs?.href
    if (typeof href === 'string' && LINKS.test(href.trim())) {
      html = `<a href="${escapeText(href.trim())}">${html}</a>`
    }
    out += html
  }
  return out
}

const isImage = (node: Node) =>
  node.attrs?.kind === 'image' || attr(node, 'mime').startsWith('image/')

class Writer {
  attachments = new Map<string, DraftAttachment>()
  left = 0

  /** A block's lines, with no gap above or below. */
  block(node: Node, depth = 0): string {
    const indent = INDENT.repeat(depth)
    switch (node.type) {
      case 'paragraph':
        return `<p>${indent}${inline(node.content)}</p>`
      case 'heading':
        return `<p>${indent}<strong>${inline(node.content)}</strong></p>`
      case 'codeBlock':
        return `<pre><code>${escapeText((node.content ?? []).map((n) => n.text ?? '').join(''))}</code></pre>`
      case 'horizontalRule':
        return '<hr>'
      case 'blockquote':
        return `<blockquote>${this.blocks(node.content)}</blockquote>`
      case 'bulletList':
        return `<ul>${(node.content ?? []).map((i) => this.item(i)).join('')}</ul>`
      case 'orderedList': {
        const start = Number(node.attrs?.start ?? 1)
        const attr = Number.isFinite(start) && start !== 1 ? ` start="${start}"` : ''
        return `<ol${attr}>${(node.content ?? []).map((i) => this.item(i)).join('')}</ol>`
      }
      case 'taskList':
        return (node.content ?? []).map((i) => this.task(i, depth)).join('')
      case 'table':
        return this.table(node)
      case 'media':
        return this.media(node)
      default:
        // Something this does not know: whatever text is inside it.
        return node.content?.some((n) => n.type === 'text') ? `<p>${inline(node.content)}</p>` : ''
    }
  }

  /** Blocks one below another, a gap between each but after a heading. */
  blocks(nodes: Node[] | undefined, depth = 0): string {
    let out = ''
    let before: string | undefined
    for (const node of nodes ?? []) {
      const html = this.block(node, depth)
      if (!html) continue
      if (before !== undefined && before !== 'heading') out += '<p></p>'
      out += html
      before = node.type
    }
    return out
  }

  item(node: Node): string {
    // The text of an item is its own lines; a list inside it nests. The gap
    // between blocks is not wanted inside a list.
    return `<li>${(node.content ?? []).map((n) => this.block(n)).join('')}</li>`
  }

  task(node: Node, depth: number): string {
    const box = node.attrs?.checked ? '☑' : '☐'
    const indent = INDENT.repeat(depth)
    let out = ''
    let first = true
    for (const child of node.content ?? []) {
      if (child.type === 'paragraph' || child.type === 'heading') {
        out += `<p>${first ? indent + box + ' ' : indent + INDENT}${inline(child.content)}</p>`
        first = false
      } else {
        out += this.block(child, depth + 1)
      }
    }
    return first ? `<p>${indent}${box}</p>${out}` : out
  }

  table(node: Node): string {
    const rows = (node.content ?? []).map((row) => {
      const cells = (row.content ?? []).map((cell) => {
        const tag = cell.type === 'tableHeader' ? 'th' : 'td'
        const lines = (cell.content ?? []).map((n) => this.block(n)).join('') || '<p></p>'
        return `<${tag}>${lines}</${tag}>`
      })
      return `<tr>${cells.join('')}</tr>`
    })
    return `<table><tbody>${rows.join('')}</tbody></table>`
  }

  media(node: Node): string {
    const blob = attr(node, 'blob')
    if (!blob) {
      this.left += 1
      return ''
    }
    const mime = attr(node, 'mime') || 'application/octet-stream'
    const filename = attr(node, 'filename') || (isImage(node) ? 'picture' : 'file')
    this.attachments.set(blob, { blob, filename, mimeType: mime })
    if (!isImage(node)) return ''
    return (
      `<p><img data-blob="${escapeText(blob)}" data-mime="${escapeText(mime)}" ` +
      `alt="${escapeText(filename)}"></p>`
    )
  }
}

/** The message a note makes: its lines, and what goes with it. */
export function noteMail(doc: RichDoc | null | undefined): NoteMail {
  const writer = new Writer()
  const html = writer.blocks((doc?.content ?? []) as Node[])
  return { html, attachments: [...writer.attachments.values()], left: writer.left }
}

/** The note's body as the editor's lines, nothing else. */
export function noteToMailHtml(doc: RichDoc | null | undefined): string {
  return noteMail(doc).html
}

/** The subject: the title, else the first line, else "Note". */
export function noteSubject(title: string, doc: RichDoc | null | undefined): string {
  const named = title.trim()
  if (named) return named
  const first = firstLine(doc?.content as Node[] | undefined)
  return first.length > 80 ? first.slice(0, 79).trimEnd() + '…' : first || 'Note'
}

function firstLine(nodes: Node[] | undefined): string {
  for (const node of nodes ?? []) {
    const line =
      node.type === 'text'
        ? (node.text ?? '')
        : node.type === 'media'
          ? ''
          : firstLine(node.content)
    if (line.trim()) return line.trim().split('\n')[0]!
  }
  return ''
}

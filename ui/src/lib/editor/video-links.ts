// A video in a note or a journal entry: a link to one, on a line of its own,
// with its player drawn underneath.
//
// Drawn, not stored. The document keeps the link the person wrote and nothing
// else, so it reads the same in Markdown, in an export, to the assistant and
// on a device that has not been updated -- where a kind of block it did not
// know would open as an empty note, and be saved as one.

import { Extension } from '@tiptap/core'
import type { Node } from '@tiptap/pm/model'
import { Plugin, PluginKey } from '@tiptap/pm/state'
import { Decoration, DecorationSet } from '@tiptap/pm/view'
import { videoAt, type VideoAt } from '../video/youtube'

export interface VideoLinksOptions {
  /** Draw the player for `at` in `host`, and answer how to take it away.
   *  Supplied by the editor, which owns the parts it is drawn with. */
  draw: (host: HTMLElement, at: VideoAt, title: string) => () => void
}

/** A line that is a video, and the words it was linked by. */
export interface VideoLine {
  at: VideoAt
  title: string
}

/** What a paragraph comes to. Documents are made of parts that never change,
 *  so each is looked at once and not at every keypress. */
const seen = new WeakMap<Node, VideoLine | null>()

/** The video `line` is, when a link to one is all there is on it. */
export function videoLine(line: Node): VideoLine | null {
  const before = seen.get(line)
  if (before !== undefined) return before
  const found = lookAt(line)
  seen.set(line, found)
  return found
}

function lookAt(line: Node): VideoLine | null {
  if (line.type.name !== 'paragraph' || line.childCount === 0) return null
  const text = line.textContent.trim()
  const hrefs = new Set<string>()
  let bare = false
  for (let i = 0; i < line.childCount; i++) {
    const child = line.child(i)
    if (!child.isText) return null
    if (!child.text?.trim()) continue
    const href = child.marks.find((m) => m.type.name === 'link')?.attrs.href as string | undefined
    if (href) hrefs.add(href)
    else bare = true
  }
  // An address nobody has made a link of is one all the same.
  const address = hrefs.size === 1 && !bare ? [...hrefs][0]! : hrefs.size === 0 ? text : ''
  const at = videoAt(address)
  return at && { at, title: /^https?:/i.test(text) ? '' : text }
}

function players(doc: Node, draw: VideoLinksOptions['draw']): DecorationSet {
  const found: Decoration[] = []
  /** How often each video has been met, so that one linked twice has two
   *  players and each keeps its own through an edit. */
  const times = new Map<string, number>()
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true
    const line = videoLine(node)
    if (line) {
      const { at, title } = line
      const name = `${at.id} ${at.start ?? 0} ${title}`
      const nth = times.get(name) ?? 0
      times.set(name, nth + 1)
      const gone = new WeakMap<globalThis.Node, () => void>()
      found.push(
        Decoration.widget(
          pos + node.nodeSize,
          () => {
            const host = document.createElement('div')
            host.className = 'ed-video'
            host.contentEditable = 'false'
            gone.set(host, draw(host, at, title))
            return host
          },
          {
            // The same key is the same player, left as it is: a video goes on
            // playing while somebody writes about it.
            key: `video ${name} ${nth}`,
            side: -1,
            ignoreSelection: true,
            // Its buttons are its own, and not places to put the caret.
            stopEvent: () => true,
            destroy: (host) => gone.get(host)?.(),
          },
        ),
      )
    }
    return false
  })
  return DecorationSet.create(doc, found)
}

export const VideoLinks = Extension.create<VideoLinksOptions>({
  name: 'videoLinks',

  addOptions() {
    return { draw: () => () => {} }
  },

  addProseMirrorPlugins() {
    const { draw } = this.options
    const key = new PluginKey<DecorationSet>('videoLinks')
    return [
      new Plugin<DecorationSet>({
        key,
        state: {
          init: (_, { doc }) => players(doc, draw),
          apply: (tr, now) => (tr.docChanged ? players(tr.doc, draw) : now),
        },
        props: { decorations: (state) => key.getState(state) },
      }),
    ]
  },
})

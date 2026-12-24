// An episode's show notes as the player draws them: paragraphs, headings and
// list items made of words, links and times to jump to.
//
// The Feed's own pane draws the notes as the document they came as, in a frame
// that can run nothing and tell this window nothing -- which is right for
// markup somebody else wrote, and no use to the player: a time in the notes
// ("12:40 The interview") should go there when it is pressed, and a frame that
// can say nothing cannot say that. So nothing of theirs is drawn here. The
// words are read out of the document, and what is on screen is this app's own
// elements with those words as text: no markup of the notes' reaches the page,
// whatever is in it, and a link is one only when it goes to a web address.

/** A stretch of words, all to be drawn alike. */
export interface Run {
  text: string
  /** The web address the words go to when pressed. */
  href?: string
  /** The moment of the episode the words name, in milliseconds. */
  at?: number
  strong?: boolean
}

export interface Block {
  kind: 'text' | 'heading' | 'item'
  /** What stands before a list's item: a bullet, or its number. */
  mark?: string
  /** How many lists an item is inside, from 1. */
  depth?: number
  runs: Run[]
}

/** What is read of a DOM node, so the rules can be tried without a browser. */
export interface NodeLike {
  nodeType: number
  nodeName: string
  nodeValue: string | null
  childNodes: ArrayLike<NodeLike>
  getAttribute?: (name: string) => string | null
}

const ELEMENT = 1
const TEXT = 3

/** What has no words to read, or none meant to be. */
const SILENT = new Set(
  'SCRIPT STYLE HEAD TITLE TEMPLATE NOSCRIPT IFRAME OBJECT SVG CANVAS AUDIO VIDEO FORM'.split(' '),
)
const HEADINGS = /^H[1-6]$/
const BLOCKS = new Set(
  (
    'P DIV SECTION ARTICLE HEADER FOOTER MAIN ASIDE BLOCKQUOTE PRE UL OL LI DL DT DD TABLE TR ' +
    'HR FIGURE FIGCAPTION ADDRESS H1 H2 H3 H4 H5 H6'
  ).split(' '),
)

/**
 * A time as notes write one: 4:05, 04:05, 1:02:03. Not a part of a longer run
 * of figures, and not a time of day.
 */
const TIME =
  /(?<![\d:.,/-])(?:(\d{1,2}):([0-5]\d)|(\d{1,3})):([0-5]\d)(?![\d:]|[.,]\d|\s*(?:[ap]\.?m\b))/gi
const ADDRESS = /\bhttps?:\/\/[^\s<>"'“”]+/gi

/** The address a `mailto:` link writes to: no link here opens one, so it is said. */
function mailAddress(href: string | null | undefined): string | undefined {
  const at = /^\s*mailto:([^?\s]+)/i.exec(href ?? '')?.[1]
  try {
    return at && decodeURIComponent(at)
  } catch {
    return at
  }
}

/** `href` where it is one the player opens, or `undefined`. */
export function safeHref(href: string | null | undefined): string | undefined {
  try {
    const url = new URL((href ?? '').trim())
    return ['http:', 'https:'].includes(url.protocol) ? url.href : undefined
  } catch {
    return undefined
  }
}

/** The moments named in `text`, none past `lengthMs` when that is known. */
function timesIn(text: string, lengthMs: number): { from: number; to: number; at: number }[] {
  const found = []
  for (const match of text.matchAll(TIME)) {
    const [hours, minutes, seconds] =
      match[1] !== undefined ? [match[1], match[2], match[4]] : ['0', match[3], match[4]]
    const at = (Number(hours) * 3600 + Number(minutes) * 60 + Number(seconds)) * 1000
    if (lengthMs > 0 && at >= lengthMs) continue
    found.push({ from: match.index, to: match.index + match[0].length, at })
  }
  return found
}

/** Words as runs: the times and the addresses written out in them, and what is between. */
function runsOf(text: string, base: Omit<Run, 'text'>, lengthMs: number): Run[] {
  const parts: { from: number; to: number; run: Partial<Run> }[] = []
  if (base.href === undefined) {
    for (const match of text.matchAll(ADDRESS)) {
      // What ends the sentence is not a part of the address.
      const address = match[0].replace(/[.,;:!?)\]]+$/, '')
      const href = safeHref(address)
      if (href) parts.push({ from: match.index, to: match.index + address.length, run: { href } })
    }
  }
  for (const { from, to, at } of timesIn(text, lengthMs)) {
    if (!parts.some((p) => from < p.to && to > p.from)) parts.push({ from, to, run: { at } })
  }
  parts.sort((a, b) => a.from - b.from)
  const runs: Run[] = []
  let done = 0
  for (const part of parts) {
    if (part.from > done) runs.push({ ...base, text: text.slice(done, part.from) })
    const { href: _, ...rest } = base
    // A time that is itself a link -- to the same moment on another site --
    // goes there here instead.
    runs.push({
      ...(part.run.at !== undefined ? rest : base),
      ...part.run,
      text: text.slice(part.from, part.to),
    })
    done = part.to
  }
  if (done < text.length) runs.push({ ...base, text: text.slice(done) })
  return runs
}

/** The show notes under `root`, for an episode `lengthMs` long (0 when unknown). */
export function notesFrom(root: NodeLike, lengthMs = 0): Block[] {
  const blocks: Block[] = []
  let open: Block = { kind: 'text', runs: [] }

  function begin(next: Omit<Block, 'runs'>) {
    const runs = trimmed(open.runs)
    if (runs.length > 0) blocks.push({ ...open, runs })
    open = { ...next, runs: [] }
  }

  function add(text: string, base: Omit<Run, 'text'>) {
    const last = open.runs.at(-1)
    // One space where there are several, over the seams between elements too.
    let words = text.replace(/[^\S\n]+/g, ' ')
    if (!last || /\s$/.test(last.text)) words = words.replace(/^ +/, '')
    if (words) open.runs.push(...runsOf(words, base, lengthMs))
  }

  function walk(node: NodeLike, base: Omit<Run, 'text'>, lists: { count: number | null }[]) {
    if (node.nodeType === TEXT) {
      add((node.nodeValue ?? '').replace(/\s+/g, ' '), base)
      return
    }
    if (node.nodeType !== ELEMENT) return
    const name = node.nodeName.toUpperCase()
    if (SILENT.has(name)) return
    if (name === 'BR') {
      if (open.runs.length > 0) open.runs.push({ text: '\n' })
      return
    }
    const inner = { ...base }
    if (name === 'A') inner.href = safeHref(node.getAttribute?.('href')) ?? base.href
    if (name === 'B' || name === 'STRONG') inner.strong = true
    let within = lists
    if (name === 'UL') within = [...lists, { count: null }]
    if (name === 'OL') within = [...lists, { count: 0 }]
    const block = BLOCKS.has(name)
    if (name === 'LI') {
      const list = lists.at(-1)
      if (list && list.count !== null) list.count += 1
      const mark = list && list.count !== null ? `${list.count}.` : '•'
      begin({ kind: 'item', mark, depth: Math.max(1, lists.length) })
    } else if (HEADINGS.test(name)) {
      begin({ kind: 'heading' })
    } else if (block && !(open.kind === 'item' && open.runs.length === 0)) {
      // A paragraph that is the whole of a list's item is that item.
      begin({ kind: 'text' })
    }
    for (const child of Array.from(node.childNodes)) walk(child, inner, within)
    if (name === 'A') {
      const address = mailAddress(node.getAttribute?.('href'))
      const said = open.runs.map((run) => run.text).join('')
      if (address && !said.includes(address)) add(` (${address})`, {})
    }
    if (block) begin({ kind: 'text' })
    else if (name === 'TD' || name === 'TH') add(' ', {})
  }

  walk(root, {}, [])
  begin({ kind: 'text' })
  return blocks
}

/** Runs with no white space at either end, and nothing when that is all there was. */
function trimmed(runs: Run[]): Run[] {
  const out = runs.map((run) => ({ ...run }))
  while (out[0] && !(out[0].text = out[0].text.trimStart())) out.shift()
  while (out.length > 0) {
    const last = out[out.length - 1]!
    last.text = last.text.trimEnd()
    if (last.text) break
    out.pop()
  }
  return out
}

/** {@link notesFrom} for a document as the Feed serves it. */
export function notesOf(html: string, lengthMs = 0): Block[] {
  // A document made this way runs no script and loads nothing.
  const parsed = new DOMParser().parseFromString(html, 'text/html')
  return notesFrom(parsed.body, lengthMs)
}

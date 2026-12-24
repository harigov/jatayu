// The help pages: what each says about itself, how one is drawn, and how they
// are searched.
//
// A page is a Markdown file in `src/help/`, with a few lines at its head: its
// title, one line about it, which app or Settings pages it is for, and words
// people type that the page does not use ("inbox" for Mail). The assistant
// reads the same files (`crates/jatayu-assistant/src/tools/help.rs`), so what
// it answers and what the page says cannot differ, and the ranking here and
// there is one rule written twice: change both.
//
// Two kinds of link are ours: `[Accounts](settings:accounts)` opens that page
// of Settings and `[Mail](help:mail)` another page of help.

import { renderMarkdown } from '../editor/markdown'

/** The headings of the list of topics, in order. */
export const GROUPS = [
  'Start here',
  'Apps',
  'What Jatayu does for you',
  'Your data and devices',
  'Reference',
] as const
export type HelpGroup = (typeof GROUPS)[number]

export interface HelpSection {
  /** Its heading, or the page's title for what comes before the first. */
  heading: string
  /** Where it is on the page: `reply-to-mail`. Empty for the top. */
  anchor: string
  text: string
}

export interface HelpPage {
  id: string
  title: string
  /** One line: what the page is about. */
  about: string
  group: HelpGroup
  /** The app it is the page for. */
  app: string | null
  /** The Settings pages it is the page for. */
  settings: string[]
  related: string[]
  /** What people call it that the page does not. */
  words: string[]
  body: string
  sections: HelpSection[]
}

export interface HelpHit {
  page: HelpPage
  section: HelpSection
  score: number
}

export function anchorOf(heading: string): string {
  return heading
    .toLowerCase()
    .replace(/[’']/g, '')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '')
}

const list = (value: string | undefined) =>
  (value ?? '')
    .split(',')
    .map((v) => v.trim())
    .filter(Boolean)

/** Read one file. Throws on a page that is missing something it must say. */
export function parsePage(id: string, source: string): HelpPage {
  const head = /^---\n([\s\S]*?)\n---\n/.exec(source)
  if (!head) throw new Error(`help/${id}.md has no head`)
  const said = new Map(
    head[1]!.split('\n').map((line) => {
      const at = line.indexOf(':')
      return [line.slice(0, at).trim(), line.slice(at + 1).trim()] as const
    }),
  )
  const title = said.get('title')
  const about = said.get('about')
  const group = said.get('group') as HelpGroup | undefined
  if (!title || !about || !group || !GROUPS.includes(group))
    throw new Error(`help/${id}.md needs a title, an about and a group`)
  const body = source.slice(head[0].length).trim()
  return {
    id,
    title,
    about,
    group,
    app: said.get('app') || null,
    settings: list(said.get('settings')),
    related: list(said.get('related')),
    words: list(said.get('words')),
    body,
    sections: sectionsOf(title, body),
  }
}

function sectionsOf(title: string, body: string): HelpSection[] {
  const [top, ...rest] = body.split(/^## /m)
  const out: HelpSection[] = []
  if (top?.trim()) out.push({ heading: title, anchor: '', text: top.trim() })
  for (const part of rest) {
    const [heading = '', ...lines] = part.split('\n')
    out.push({ heading: heading.trim(), anchor: anchorOf(heading), text: lines.join('\n').trim() })
  }
  return out
}

/** Words that say nothing about which page is meant. */
const COMMON = new Set(
  `a about all an and any are as at be can do does for from get have how i if in into is it its
  jatayu make many me mean means much my not of on or should so that the then there this to too use what when where which
  who why will with work works you your`.split(/\s+/),
)

/** The words of a question worth looking for. */
export function termsOf(query: string): string[] {
  const all = query
    .toLowerCase()
    .replace(/[’']/g, '')
    .split(/[^a-z0-9]+/)
    .filter((w) => w.length > 1)
  const said = all.filter((w) => !COMMON.has(w))
  return [...new Set((said.length > 0 ? said : all).map(stem))]
}

/** Enough to match "snoozing" with "snooze": the word without its ending. */
function stem(word: string): string {
  return word.length > 4 ? word.replace(/(ings?|ies|ed|es|e|s|y)$/, '') : word
}

const flat = (text: string) => text.toLowerCase().replace(/[’']/g, '')

/** Whether `term` starts a word of `text`, and how often, `most` at most. */
function times(text: string, term: string, most: number): number {
  let n = 0
  for (let at = text.indexOf(term); at >= 0 && n < most; at = text.indexOf(term, at + term.length))
    if (at === 0 || !/[a-z0-9]/.test(text[at - 1]!)) n++
  return n
}

/**
 * The sections that answer `query`, best first, `limit` at most and two a
 * page. Every word typed has to be found on the page somewhere; which section
 * is shown is decided by where they are.
 */
export function searchHelp(pages: HelpPage[], query: string, limit = 12): HelpHit[] {
  const terms = termsOf(query)
  if (terms.length === 0) return []
  const hits: HelpHit[] = []
  for (const page of pages) {
    const title = flat(page.title)
    const words = flat(page.words.join(' '))
    const about = flat(page.about)
    const whole = flat(page.body)
    const found = terms.filter(
      (t) => times(title, t, 1) + times(words, t, 1) + times(about, t, 1) + times(whole, t, 1) > 0,
    )
    if (found.length < Math.ceil(terms.length * 0.6)) continue
    const base =
      found.reduce(
        (sum, t) => sum + times(title, t, 1) * 8 + times(words, t, 1) * 6 + times(about, t, 1) * 2,
        0,
      ) *
      (found.length / terms.length)
    const mine = page.sections
      .map((section) => {
        const heading = section.anchor ? flat(section.heading) : ''
        const text = flat(section.text)
        const own = terms.reduce(
          (sum, t) => sum + times(heading, t, 1) * 7 + times(text, t, 4) * 1.5,
          0,
        )
        // The top of a page answers "what is this" as well as a section does.
        return { page, section, score: own + base * (section.anchor ? 0.5 : 1) }
      })
      .filter((h) => h.score > 0)
      .sort((a, b) => b.score - a.score)
    hits.push(...mine.slice(0, 2))
  }
  return hits.sort((a, b) => b.score - a.score).slice(0, limit)
}

/** The first plain sentence of a section, for a line under a search result. */
export function gist(section: HelpSection): string {
  const line =
    section.text.split('\n').find((l) => l.trim() && !/^([#|>]|```)/.test(l.trim())) ?? ''
  return line
    .replace(/^\s*([-*]|\d+\.)\s+/, '')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[*_`]/g, '')
    .trim()
}

/** Never looked up: the domain is reserved for addresses that do not exist. */
const OURS = 'https://help.invalid/'

/**
 * A page as HTML. Our own links become buttons in all but name
 * (`data-help="settings:accounts"`), and every heading gets its anchor.
 */
export function helpHtml(body: string): string {
  const linked = body.replace(/\]\((settings|help):([a-z0-9#-]+)\)/g, `](${OURS}$1/$2)`)
  return renderMarkdown(linked)
    .replace(
      /<a href="https:\/\/help\.invalid\/(settings|help)\/([a-z0-9#-]+)"[^>]*>/g,
      (_, kind, to) => `<a href="#" data-help="${kind}:${to}">`,
    )
    .replace(
      /<h2>([\s\S]*?)<\/h2>/g,
      (_, inner: string) =>
        `<h2 id="help-${anchorOf(inner.replace(/<[^>]*>|&[a-z#0-9]+;/g, ''))}" tabindex="-1">${inner}</h2>`,
    )
}

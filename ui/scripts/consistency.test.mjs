// One product: the rules of docs/plans/consistency.md and, for how it looks, of
// docs/plans/design-language.md that a script can see.
//
// Every component of the main window is read as Svelte reads it, and what
// drifts back fastest is refused: a tooltip that repeats a button's name or
// types out a key, an icon button nobody can name, a dialog that is not a
// `Sheet`, a segmented control that is not `Segmented`, a sidebar row or
// heading written out by hand, a popover or a picker's list of its own, the
// browser's own date or time picker, a page that says its own width, a
// local copy of a shared control, a size, a weight or a colour that is not one
// of the theme's, words set in capitals, a wash or a gradient behind content, a
// layer over the page that the page shows through, and a dashed edge round
// something nothing can be dropped on. What is let off is listed here by file,
// each with its reason; a file that no longer needs letting off is an error too.
//
// `node scripts/consistency.test.mjs --list [part of a path]` prints every
// finding, for working through them.

import { readFileSync, readdirSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parse } from 'svelte/compiler'

const SRC = join(dirname(fileURLToPath(import.meta.url)), '..', 'src')

/** Files let off a rule, and why. */
const EXCEPT = {
  dialog: {
    'components/ui/Sheet.svelte': 'the dialog itself',
    'components/shell/AppLockCover.svelte': 'a lock screen: nothing may close it',
    'components/mail/AttachmentViewer.svelte': 'a file over the whole window',
    'components/files/FileViewer.svelte': 'a file over the whole window',
    'components/ui/PictureView.svelte': 'a picture over the whole window',
    'components/shell/IncomingCall.svelte': 'a ringing call: only an answer closes it',
    'components/feed/ReadingSettings.svelte': 'a popover beside its button',
    'components/meetings/RecordingPill.svelte': 'a popover beside its pill',
    'components/shell/RecoveryCode.svelte': 'shown once: Escape must not lose it',
    'components/onboarding/Restore.svelte': 'a page of setup, over the window from Settings',
    'components/shell/BottomBar.svelte':
      "the phone's own bar opens it, and it leaves the bar pressable",
  },
  frame: {
    'components/ui/ConfirmDialog.svelte': 'a question: Cancel is its way out',
    'components/ui/ChoiceDialog.svelte': 'a question: Cancel is its way out',
  },
  local: {},
  segments: {},
  sidebar: {
    'components/assistant/MemoryView.svelte': 'a list inside a page, not moved yet',
    'components/calendar/CalendarNav.svelte': 'a calendar row carries its switch and a refresh',
    'components/files/AlbumPicker.svelte': 'rows of a chooser in a dialog, not moved yet',
    'components/files/FilesToolbar.svelte': 'rows of a chooser in a dialog, not moved yet',
    'components/files/FilesUploads.svelte': 'a heading with its own buttons, not moved yet',
    'components/files/PhotosFacets.svelte': 'a filter column inside Photos, not moved yet',
    'components/health/HealthCompareDialog.svelte': 'a class of its own of the same name',
    'components/money/MoneyBudget.svelte': "a new category's field in a page, not a sidebar",
    'components/notes/NotesNav.svelte':
      'a note row carries a proposal, a search hit a mark and a snippet',
    'components/reader/ReaderOutline.svelte': "a book's contents, not moved yet",
    'components/reader/ReaderView.svelte': "the reader's own panel, not moved yet",
    'components/settings/SettingsView.svelte': "Settings' own map and search, not moved yet",
    'components/settings/pages/FilesSettingsPanel.svelte':
      'rows of a folder chooser, not moved yet',
  },
  popover: {
    'components/feed/ReadingSettings.svelte':
      'a modal: it holds the focus and hears a press in the article',
    'components/goals/PurposeField.svelte':
      'moves its panel out to the page on a phone, and places it itself',
    'components/mail/MailCompose.svelte': 'not moved to Popover yet',
    'components/ui/MenuPanel.svelte': 'a menu',
    'components/ui/Popover.svelte': 'the popover itself',
  },
  listbox: {
    'components/calendar/GuestsField.svelte': 'suggestions under the field being typed in',
    'components/files/FilePicker.svelte': 'files to tick in a dialog, several at once',
    'components/files/FilesGrid.svelte': 'the files themselves',
    'components/files/FilesList.svelte': 'the files themselves',
    'components/goals/PurposePicker.svelte':
      'a whole list with no field to narrow it, not moved yet',
    'components/health/MealAsk.svelte': 'suggestions under the box being typed in',
    'components/library/AddItem.svelte': 'matches from a lookup on the web, not moved yet',
    'components/mail/ComposeAddressRow.svelte': 'suggestions under the address being typed',
    'components/shell/CommandBar.svelte': 'the search of the whole app',
    'components/ui/SearchList.svelte': 'the list itself',
    'components/ui/TagEditor.svelte': 'suggestions under the tag being typed',
    'components/ui/TimeField.svelte': 'times under the field being typed in',
  },
  native: {
    'components/ui/DateField.svelte': "a phone's own wheel, opened by the field",
    'components/ui/TimeField.svelte': "a phone's own wheel, opened by the field",
  },
  column: {
    'components/assistant/ChatComposer.svelte': 'a conversation is centred on its page',
    'components/assistant/ChatThread.svelte': 'a conversation is centred on its page',
    'components/health/HealthDocumentView.svelte': 'a report with its results beside it',
  },
  size: {},
  weight: {},
  capitals: {},
  wash: {
    'components/files/PhotosTimeline.svelte': 'over a picked photo, where a neutral is not seen',
    'components/mail/ComposeAddressRow.svelte': 'where a dragged address will land',
    'components/mail/MailCompose.svelte': 'the cells picked in a table being written',
    'components/reader/PdfView.svelte': 'words selected in a book',
    'components/reader/ReaderFlow.svelte': 'the words a link has just landed on',
    'components/reader/ReaderSearch.svelte': 'the words found by a search',
    'components/todo/TaskRow.svelte': 'where a dragged task will land',
  },
  gradient: {
    'components/assistant/ChatPanel.svelte': 'the words fading out under its header',
    'components/calendar/TimeGrid.svelte':
      'flat but for its last pixels, left clear for the dot of the line at now',
    'components/brief/BriefFigure.svelte': 'cold to warm: the colour is the value',
    'components/feed/EpisodeActions.svelte': 'how much is downloaded, as a ring',
    'components/health/HealthBody.svelte': 'the dark console the body stands on',
    'components/library/Cover.svelte': 'the cloth of a cover with no picture',
    'components/health/HealthCheckinDialog.svelte': 'the picked stretch of a slider',
    'components/mail/MailQuickReplies.svelte': 'a shimmer while the replies are written',
    'components/player/Scrubber.svelte': 'an ad is hatched on the bar',
    'components/ui/PictureView.svelte': 'the bar over a picture fading out',
  },
  dashed: {
    'components/ui/charts/LineChart.svelte': "the key of a chart's dashed line",
    'components/assistant/ChatComposer.svelte': 'a file held over it',
    'components/boards/BoardGrid.svelte': 'where a card will go',
    'components/files/FilesView.svelte': 'a file held over it',
    'components/health/HealthCheckinDialog.svelte': 'drop a photo here',
    'components/health/HealthRecords.svelte': 'drop a report here',
    'components/mail/MailCompose.svelte': 'a file held over it',
    'components/practice/PracticeImportSheet.svelte': 'a file held over it',
  },
  colour: {
    'components/files/FileViewer.svelte': 'pale on the dark a file is shown over, in every theme',
    'components/ui/PictureView.svelte': 'pale on the dark a picture is shown over, in every theme',
    'components/reader/PdfView.svelte': 'pale on the dark of its zoom pill, in every theme',
    'components/health/HealthBody.svelte':
      'the glass body on its dark console, the same in every theme',
    'components/library/Cover.svelte': 'the cloth of a cover with no picture, in every theme',
    'components/ui/WingPulse.svelte': 'the mark, in its own colour',
    'components/trackers/KarmaHeatmap.svelte': 'fallbacks for two hues the theme names',
  },
}

const files = readdirSync(join(SRC, 'components'), { recursive: true })
  .filter((f) => f.endsWith('.svelte'))
  .map((f) => join(SRC, 'components', f))
files.push(join(SRC, 'App.svelte'))

const found = []
const used = new Set()

/** The words of an attribute, or null when any of it is worked out. */
function fixed(attr) {
  if (!attr || attr.value === true) return null
  const parts = Array.isArray(attr.value) ? attr.value : [attr.value]
  return parts.every((p) => p.type === 'Text') ? parts.map((p) => p.data).join('') : null
}

/** Anything drawn in `nodes` that is words rather than a mark. */
function hasWords(nodes) {
  return nodes.some((n) => {
    if (n.type === 'Text') return n.data.trim() !== ''
    if (n.type === 'ExpressionTag' || n.type === 'HtmlTag' || n.type === 'RenderTag') return true
    if (n.type === 'Component') return !['Icon', 'Symbol'].includes(n.name)
    if (n.type === 'IfBlock')
      return hasWords(n.consequent.nodes) || (n.alternate ? hasWords(n.alternate.nodes) : false)
    if (n.type === 'EachBlock' || n.type === 'KeyBlock') return true
    if (n.type === 'RegularElement') {
      const hidden = n.attributes.find((a) => a.name === 'aria-hidden')
      if (hidden && fixed(hidden) !== 'false') return false
      return n.name === 'img' || hasWords(n.fragment.nodes)
    }
    return false
  })
}

function walk(node, visit) {
  if (!node || typeof node !== 'object') return
  if (Array.isArray(node)) return node.forEach((n) => walk(n, visit))
  if (node.type === 'RegularElement' || node.type === 'Component') visit(node)
  for (const key of [
    'fragment',
    'nodes',
    'consequent',
    'alternate',
    'body',
    'fallback',
    'pending',
    'then',
    'catch',
  ])
    if (node[key]) walk(node[key], visit)
}

/** Classes a component used to keep a button or a frame of its own under. */
const COPIES =
  /^\s*(?:button)?\.(icon-?btn|iconbtn|icon-button|close|closer|close-btn|dismiss|kbd|sheet-head|sheet-foot|modal|dialog)\b[^{,]*[{,]/gm
/** A key spelled out in words that are fixed: "(Esc)", "(⌘K)", "Ctrl+N". */
const KEY = /\((?:Esc|Escape|Enter|[A-Z#!/?]|[⌘⇧⌥].{1,3})\)|\bCtrl ?\+|⌘/

for (const path of files) {
  const file = relative(SRC, path)
  const source = readFileSync(path, 'utf8')
  const line = (at) => source.slice(0, at).split('\n').length
  const say = (rule, at, what) => {
    if (EXCEPT[rule]?.[file]) return void used.add(`${rule} ${file}`)
    found.push(`${file}:${line(at)}  [${rule}] ${what}`)
  }
  const ast = parse(source, { modern: true, filename: path })
  walk(ast.fragment, (el) => {
    const attr = (name) => el.attributes.find((a) => a.type === 'Attribute' && a.name === name)
    const spread = el.attributes.some((a) => a.type === 'SpreadAttribute')
    const title = attr('title')
    const name = attr('aria-label')
    const text = (a) => source.slice(a.start, a.end).replace(/^[\w-]+=/, '')
    if (el.type === 'RegularElement' && title) {
      const words = fixed(title)
      if (name && text(name) === text(title))
        say('tooltip', title.start, 'the title repeats the aria-label: leave the title out')
      if (words && words.length > 90)
        say('tooltip', title.start, `${words.length} characters: 90 at most, or an InfoTip`)
      if (KEY.test(text(title)))
        say('tooltip', title.start, 'a key typed into the words: use data-shortcut')
    }
    if (el.type === 'RegularElement' && el.name === 'button' && !spread) {
      if (!name && !attr('aria-labelledby') && !hasWords(el.fragment.nodes))
        say('name', el.start, 'an icon with no aria-label')
    }
    const classed = attr('class')
    if (el.type === 'RegularElement' && classed && /\bseg-opt\b/.test(text(classed)))
      say('segments', el.start, 'a segmented control of its own: use Segmented')
    // The parts in `ui/sidebar` are what draws these.
    if (
      el.type === 'RegularElement' &&
      classed &&
      /\bside-(row|head|new)\b/.test(text(classed)) &&
      !file.startsWith('components/ui/sidebar/')
    )
      say(
        'sidebar',
        el.start,
        'a sidebar part of its own: use SideRow, SideHead, SidePickRow or SideName',
      )
    for (const a of el.attributes)
      if (a.type === 'UseDirective' && a.name === 'dismissable')
        say('popover', a.start, 'a popover of its own: use Popover')
    if (el.type === 'RegularElement' && fixed(attr('role')) === 'listbox')
      say('listbox', el.start, "a picker's list of its own: use SearchList")
    if (
      el.type === 'RegularElement' &&
      el.name === 'input' &&
      /^(?:date|time|datetime-local|month|week)$/.test(fixed(attr('type')) ?? '')
    )
      say('native', el.start, "the browser's own picker: use DateField, TimeField or DateTimeField")
    if (el.type === 'RegularElement' && attr('aria-modal'))
      say('dialog', el.start, 'a dialog of its own: use Sheet')
    if (el.type === 'Component' && el.name === 'Sheet' && !attr('title'))
      say('frame', el.start, 'a Sheet with no title draws no heading and no close button')
  })
  for (const m of source.matchAll(/\blabel: (['"`])[^'"`\n]*\((?:Esc|Enter|[A-Z#!/?])\)\1/g))
    say('tooltip', m.index, 'a key typed into a label: the shortcut table says it')
  if (!ast.css) continue
  const css = source.slice(ast.css.content.start, ast.css.content.end)
  const bare = css.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, ' '))
  const at = (i) => ast.css.content.start + i
  for (const m of bare.matchAll(COPIES))
    say(
      'local',
      at(m.index + m[0].search(/\S/)),
      `styles .${m[1]} itself: use IconButton, Kbd or Sheet`,
    )
  // A shared part's element has its own component's class and not this one's:
  // `.head > *` once gave the presses back to a header's buttons, and stopped
  // the day they became `IconButton`s.
  if (/<(IconButton|EmptyState|Loading)\b/.test(source.slice(0, ast.css.start)))
    for (const m of bare.matchAll(/>\s*\*(?=\s*[{,:])/g))
      say('reach', at(m.index), '> * misses the shared parts in there: use > :global(*)')
  for (const m of bare.matchAll(/var\(--page-w\b|var\(--page-narrow\b/g))
    say('column', at(m.index), 'a width of its own: put `page-column` on it (app.css)')
  for (const m of bare.matchAll(/font(?:-size)?:\s*[^;{}]*?\b(\d+(?:\.\d+)?)px/g))
    if (Number(m[1]) <= 34) say('size', at(m.index), `${m[1]}px: use a --text token`)
  // Black and white are let be: ink on a photo or a cover, and masks.
  for (const m of bare.matchAll(/font-weight:\s*([^;}]+)/g))
    if (!/^(400|500|600|inherit)$/.test(m[1].trim()))
      say('weight', at(m.index), `${m[1].trim()}: 400, 500 or 600`)
  for (const m of bare.matchAll(/([^{}]*)\{[^{}]*?text-transform:\s*uppercase/g))
    // A currency's code is written in capitals, as it is on a bank's paper.
    if (!/\.currency\b/.test(m[1]))
      say('capitals', at(m.index + m[0].length), 'write the words as said')
  for (const m of bare.matchAll(
    /background(?:-color)?:\s*color-mix\(in \w+,\s*var\(--(?:journal-)?accent\)[^;}]*/g,
  ))
    say('wash', at(m.index), 'the accent as a wash: the accent is ink, use a neutral fill')
  for (const m of bare.matchAll(
    /background(?:-image)?:\s*[^;{}]*?\b(?:linear|radial|conic)-gradient/g,
  ))
    say('gradient', at(m.index), 'a gradient behind content: a flat colour')
  // Most themes give these as a wash over the backdrop, not a colour.
  const WASH = String.raw`var\(--(?:bg|bg-panel|bg-sunken|surface|sidebar|chrome)\)`
  for (const m of bare.matchAll(/\{([^{}]*)\}/g)) {
    const covers =
      /position:\s*(?:fixed|sticky)/.test(m[1]) ||
      (/position:\s*absolute/.test(m[1]) && /inset:\s*0\s*;/.test(m[1]) && /z-index/.test(m[1]))
    if (covers && new RegExp(String.raw`background(?:-color)?:\s*${WASH}`).test(m[1]))
      say('seethrough', at(m.index), 'a layer over the page is opaque: `--stage`, or `--float`')
  }
  for (const m of bare.matchAll(
    new RegExp(String.raw`[\s;{](?:color|fill|stroke):\s*${WASH}`, 'g'),
  ))
    say('seethrough', at(m.index), 'a wash is nothing to draw with: `--card`, or `--stage`')
  for (const m of bare.matchAll(/(?:border|outline)[\w-]*:\s*[^;{}]*\bdashed\b/g))
    say('dashed', at(m.index), 'a dashed edge is a place to drop something')
  for (const m of bare.matchAll(/:\s*[^;{}]*?(#(?!(?:fff|000)(?:fff|000)?\b)[0-9a-f]{3,8})\b/gi))
    say('colour', at(m.index), `${m[1]}: use a colour of the theme`)
}

for (const [rule, list] of Object.entries(EXCEPT))
  for (const file of Object.keys(list))
    if (!used.has(`${rule} ${file}`)) found.push(`${file}  [${rule}] no longer needs letting off`)

if (process.argv.includes('--list')) {
  const part = process.argv[process.argv.indexOf('--list') + 1] ?? ''
  console.log(found.filter((f) => f.includes(part)).join('\n'))
} else if (found.length > 0) {
  console.error(`consistency: ${found.length} found\n  ${found.join('\n  ')}`)
  process.exit(1)
} else {
  console.log('consistency: all checks passed')
}

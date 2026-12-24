// Every word a person reads, taken out of the source.
//
// Each component and each module of `ui/src` is parsed (never matched with a
// pattern over the raw file), and what comes back is the text in its markup,
// the text in its attributes, and the strings in its code that read as
// something for a person: a sentence, or a word with a capital. Class names,
// keys, icons, comparisons and storage names are left out by where they stand.
//
//   node scripts/words.mjs [part of a path]        the whole app's text, by file
//   node scripts/words.mjs --json [part of a path] the same, one object a line
//   node scripts/words.mjs --quotes [part of path] curl the quotes, in place
//
// `words.test.mjs` holds the result to docs/plans/words.md.

import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parse } from 'svelte/compiler'
import ts from 'typescript'

export const SRC = join(dirname(fileURLToPath(import.meta.url)), '..', 'src')

/** Folders with nothing a person reads in them. */
const SKIP = ['lib/generated/', 'lib/mock/', 'help/']

/** Attributes that hold something for the machine, whatever it looks like. */
const MACHINE = new Set(
  `accept action allow as autocapitalize autocomplete autocorrect class cols color crossorigin d
  data-shortcut data-theme dir direction download enctype enterkeyhint field fill for form format
  href icon id inputmode is kind lang layout method mode name pattern points preserveAspectRatio
  rel role rows scope shape size spellcheck src srcset stroke style tabindex tag target
  text-anchor theme tone transform type value variant viewBox wrap xmlns`.split(/\s+/),
)

/** Calls whose strings are names, never words. */
const MACHINE_CALLS =
  /^(call|invoke|listen|emit|querySelector(All)?|closest|matches|getItem|setItem|removeItem|addEventListener|removeEventListener|getAttribute|setAttribute|removeAttribute|hasAttribute|createElement(NS)?|getContext|setContext|getPropertyValue|setProperty|removeProperty|startsWith|endsWith|includes|indexOf|split|replace|replaceAll|test|matchMedia|warn|log|debug|info|error|DateTimeFormat|NumberFormat|RelativeTimeFormat|toLocale\w+|append|dispatchEvent|CustomEvent|Event|KeyboardEvent|URL|RegExp|execCommand|getEntriesByType|mark|measure)$/

/** Property names whose strings are names, never words. */
const MACHINE_KEYS =
  /^(id|icon|type|kind|key|keys|code|class|className|tone|color|colour|mode|variant|role|href|url|src|shortcut|field|value|status|state|size|layout|command|cmd|event|channel|backend|weekday|month|year|day|hour|minute|dateStyle|timeStyle|style|unit|currency|timeZone|locale|font|fontFamily|family|weight|transition|easing|position|display|placement|side|align|method|mime|accept|provider|model|format|op|scope|tab|part|section|page|app|appearance|theme|scheme)$/

function files(at) {
  return readdirSync(at, { withFileTypes: true }).flatMap((entry) => {
    const path = join(at, entry.name)
    if (entry.isDirectory()) return files(path)
    return /\.(svelte|ts)$/.test(entry.name) && !/\.d\.ts$/.test(entry.name) ? [path] : []
  })
}

/** Reads as something for a person: a sentence, or a word with a capital. */
export function human(text) {
  const t = text.replace(/\{…\}/g, ' ').trim()
  if (!/[A-Za-z]{2}/.test(t)) return false
  if (/^(https?:|[a-z]+:\/\/|\/|\.|#|--|@|<|M\d)/.test(t)) return false
  if (/^[\w-]+(\.[\w-]+)+$/.test(t)) return false
  if (/[{};]\s*$|^\s*[.#]?[\w-]+\s*\{/.test(t) || /\b(var|rgba?|calc|translate\w*)\(/.test(t))
    return false
  // Several words, at least one of them an ordinary lower-case one.
  if (/\s/.test(t))
    return /(^|\s)[A-Za-z][a-z’']+/.test(t) && !/^[a-z-]+( [a-z]+-[a-z-]+)+$/.test(t)
  // One word: only with a capital, and not CONSTANT or camelCase.
  return /^[A-Z][a-z’']+[.…!?:]?$/.test(t)
}

const nameOf = (node) =>
  !node
    ? ''
    : node.type === 'Identifier' || node.type === 'PrivateIdentifier'
      ? node.name
      : node.type === 'MemberExpression'
        ? nameOf(node.property)
        : node.type === 'Literal'
          ? String(node.value)
          : ''

/**
 * The words of one file: `{ line, kind, name, text, start, end }`, in order.
 * `kind` is `text` (markup), `attr` (with the attribute's `name`) or `code`
 * (with the property or call it stands in).
 */
export function wordsOf(path) {
  const raw = readFileSync(path, 'utf8')
  const starts = [0]
  for (let i = 0; i < raw.length; i++) if (raw[i] === '\n') starts.push(i + 1)
  const lineAt = (at) => {
    let lo = 0
    let hi = starts.length - 1
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1
      if (starts[mid] <= at) lo = mid
      else hi = mid - 1
    }
    return lo + 1
  }
  const found = []
  const add = (node, kind, name, text) => {
    const clean = text.replace(/\s+/g, ' ').trim()
    if (!clean) return
    const start = node.start
    // A line break before the words is the markup's, not theirs.
    const lead = kind === 'text' ? raw.slice(start, node.end).match(/^\s*/)[0].length : 0
    found.push({ line: lineAt(start + lead), kind, name, text: clean, start, end: node.end })
  }

  if (path.endsWith('.ts')) {
    wordsOfModule(path, raw, add)
    return found.sort((a, b) => a.start - b.start)
  }

  const ast = parse(raw, { modern: true })
  const walk = (node, at) => {
    if (!node || typeof node !== 'object') return
    if (Array.isArray(node)) {
      for (const n of node) walk(n, at)
      return
    }
    switch (node.type) {
      case 'Text':
        if (at.attr) {
          if (human(node.data) && !MACHINE.has(at.attr)) add(node, 'attr', at.attr, node.data)
        } else if (/[A-Za-z]/.test(node.data) && !at.style)
          add(node, 'text', at.tag ?? '', node.data)
        return
      case 'StyleSheet':
      case 'ImportDeclaration':
      case 'ExportAllDeclaration':
      case 'TSTypeAnnotation':
      case 'TSTypeAliasDeclaration':
      case 'TSInterfaceDeclaration':
      case 'TSTypeParameterInstantiation':
      case 'Comment':
        return
      case 'Attribute':
        if (node.name.startsWith('on') || MACHINE.has(node.name)) {
          // A handler can still raise a toast; a class cannot say anything.
          if (node.name.startsWith('on')) walk(node.value, { ...at, attr: null, name: node.name })
          return
        }
        walk(node.value, { ...at, attr: node.name, name: node.name })
        return
      case 'ClassDirective':
      case 'StyleDirective':
        return
      case 'RegularElement':
      case 'Component':
      case 'SvelteElement':
        if (node.name === 'style' || node.name === 'code' || node.name === 'kbd') {
          walk(node.attributes, { ...at, tag: node.name })
          return
        }
        walk(node.attributes, { ...at, tag: node.name })
        walk(node.fragment, { ...at, tag: node.name, attr: null })
        return
      case 'BinaryExpression':
        if (/^(===?|!==?|in|instanceof)$/.test(node.operator)) {
          for (const side of [node.left, node.right]) if (side.type !== 'Literal') walk(side, at)
          return
        }
        break
      case 'SwitchCase':
        walk(node.consequent, at)
        return
      case 'CallExpression':
      case 'NewExpression': {
        const name = nameOf(node.callee)
        walk(node.callee, at)
        if (MACHINE_CALLS.test(name)) {
          for (const a of node.arguments)
            if (a.type !== 'Literal' && a.type !== 'TemplateLiteral') walk(a, { ...at, name })
          return
        }
        walk(node.arguments, { ...at, attr: null, name, call: name })
        return
      }
      case 'Property':
      case 'PropertyDefinition': {
        const key = nameOf(node.key)
        if (node.computed) walk(node.key, at)
        const v = node.value
        if (MACHINE_KEYS.test(key) && (v?.type === 'Literal' || v?.type === 'TemplateLiteral'))
          return
        walk(v, { ...at, attr: null, name: key })
        return
      }
      case 'MemberExpression':
        walk(node.object, at)
        if (node.computed && node.property.type !== 'Literal') walk(node.property, at)
        return
      case 'Literal':
        if (typeof node.value === 'string' && human(node.value))
          add(node, at.attr ? 'attr' : 'code', at.attr ?? at.name ?? '', node.value)
        return
      case 'TemplateLiteral': {
        const text = node.quasis.map((q) => q.value.cooked ?? '').join('{…}')
        if (human(text)) add(node, at.attr ? 'attr' : 'code', at.attr ?? at.name ?? '', text)
        walk(node.expressions, at)
        return
      }
    }
    for (const key of Object.keys(node)) {
      if (key === 'type' || key === 'start' || key === 'end' || key === 'loc' || key === 'parent')
        continue
      if (key === 'leadingComments' || key === 'trailingComments' || key === 'typeAnnotation')
        continue
      if (key === 'css' || key === 'metadata' || key === 'returnType' || key === 'typeParameters')
        continue
      const child = node[key]
      if (child && typeof child === 'object') walk(child, at)
    }
  }
  walk(ast.instance?.content ?? null, {})
  walk(ast.module?.content ?? null, {})
  walk(ast.fragment, {})
  return found.sort((a, b) => a.start - b.start)
}

/** The same for a module, which TypeScript reads and Svelte does not. */
function wordsOfModule(path, raw, add) {
  const K = ts.SyntaxKind
  const tree = ts.createSourceFile(path, raw, ts.ScriptTarget.Latest, true)
  const text = (n) => (n ? (n.text ?? n.name?.text ?? '') : '')
  const span = (n) => ({ start: n.getStart(tree), end: n.end })
  const string = (n) =>
    n.kind === K.StringLiteral ||
    n.kind === K.NoSubstitutionTemplateLiteral ||
    n.kind === K.TemplateExpression
  const walk = (n, name) => {
    if (ts.isImportDeclaration(n) || ts.isExportDeclaration(n) || ts.isTypeNode(n)) return
    if (ts.isInterfaceDeclaration(n) || ts.isTypeAliasDeclaration(n)) return
    if (
      ts.isBinaryExpression(n) &&
      /^(===?|!==?|in|instanceof)$/.test(n.operatorToken.getText(tree))
    ) {
      for (const side of [n.left, n.right]) if (!string(side)) walk(side, name)
      return
    }
    if (ts.isCaseClause(n)) {
      n.statements.forEach((c) => walk(c, name))
      return
    }
    if (ts.isElementAccessExpression(n)) {
      walk(n.expression, name)
      if (!string(n.argumentExpression)) walk(n.argumentExpression, name)
      return
    }
    if (ts.isCallExpression(n) || ts.isNewExpression(n)) {
      const callee = ts.isPropertyAccessExpression(n.expression)
        ? text(n.expression.name)
        : text(n.expression)
      walk(n.expression, name)
      for (const a of n.arguments ?? [])
        if (!(MACHINE_CALLS.test(callee) && string(a))) walk(a, callee)
      return
    }
    if (ts.isPropertyAssignment(n) || ts.isPropertyDeclaration(n)) {
      const key = text(n.name)
      if (n.initializer && !(MACHINE_KEYS.test(key) && string(n.initializer)))
        walk(n.initializer, key)
      return
    }
    if (n.kind === K.StringLiteral || n.kind === K.NoSubstitutionTemplateLiteral) {
      if (human(n.text)) add(span(n), 'code', name, n.text)
      return
    }
    if (ts.isTemplateExpression(n)) {
      const all = [n.head.text, ...n.templateSpans.map((t) => t.literal.text)].join('{…}')
      if (human(all)) add(span(n), 'code', name, all)
      n.templateSpans.forEach((t) => walk(t.expression, name))
      return
    }
    ts.forEachChild(n, (c) => walk(c, name))
  }
  walk(tree, '')
}

/** Every file with words in it: `[{ file, words }]`. */
export function everyWord(part = '') {
  return files(SRC)
    .map((path) => ({ path, file: relative(SRC, path) }))
    .filter(({ file }) => !SKIP.some((s) => file.startsWith(s)) && file.includes(part))
    .sort((a, b) => a.file.localeCompare(b.file))
    .map(({ path, file }) => ({ file, path, words: wordsOf(path) }))
    .filter(({ words }) => words.length > 0)
}

/** Typed quotes made curly, and three dots one, in one piece of source. */
export function curl(piece, quoted) {
  let s = piece.replace(/(\w)\\?'(\w)/g, '$1’$2').replace(/(s)\\?'(?=[\s,.;:)]|$)(?!$)/g, '$1’')
  s = s.replace(/\.\.\./g, '…')
  if (quoted !== '"') s = s.replace(/(^|[\s([{])"(?=\S)/g, '$1“').replace(/"/g, '”')
  return s
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2)
  const part = args.find((a) => !a.startsWith('--')) ?? ''
  const all = everyWord(part)
  if (args.includes('--quotes')) {
    let changed = 0
    for (const { path, words } of all) {
      let source = readFileSync(path, 'utf8')
      for (const w of [...words].sort((a, b) => b.start - a.start)) {
        const piece = source.slice(w.start, w.end)
        // Only the words of a template string, never the code between them.
        const quote = w.kind === 'text' ? '' : piece[0]
        const inner = quote && /['"`]/.test(quote) ? piece.slice(1, -1) : piece
        const curled =
          quote === '`'
            ? inner
                .split(/(\$\{(?:[^{}]|\{[^{}]*\})*\})/)
                .map((p) => (p.startsWith('${') ? p : curl(p, quote)))
                .join('')
            : curl(inner, quote)
        if (curled === inner) continue
        const out = inner === piece ? curled : `${quote}${curled}${quote}`
        source = source.slice(0, w.start) + out + source.slice(w.end)
        changed++
      }
      writeFileSync(path, source)
    }
    console.log(`${changed} pieces of text curled`)
  } else if (args.includes('--json')) {
    for (const { file, words } of all)
      for (const w of words) console.log(JSON.stringify({ file, ...w }))
  } else {
    for (const { file, words } of all) {
      console.log(`\n${file}`)
      for (const w of words)
        console.log(`  ${w.line}\t${w.kind}${w.name ? `:${w.name}` : ''}\t${w.text}`)
    }
  }
}

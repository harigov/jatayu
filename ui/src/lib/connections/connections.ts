// Connections, the pure half: what the panel and the store work out from a
// view without asking the backend. No runes, so `ui/scripts/*.test.mjs` can
// import it directly. See `docs/plans/connections.md`.

import type { CatchPort } from '../accounts/oauth-catch'
import type {
  McpConnection,
  ConnectionAuth,
  ConnectionCategory,
  ConnectionPreset,
  ConnectionPresetNeed,
  ConnectionSecretsPatch,
  ConnectionStatus,
  ConnectionTransport,
  ConnectionView,
  RemoteTool,
  ToolPolicy,
} from '../types'

/** What the "add" form holds while it is being filled in. */
export interface ConnectionForm {
  /** The preset it started from. */
  preset: string | null
  name: string
  transport: ConnectionTransport
  auth: ConnectionAuth
  /** Values typed into the form's secret fields, sent with the add. */
  secrets: ConnectionSecretsPatch
}

/** The word beside a connection in the list. */
export function statusLabel(status: ConnectionStatus): string {
  switch (status) {
    case 'off':
      return 'Off'
    case 'needsSetup':
      return 'Needs setup'
    case 'needsSignIn':
      return 'Sign in needed'
    case 'error':
      return 'Not working'
    case 'ready':
      return 'Ready'
    case 'unknown':
      return 'Not checked yet'
  }
}

/** What a tool nobody has chosen for gets: read-only runs, the rest asks.
 *  The hints are the server's claim and nothing more, which is why a person
 *  can change any of them; but a tool that says it destroys things never
 *  runs unasked, whatever else it says. */
export function defaultPolicy(tool: RemoteTool): ToolPolicy {
  return tool.hints.readOnly === true && tool.hints.destructive !== true ? 'allow' : 'ask'
}

/** The policy in force for `tool` on `connection`. */
export function effectivePolicy(connection: McpConnection, tool: RemoteTool): ToolPolicy {
  return connection.policies[tool.name] ?? defaultPolicy(tool)
}

/** A copy that shares nothing with `value`. Not `structuredClone`: a preset
 *  read out of a store is a reactive proxy, which that refuses. */
function copy<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

// ── Choosing a service ───────────────────────────────────────────────────

/** The heading over each kind of service. */
const CATEGORIES: Record<ConnectionCategory, string> = {
  work: 'Projects, documents and files',
  talk: 'Messages and meetings',
  code: 'Code and hosting',
  watch: 'Monitoring',
  customers: 'Sales, support and marketing',
  money: 'Money',
  data: 'Data',
  life: 'Home and life',
  automation: 'Many services at once',
  other: 'Anything else',
}

/** Services under one heading, or with none for what a search found. */
export interface PresetGroup {
  category: ConnectionCategory | null
  title: string | null
  presets: ConnectionPreset[]
}

/** A server from before there were headings sends none, and a later one may
 *  send one this does not know. */
function categoryOf(preset: ConnectionPreset): ConnectionCategory {
  const sent = preset.category
  return sent && sent in CATEGORIES ? sent : 'other'
}

/** Whether a preset is one of the blank forms, for a service not listed. */
export function isBlank(preset: ConnectionPreset): boolean {
  return preset.key.startsWith('custom-')
}

/** What can be added from here: nothing that runs a program where programs
 *  can't be added, and nothing that talks to this computer where there is no
 *  computer of the person's own behind the vault. */
export function offeredPresets(
  presets: ConnectionPreset[],
  from: { mayAddPrograms: boolean; ownComputer: boolean },
): ConnectionPreset[] {
  return presets.filter((p) => {
    if (p.transport.type === 'stdio') return from.mayAddPrograms
    return from.ownComputer || !onThisComputer(p.transport.url)
  })
}

function onThisComputer(url: string): boolean {
  try {
    return isLoopback(new URL(url).hostname)
  } catch {
    return false
  }
}

/** Lower case, without accents or punctuation, as words. */
function words(text: string): string[] {
  return text
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean)
}

/** How well `preset` answers one typed word: 0 for not at all. */
function wordScore(preset: ConnectionPreset, word: string): number {
  const name = words(preset.name)
  if (name.join('').startsWith(word)) return 5
  if (name.some((w) => w.startsWith(word))) return 4
  const also = (preset.also ?? []).flatMap((a) => [...words(a), words(a).join('')])
  if (also.some((w) => w.startsWith(word))) return 3
  if (words(CATEGORIES[categoryOf(preset)]).some((w) => w.startsWith(word))) return 2
  return words(preset.description).some((w) => w.startsWith(word)) ? 1 : 0
}

/** The services under their headings; or, with something typed, the ones that
 *  answer every word of it, the closest first and under no heading. The blank
 *  forms are left out of a search, which offers them itself. */
export function presetGroups(presets: ConnectionPreset[], query: string): PresetGroup[] {
  const typed = words(query)
  if (typed.length === 0) {
    return (Object.keys(CATEGORIES) as ConnectionCategory[])
      .map((category) => ({
        category,
        title: CATEGORIES[category],
        presets: presets.filter((p) => categoryOf(p) === category),
      }))
      .filter((g) => g.presets.length > 0)
  }
  // "git lab" and "gitlab" are the same thing to whoever types them.
  const whole = typed.join('')
  const found = presets
    .filter((p) => !isBlank(p))
    .map((preset) => {
      const scores = typed.map((w) => wordScore(preset, w))
      const each = scores.every((n) => n > 0) ? scores.reduce((a, b) => a + b, 0) / typed.length : 0
      return { preset, score: Math.max(each, typed.length > 1 ? wordScore(preset, whole) : 0) }
    })
    .filter((f) => f.score > 0)
    // A stable sort, so equals stay in the catalogue's order.
    .sort((a, b) => b.score - a.score)
  return found.length > 0
    ? [{ category: null, title: null, presets: found.map((f) => f.preset) }]
    : []
}

/** What adding it will take, said before it is chosen. */
export function effortLabel(preset: ConnectionPreset, place: string): string {
  if (preset.transport.type === 'stdio') return `Runs a program on ${place}`
  const required = preset.needs.filter((n) => !n.optional).map((n) => n.kind)
  if (required.includes('clientId')) return 'Needs an app you set up there'
  if (required.includes('token') || required.includes('header')) return 'Needs a key from there'
  if (isBlank(preset)) return 'Needs its address'
  if (preset.auth.type === 'oAuth') return 'Sign in with your account'
  return onThisComputer(preset.transport.url) ? `Runs on ${place}` : 'Nothing to sign in to'
}

/** What there is to know before adding it: that it signs in in the browser,
 *  where nothing on the form says so, and the catalogue's own words. */
export function presetNote(preset: ConnectionPreset): string {
  const justSignIn =
    preset.auth.type === 'oAuth' &&
    !isBlank(preset) &&
    !preset.needs.some((n) => n.kind === 'clientId')
  // "GitLab (self-managed)" is an account at GitLab.
  const service = preset.name.replace(/ \(.*\)$/, '')
  const signIn = `Add it, then sign in with your ${service} account in the browser.`
  return [justSignIn ? signIn : '', preset.help].filter(Boolean).join(' ')
}

// ── The address ──────────────────────────────────────────────────────────

const GAP = /\{([a-z-]+)\}/g

/** What was typed for each gap, by its name. */
type Typed = Record<string, string>

/** What stands in `template`'s gap `name`, which begins at `at`; empty for
 *  one still to be filled. */
type GapValue = (template: string, name: string, at: number, typed: Typed) => string

/**
 * In the address. Somebody asked for their site pastes what is in the
 * browser's address bar, so in the host a whole address does as well as a
 * name: the scheme, the path and the part the template already has are taken
 * off. The server is often at a host of its own beside that one
 * (acme.chargebee.com, acme.mcp.chargebee.com), and then it is the first word
 * that is theirs.
 */
const inAddress: GapValue = (template, name, at, typed) => {
  const text = (typed[name] ?? '').trim()
  if (/^[a-z]+:\/\/.*[/?#]/i.test(template.slice(0, at))) {
    return encodeURIComponent(text.replace(/^\/+|\/+$/g, ''))
  }
  const host = text
    .replace(/^[a-z][a-z0-9+.-]*:\/\//i, '')
    .split(/[/?#]/)[0]!
    .split('@')
    .pop()!
    .toLowerCase()
  const rest = template.slice(at + name.length + 2).split(/[/?#{]/)[0]!
  if (!rest.startsWith('.')) return host
  if (host.endsWith(rest)) return host.slice(0, -rest.length)
  const domain = rest.split('.').slice(-2).join('.')
  return host.endsWith(`.${domain}`) ? host.split('.')[0]! : host
}

/** In a program's arguments, which take what was typed as it is: nothing but
 *  the program reads them. */
const inArgument: GapValue = (_template, name, _at, typed) => (typed[name] ?? '').trim()

function fill(template: string, typed: Typed, value: GapValue): string {
  return template.replace(
    GAP,
    (gap: string, name: string, at: number) => value(template, name, at, typed) || gap,
  )
}

/** `template` with what was typed for its gaps, `{account}`. One left empty
 *  stays as it is, for `formProblem` to ask for. */
export function fillAddress(template: string, typed: Typed): string {
  return fill(template, typed, inAddress)
}

/** The same for a program's arguments. */
export function fillArgs(template: string[], typed: Typed): string[] {
  return template.map((arg) => fill(arg, typed, inArgument))
}

/** Whether `template` has the gap `name`. */
export function hasGap(template: string, name: string): boolean {
  return template.includes(`{${name}}`)
}

/** A template and what fills it. */
export interface Filled<T> {
  template: T
  typed: Typed
}

/**
 * A filled template once somebody has changed the text by hand to `text`:
 * filling what this answers gives `text` again, so that what they changed is
 * still there when a gap is typed in next.
 *
 * One edit replaces one stretch of text. Inside a gap's value it is a new
 * value for that gap, where it can be; over the edge of one, the gap is gone
 * and its text is only text.
 */
function rewritten(from: Filled<string>, text: string, value: GapValue): Filled<string> {
  const { template, typed } = from
  // Each gap, where it is in the template and where its value is in the text.
  const gaps: { name: string; start: number; end: number }[] = []
  let shift = 0
  for (const m of template.matchAll(GAP)) {
    const shown = value(template, m[1]!, m.index, typed) || m[0]
    const start = m.index + shift
    gaps.push({ name: m[1]!, start, end: start + shown.length })
    shift += shown.length - m[0].length
  }
  const before = fill(template, typed, value)
  const first = sharedStart(before, text)
  const backwards = (s: string) => s.slice(first).split('').reverse()
  const last = sharedStart(backwards(before), backwards(text))
  const end = before.length - last

  for (const gap of gaps.filter((g) => g.start <= first && end <= g.end)) {
    const now = text.slice(gap.start, gap.end + text.length - before.length)
    // Written beside one still to be filled, which it is no value for.
    if (hasGap(now, gap.name)) continue
    const next = { template, typed: { ...typed, [gap.name]: now } }
    if (fill(template, next.typed, value) === text) return next
  }

  const kept = gaps.filter((g) => g.end <= first || end <= g.start)
  let out = ''
  let done = 0
  for (const gap of kept) {
    const by = gap.end <= first ? 0 : text.length - before.length
    out += `${text.slice(done, gap.start + by)}{${gap.name}}`
    done = gap.end + by
  }
  return { template: out + text.slice(done), typed: only(typed, kept) }
}

/** How many of `a` and `b` are the same from the start. */
function sharedStart<T>(a: ArrayLike<T>, b: ArrayLike<T>): number {
  let n = 0
  while (n < a.length && n < b.length && a[n] === b[n]) n += 1
  return n
}

function only(typed: Typed, kept: { name: string }[]): Typed {
  return Object.fromEntries(Object.entries(typed).filter(([n]) => kept.some((g) => g.name === n)))
}

/** `from` once the address it fills was changed by hand to `url`. */
export function editedAddress(from: Filled<string>, url: string): Filled<string> {
  return rewritten(from, url, inAddress)
}

/** `from` once the arguments it fills were changed by hand to `args`. */
export function editedArgs(from: Filled<string[]>, args: string[]): Filled<string[]> {
  const before = fillArgs(from.template, from.typed)
  const first = sharedStart(before, args)
  const last = sharedStart(before.slice(first).reverse(), args.slice(first).reverse())
  const tail = from.template.slice(before.length - last)
  const changed = args.slice(first, args.length - last)
  let { typed } = from
  // One argument changed is a change within it; any more, and they are new.
  if (changed.length === 1 && before.length - last - first === 1) {
    const now = rewritten({ template: from.template[first]!, typed }, changed[0]!, inArgument)
    changed[0] = now.template
    typed = { ...typed, ...now.typed }
  }
  const template = [...from.template.slice(0, first), ...changed, ...tail]
  const kept = template.flatMap((arg) => [...arg.matchAll(GAP)].map((m) => ({ name: m[1]! })))
  return { template, typed: only(typed, kept) }
}

/** The address at another of a service's places, with whatever was added by
 *  hand to the end of the one before. */
export function movedTo(place: string, from: string, template: string): string {
  return template.startsWith(from) ? place + template.slice(from.length) : place
}

/** The first of `preset`'s gaps that `transport` still has. */
function emptyGap(
  transport: ConnectionTransport,
  preset: ConnectionPreset | null,
): ConnectionPresetNeed | undefined {
  const text = transport.type === 'http' ? transport.url : transport.args.join(' ')
  return preset?.needs.find((n) => n.kind === 'address' && !!n.name && hasGap(text, n.name))
}

// ── Coming back from a sign-in ───────────────────────────────────────────

/** `SIGN_IN_PORT` in `jatayu_core::connection`: where a sign-in comes back to
 *  when the service has to know beforehand. Never changes. */
export const SIGN_IN_PORT = 33418

/** Whether the service at `transport` takes `localhost` by name: by its host,
 *  so that a connection made by hand is treated the same. `hosts` is the
 *  view's `localhostOnly`, read as `comes_back_to_localhost` in
 *  `jatayu_core::connection` reads it: one that starts with a dot is every
 *  host that ends with it. */
export function namesLocalhost(
  hosts: string[] | undefined,
  transport: ConnectionTransport,
): boolean {
  if (!hosts || transport.type !== 'http') return false
  try {
    // A gap still to be filled is a name like any other.
    const host = new URL(transport.url.trim().replace(GAP, 'x')).hostname
    return hosts.some((by) => host === by || (by.startsWith('.') && host.endsWith(by)))
  } catch {
    return false
  }
}

/** The port this device listens on for a connection's sign-in. The one the
 *  service was told is the only one that will do; otherwise the usual one is
 *  asked for first, for services that read addresses to the letter. */
export function signInPort(
  connection: McpConnection | undefined,
  localhostOnly?: string[],
): CatchPort | undefined {
  if (connection?.auth.type !== 'oAuth') return undefined
  const fixed = connection.auth.redirectPort
  return {
    port: fixed ?? SIGN_IN_PORT,
    only: !!fixed,
    byName: namesLocalhost(localhostOnly, connection.transport),
  }
}

/** The return address to write down in an app made at a service, or `null`
 *  when it need not be known beforehand. `server` is the address of a server
 *  that takes the answers itself, which a browser signed in to it uses; an app
 *  catches its own. */
export function returnAddress(
  auth: ConnectionAuth,
  server: string | null | undefined,
  inBrowser: boolean,
  byName = false,
): string | null {
  if (auth.type !== 'oAuth') return null
  if (inBrowser && server) return server
  const host = byName ? 'localhost' : '127.0.0.1'
  return auth.redirectPort ? `http://${host}:${auth.redirectPort}/callback` : null
}

// ── The form ─────────────────────────────────────────────────────────────

/** A fresh form from a preset: its transport and sign-in copied (not
 *  shared), its name as the connection's name -- made unique against
 *  `taken` by adding " 2", " 3"… -- and no secrets. */
export function formFromPreset(preset: ConnectionPreset, taken: string[]): ConnectionForm {
  const used = new Set(taken.map((n) => n.trim().toLowerCase()))
  let name = preset.name
  for (let n = 2; used.has(name.trim().toLowerCase()); n += 1) name = `${preset.name} ${n}`
  return {
    preset: preset.key,
    name,
    transport: copy(preset.transport),
    auth: copy(preset.auth),
    secrets: {},
  }
}

/** `label` as the end of a sentence's object: "Client ID" is "client ID",
 *  "Personal access token" is "personal access token". A name keeps its
 *  capital: "API key", "GitLab address", and `service`'s own. */
function asWords(label: string, service = ''): string {
  const t = label.trim()
  const first = t.split(' ')[0]!
  const named = first !== '' && service.split(' ').includes(first)
  return named || /^\S+[A-Z]/.test(t) ? t : t.charAt(0).toLowerCase() + t.slice(1)
}

/** Whether plain HTTP is allowed to `host`: only this computer, since a
 *  token sent in the clear anywhere else is a token given away. */
function isLoopback(host: string): boolean {
  const h = host.toLowerCase()
  return h === 'localhost' || h === '127.0.0.1' || h === '[::1]' || h === '::1'
}

/** Why an address cannot be used, or `null`. */
function addressProblem(raw: string): string | null {
  const text = raw.trim()
  if (!text) return 'Enter the server’s web address.'
  let url: URL
  try {
    url = new URL(text)
  } catch {
    return 'That isn’t a web address. It should start with https://.'
  }
  if (url.protocol === 'https:') return null
  if (url.protocol === 'http:') {
    return isLoopback(url.hostname)
      ? null
      : 'An http:// address only works on this computer. Use https:// for anything else.'
  }
  return 'The address must start with https://.'
}

/** Why a form cannot be saved yet, or `null`: a name, a URL or command, and
 *  every non-optional need of `preset` filled in. */
export function formProblem(form: ConnectionForm, preset: ConnectionPreset | null): string | null {
  const name = form.name.trim()
  if (!name) return 'Give the connection a name.'
  if (name.length > 80) return 'A name can be at most 80 characters.'

  // A gap nobody has filled is asked for by name, before the address that has
  // it is called wrong.
  const gap = emptyGap(form.transport, preset)
  if (gap) return `Enter the ${asWords(gap.label, preset?.name)}.`

  if (form.transport.type === 'http') {
    const problem = addressProblem(form.transport.url)
    if (problem) return problem
  } else if (!form.transport.command.trim()) {
    return 'Enter the command to run.'
  }

  for (const need of preset?.needs ?? []) {
    if (need.optional || need.kind === 'address') continue
    const words = asWords(need.label, preset?.name)
    let filled: boolean
    switch (need.kind) {
      case 'clientId':
        filled = form.auth.type === 'oAuth' && !!form.auth.clientId?.trim()
        break
      case 'clientSecret':
        filled = !!form.secrets.clientSecret?.trim()
        break
      case 'token':
        filled = !!form.secrets.bearer?.trim()
        break
      case 'header':
        filled = !!need.name && !!form.secrets.headers?.[need.name]?.trim()
        break
      case 'env':
        filled = !!need.name && !!form.secrets.env?.[need.name]?.trim()
        break
    }
    if (!filled) return `${need.plain ? 'Enter' : 'Paste'} the ${words}.`
  }
  return null
}

/** The longest a command line gets in the list before it is cut. */
const SUMMARY_MAX = 60

/** One line for the list: the host of a URL, or the command and its
 *  arguments. */
export function transportSummary(transport: ConnectionTransport): string {
  if (transport.type === 'http') {
    const text = transport.url.trim()
    try {
      const url = new URL(text)
      return url.host + (url.pathname === '/' ? '' : url.pathname)
    } catch {
      return text
    }
  }
  const line = [transport.command.trim(), joinArgs(transport.args)].filter(Boolean).join(' ')
  return line.length > SUMMARY_MAX ? `${line.slice(0, SUMMARY_MAX - 1).trimEnd()}…` : line
}

/** A command line split the way a shell would for plain words and quotes
 *  ("..." and '...'), without expanding anything. Inside double quotes a
 *  backslash escapes a quote or another backslash; inside single quotes
 *  nothing is special; outside, a backslash escapes a space or a quote and
 *  is otherwise just a backslash, so a Windows path survives. A quote left
 *  open runs to the end of the line. */
export function splitArgs(line: string): string[] {
  const out: string[] = []
  let word = ''
  // A quoted empty string is a word even though it holds nothing.
  let inWord = false
  let quote: '"' | "'" | null = null
  for (let i = 0; i < line.length; i += 1) {
    const c = line[i]!
    const next = line[i + 1] ?? ''
    if (quote === "'") {
      if (c === "'") quote = null
      else word += c
    } else if (quote === '"') {
      if (c === '"') quote = null
      else if (c === '\\' && (next === '"' || next === '\\')) word += line[++i] ?? ''
      else word += c
    } else if (c === '"' || c === "'") {
      quote = c
      inWord = true
    } else if (c === '\\' && /[\s"']/.test(next)) {
      word += line[++i] ?? ''
      inWord = true
    } else if (/\s/.test(c)) {
      if (inWord) out.push(word)
      word = ''
      inWord = false
    } else {
      word += c
      inWord = true
    }
  }
  if (inWord) out.push(word)
  return out
}

/** The inverse of `splitArgs`: quoted where a word needs it. Single quotes
 *  by preference, since nothing inside them is special; a word that holds a
 *  single quote goes in double quotes with its quotes and backslashes
 *  escaped. */
export function joinArgs(args: string[]): string {
  return args
    .map((arg) => {
      // A trailing backslash would escape the space that follows it.
      if (arg !== '' && !/[\s"']/.test(arg) && !arg.endsWith('\\')) return arg
      if (!arg.includes("'")) return `'${arg}'`
      return `"${arg.replace(/[\\"]/g, '\\$&')}"`
    })
    .join(' ')
}

/** Whether the connection signs in with OAuth (and so has Sign in / Sign
 *  out buttons). */
export function usesOAuth(view: ConnectionView): boolean {
  return view.connection.auth.type === 'oAuth'
}

/** The connection's tools in the server's order, with the policy in force
 *  for each, filtered by `query` (case-insensitive, against name, title and
 *  description; empty keeps all). `chosen` is whether the person set it,
 *  rather than the tool's own hints. */
export function toolRows(
  view: ConnectionView,
  query: string,
): { tool: RemoteTool; policy: ToolPolicy; chosen: boolean }[] {
  const q = query.trim().toLowerCase()
  return view.state.tools
    .filter(
      (tool) =>
        !q ||
        tool.name.toLowerCase().includes(q) ||
        (tool.title ?? '').toLowerCase().includes(q) ||
        tool.description.toLowerCase().includes(q),
    )
    .map((tool) => ({
      tool,
      policy: effectivePolicy(view.connection, tool),
      chosen: tool.name in view.connection.policies,
    }))
}

/** A patch with only what was meant: `bearer` and `clientSecret` typed and
 *  then emptied again are "nothing typed", not "remove it" -- removing is
 *  its own button -- while an empty header or variable value is the one
 *  way a removed row says so. */
export function cleanPatch(patch: ConnectionSecretsPatch): ConnectionSecretsPatch {
  const out: ConnectionSecretsPatch = {}
  if (patch.bearer) out.bearer = patch.bearer
  if (patch.clientSecret) out.clientSecret = patch.clientSecret
  if (patch.headers && Object.keys(patch.headers).length > 0) out.headers = { ...patch.headers }
  if (patch.env && Object.keys(patch.env).length > 0) out.env = { ...patch.env }
  return out
}

// Thursday 16:40 in Mail: staging for thu-mail, and the world the note, the
// folder and Mail are shot in.
//
// Sam's world is the roll call's (rollcall-stage.mjs): the same accounts,
// editors, printer and sailing club, so Thursday's inbox is Monday's four days
// on. Its rewrites of the served mock modules are used here one by one, with
// three things on top: Sam's own addresses in place of the seed's two real
// mail providers, in every module that holds them; Ana's address; and a handle
// on the live mail seed, so a thread can be added that holds only Ana's new
// message. Nothing in ui/ is changed. Each edit must apply and each module must
// have been asked for, or the run stops: a silent miss would put a real brand
// on film.

import { TRANSFORMS } from './rollcall-stage.mjs'

const OWN = [
  ['me@gmail.com', 'sam@studio.weatherby.example.com'],
  ['me@fastmail.com', 'sam@weatherby.example.com'],
]
const ANA = [['ana@example.com', 'ana@ferreira.example.com']]
/** Which of those each module holds: a miss is an error. */
const SWAPS = {
  'mock-mail.ts': [OWN[0], OWN[1]],
  'mock-db.ts': OWN,
  'mock-calendar.ts': [...OWN, ...ANA],
  'mock-mailwrite.ts': OWN,
  'mock-meeting-brief.ts': [OWN[0]],
}
/** What must be left of nobody's: checked in every module that is served. */
const NEVER = ['me@gmail.com', 'me@fastmail.com']
/** Code added to a module's end, before its source map comment. */
const APPEND = {
  'mock-mail.ts': 'export const __film = { seed, drafts, ME, mailboxId, nextId };',
  // Sam has "Writing help" off for the studio's mail: three suggested replies
  // under Ana's question ("Sounds good") would answer it before Sam does.
  'mock-db.ts': `;(() => {
    const studio = accounts.find((a) => a.id === 'acct-google')
    studio.mailAi = { ...studio.mailAi, writing: false }
  })();`,
}

const files = [...new Set([...Object.keys(TRANSFORMS), ...Object.keys(SWAPS)])]
const did = new WeakMap()

function edited(file, js) {
  if (TRANSFORMS[file]) js = TRANSFORMS[file](js)
  for (const [from, to] of SWAPS[file] ?? []) {
    if (!js.includes(from)) throw new Error(`${file}: "${from}" is not there any more`)
    js = js.split(from).join(to)
  }
  for (const s of NEVER) if (js.includes(s)) throw new Error(`${file}: "${s}" is still there`)
  if (!APPEND[file]) return js
  const map = js.lastIndexOf('\n//# sourceMappingURL=')
  return map < 0 ? `${js}\n${APPEND[file]}\n` : `${js.slice(0, map)}\n${APPEND[file]}\n${js.slice(map)}`
}

/** Install every rewrite on `context`. Call before the page loads, and checkWorld after. */
export async function installWorld(context) {
  const done = new Map()
  did.set(context, done)
  for (const file of files) {
    await context.route(new RegExp(`/src/lib/mock/${file.replace('.', '\\.')}(\\?|$)`), async (route) => {
      const res = await route.fetch()
      const js = await res.text()
      let body = js
      try {
        body = edited(file, js)
        done.set(file, 'ok')
      } catch (e) {
        done.set(file, String(e?.message ?? e))
      }
      await route.fulfill({ response: res, body, headers: { ...res.headers(), 'cache-control': 'no-store' } })
    })
  }
}

/** Throws unless every module was asked for and rewritten. */
export function checkWorld(context) {
  const done = did.get(context) ?? new Map()
  const bad = files.filter((f) => done.get(f) !== 'ok').map((f) => done.get(f) ?? `${f} was never asked for`)
  if (bad.length) throw new Error(`thursday stage:\n${bad.join('\n')}`)
}

// ── What is said ────────────────────────────────────────────────────────

export const ANA_ADDR = { name: 'Ana Ferreira', email: 'ana@ferreira.example.com' }
export const SUBJECT = 'Today'
export const ANA_HTML =
  '<p>Hi Sam,</p>' +
  '<p>Lovely chat today! When can we pick this up next week — and what was that Seneca thing you mentioned?</p>' +
  '<p>Ana</p>'
export const ASK = 'Draft a reply: two times next week, the Seneca point, and a link to the letter.'
export const LETTER_URL = 'https://openletters.example/seneca/letter-1'
/** The body_html the model writes for draft_reply: paragraphs. */
export const DRAFT_HTML =
  '<p>Hi Ana, lovely to see you too. Tuesday at 10:00 or Wednesday at 15:00 both work for me.</p>' +
  '<p>The Seneca thing: he argues we don’t lack time, we waste it — the trick is to claim it back. ' +
  `It’s his first letter, On saving time: <a href="${LETTER_URL}">${LETTER_URL.replace('https://', '')}</a></p>` +
  '<p>Sam</p>'
export const REPLY =
  'Drafted a reply to Ana, under her email: Tuesday at 10:00 or Wednesday at 15:00 (both free on your calendar), ' +
  'Seneca’s point in a sentence, and a link to his first letter, On saving time. It’s not sent — have a look first.'

/**
 * `compose::paragraphs_as_lines` (crates/jatayu-core/src/mail/compose.rs), as
 * run_draft_reply applies it before saving: an empty <p></p> between two
 * paragraphs that touch, since the editor takes a <p> for a line.
 */
export function paragraphsAsLines(html) {
  return html.replace(/<\/p>\s*<p>/g, '</p><p></p><p>')
}

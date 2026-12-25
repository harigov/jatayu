// How Jatayu speaks: the parts of docs/plans/words.md a machine can check.
//
// Every word a person can read is taken out of the source by `words.mjs`, and
// refused here when it is one the guide rules out: a retired name for a thing,
// an engineer's word, a dash, a straight apostrophe, a British spelling. The
// help pages are held to the same list. What is let off is listed by file with
// its reason, and a file that no longer needs letting off is an error too.
//
// `node scripts/words.test.mjs --list [part of a path]` prints every finding.

import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { SRC, everyWord } from './words.mjs'

/** What is refused, and what to say instead. */
const RULES = {
  dash: [/\w\s*—\s*\w|\s--\s/, 'a period, a comma or a colon'],
  quote: [/[A-Za-z]'[A-Za-z]|(^|\s)"\w|\w"(\s|[.,]|$)/, 'curly quotes'],
  dots: [/\.\.\./, 'one ellipsis character'],
  spelling: [
    /\b(colou?rs?(?<=our|ours)|favourit\w+|organis\w+|categoris\w+|summaris\w+|recognis\w+|cancelled|cancelling|grey|minimise|maximise|behaviour\w*|centre|catalogue|licence|analyse\w*|apologis\w+|customis\w+|synchronis\w+|prioritis\w+)\b/i,
    'American spelling',
  ],
  filler: [/\b(please|successfully|simply|in order to|utili[sz]e)\b/i, 'nothing'],
  shout: [/[a-z]!(\s|$)/, 'a period'],
  overview: [/\b(dashboard)\b/i, 'Home, or Overview for the front of an app'],
  todo: [/\bto-?dos?\b/i, 'task'],
  models: [
    /\b(large|medium|small|decision) models?\b|\bLarge\b.*\bMedium\b.*\bSmall\b/i,
    'Deep, Everyday, Fast, Sorting',
  ],
  retired: [
    /\b(soul|dream(ing|s|t)?|wake word|siddhis?|corner card|standing requests?|quick asks?|proactive(ly)?|proposals?|digest)\b/i,
    'the word in the table',
  ],
  engine: [
    /\b(payload|endpoint|embedding|ciphertext|schema|cron|LLM|sealed|unsealed|in the clear|backend|localhost)\b/i,
    'what it means to somebody',
  ],
  tick: [/\b(un)?tick(ed|ing|s)?\b/i, 'check'],
  sorted: [/\b(uncategori[sz]ed|unsorted)\b/i, 'No category'],
  body: [/\b(masculine|feminine)\b/i, 'what it looks like'],
}

/** Files let off a rule, and why. */
const EXCEPT = {
  quote: {
    'lib/shell/screen.svelte.ts': 'told to the assistant, not to a person',
    'lib/practice/practice.svelte.ts': 'told to the assistant, not to a person',
    'lib/ui/pull-refresh.ts': 'a drawing, as markup',
    'components/mail/MailFollowUpBanner.svelte': 'told to the model, not to a person',
  },
  spelling: {
    'lib/mail/mailbody.ts': 'the names of web colors',
    'components/mail/MailFollowUpBanner.svelte': 'told to the model, not to a person',
  },
  overview: { 'components/settings/pages/MoneySettingsPanel.svelte': 'Plaid’s own name for it' },
  retired: { 'components/health/HealthSleep.svelte': 'what sleepers do' },
}

/** What people type to find a page is their word, not ours: a setting's
 *  search words are kept in lowercase beside its label. */
const searched = (file, text) => file === 'lib/settings/settings-map.ts' && !/[A-Z.]/.test(text)

const list = process.argv.includes('--list')
const part = process.argv.slice(2).find((a) => !a.startsWith('--')) ?? ''

const help = readdirSync(join(SRC, 'help')).map((f) => ({
  file: `help/${f}`,
  words: readFileSync(join(SRC, 'help', f), 'utf8')
    .split('\n')
    // So are the words a page is found by, in the lines at its head.
    .flatMap((text, i) =>
      /^(words|app|settings): |^---$|^\|( ---)+/.test(text) ? [] : [{ line: i + 1, text }],
    ),
}))

const found = []
const used = new Set()
for (const { file, words } of [...everyWord(part), ...help.filter((h) => h.file.includes(part))])
  for (const { line, text } of words.filter((w) => !searched(file, w.text)))
    for (const [rule, [pattern, instead]] of Object.entries(RULES)) {
      const said = pattern.exec(text)
      if (!said) continue
      if (EXCEPT[rule]?.[file]) used.add(`${rule} ${file}`)
      else found.push({ rule, file, line, said: said[0].trim(), text, instead })
    }

if (list) {
  for (const f of found)
    console.log(`${f.rule}\t${f.file}:${f.line}\t${f.said}\t${f.text.slice(0, 160)}`)
  console.log(`${found.length} found`)
} else {
  const stale = part
    ? []
    : Object.entries(EXCEPT).flatMap(([rule, files]) =>
        Object.keys(files)
          .filter((f) => !used.has(`${rule} ${f}`))
          .map((f) => `${rule}: ${f}`),
      )
  for (const f of found)
    console.error(
      `✗ ${f.file}:${f.line} says “${f.said}”: use ${f.instead}\n    ${f.text.slice(0, 160)}`,
    )
  for (const s of stale) console.error(`✗ no longer needs letting off: ${s}`)
  if (found.length || stale.length) {
    console.error(`\n${found.length + stale.length} words checks failed (docs/plans/words.md)`)
    process.exitCode = 1
  } else console.log('words: all checks passed')
}

/** The languages whose ways of writing have codes of their own. */
const WAYS_OF_WRITING: Record<string, string> = { nb: 'no', nn: 'no', kmr: 'ku', ckb: 'ku' }

/** The part of a code that names the language: "en" of "en-GB", "sr" of
 *  "sr_latn", "no" of "nb"; '' of no code at all. The same rule as
 *  `primary_language` in the service. */
export function primaryLanguage(code: string | null | undefined): string {
  const primary = (code ?? '').trim().split(/[-_]/)[0]!.toLowerCase()
  return WAYS_OF_WRITING[primary] ?? primary
}

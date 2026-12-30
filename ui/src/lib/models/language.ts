/** The part of a code that names the language: "en" of "en-GB", "sr" of
 *  "sr_latn"; '' of no code at all. The same rule as `primary_language` in the
 *  service. */
export const primaryLanguage = (code: string | null | undefined) =>
  (code ?? '').trim().split(/[-_]/)[0]!.toLowerCase()

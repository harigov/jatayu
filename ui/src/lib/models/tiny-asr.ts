// TinyASR's packs: the one recogniser that is downloaded by the language. The
// service lists each pack among the speech models, told apart by the codes it
// hears (`languageCodes`); what the settings offer from them is worked out
// here.

import type { LocalModel, LocalModelInfo } from '../types'
import { primaryLanguage } from './language'

const packsIn = (models: LocalModelInfo[]) => models.filter((m) => m.languageCodes)

export const hears = (pack: LocalModelInfo, language: string) =>
  pack.languageCodes!.some((code) => primaryLanguage(code) === primaryLanguage(language))

/** Whether `model` has anything downloaded to listen with: its own files, or
 *  for TinyASR any pack. */
export function isDownloaded(models: LocalModelInfo[], model: LocalModel): boolean {
  if (model === 'tinyAsr') return packsIn(models).some((p) => p.installed)
  return models.some((m) => m.id === model && m.installed)
}

/** The languages people write in more than one way, by the codes to ask for
 *  each: TinyASR writes down what it hears in the one it is told. */
const WRITTEN: Record<string, string[]> = {
  zh: ['zh-Hans', 'zh-Hant'],
  no: ['nb', 'nn'],
  sr: ['sr-Cyrl', 'sr-Latn'],
  uz: ['uz-Latn', 'uz-Cyrl'],
  ku: ['kmr', 'ckb'],
}

/** The language menu under TinyASR: detecting, then every language it has a
 *  pack for, by name. A saved code the list would not offer ("en-GB") is kept
 *  at the end, so the menu shows what is saved. */
export function tinyLanguages(
  models: LocalModelInfo[],
  saved: string | null | undefined,
): { value: string; label: string }[] {
  const names = new Intl.DisplayNames(['en'], { type: 'language', languageDisplay: 'standard' })
  const name = (code: string) => {
    try {
      return names.of(code) ?? code
    } catch {
      // Not a code at all: whatever was typed for another speech model.
      return code
    }
  }
  const heard = new Set(packsIn(models).flatMap((p) => p.languageCodes!.map(primaryLanguage)))
  const codes = new Set([...heard].flatMap((code) => WRITTEN[code] ?? code))
  const out = [...codes]
    .map((value) => ({ value, label: name(value) }))
    .sort((a, b) => a.label.localeCompare(b.label))
  if (saved && !codes.has(saved)) out.push({ value: saved, label: name(saved) })
  return [{ value: '', label: 'Detect among your downloads' }, ...out]
}

/** The packs to draw a download for: the one `language` is heard with first
 *  (a downloaded one, or else the first that has it, which is the one to
 *  fetch), then every other that is here or on its way, so that it can be
 *  stopped or deleted. */
export function packsToShow(
  models: LocalModelInfo[],
  language: string | null | undefined,
): LocalModelInfo[] {
  const packs = packsIn(models)
  const having = language ? packs.filter((p) => hears(p, language)) : []
  const wanted = having.find((p) => p.installed) ?? having[0]
  const others = packs.filter((p) => p !== wanted && (p.installed || p.progress || p.error))
  return wanted ? [wanted, ...others] : others
}

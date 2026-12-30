// Small, Medium and Large: a speech model and a voice that go together, picked
// with one press at the top of the Speech tab. What each size is for somebody
// who speaks a language, which size a draft is at, what picking one changes
// and what is left to download are worked out here.

import { LOCAL_RECOGNISERS } from '../meetings/meetings-format'
import type { LocalModel, LocalModelInfo, LocalVoice, SpeechConfig, VoiceConfig } from '../types'
import { primaryLanguage } from './language'
import { speaksLanguage, startingSpeaker } from './local-voices'
import { hears, isDownloaded, packsToShow } from './tiny-asr'

export type SpeechSize = 'small' | 'medium' | 'large'

/** A size as it is written down: the first of each list that is offered and
 *  has the language is what the size picks, or else the first offered. */
interface Plan {
  id: SpeechSize
  label: 'Small' | 'Medium' | 'Large'
  hears: readonly LocalModel[]
  speaks: readonly LocalVoice[]
  needs: string
}

const PLANS: readonly Plan[] = [
  {
    id: 'small',
    label: 'Small',
    hears: ['tinyAsr'],
    speaks: ['phonon', 'kokoro'],
    needs: 'Runs on any processor, in under half a gigabyte of memory.',
  },
  {
    id: 'medium',
    label: 'Medium',
    hears: ['cohereNano', 'tinyAsr'],
    speaks: ['chatterboxTurbo', 'zonos3Mini', 'caramel2'],
    needs: 'Best on a graphics card with 3 GB free.',
  },
  {
    id: 'large',
    label: 'Large',
    hears: ['cohereLarge', 'tinyAsr'],
    speaks: ['maya2', 'chatterboxTurbo', 'zonos3Mini'],
    needs: 'Best on a graphics card with 6 GB free.',
  },
]

/** A size as it is offered to one person. */
export interface Size extends Pick<Plan, 'id' | 'label' | 'needs'> {
  hears: LocalModel
  /** What it picks. */
  speaks: LocalVoice
  /** Its voices: any of these with what it hears is the size too, and no
   *  smaller one. */
  voices: LocalVoice[]
}

/** What the card holds that a size is about. */
type Draft = { speech?: SpeechConfig | null; voice?: VoiceConfig | null }

/** The sizes this copy lists both halves of, for somebody who speaks
 *  `language`. A pair that two of them have is the smaller's, and one left
 *  with no pair of its own is not a size. */
export function sizesFor(
  language: string | null | undefined,
  speech: LocalModelInfo[],
  voices: LocalModelInfo[],
): Size[] {
  const primary = primaryLanguage(language)
  // TinyASR is listed by its packs, each with the languages it hears.
  const offers = (model: LocalModel) =>
    model === 'tinyAsr' ? speech.some((m) => m.languageCodes) : speech.some((m) => m.id === model)
  const understands = (model: LocalModel) => {
    if (primary === '') return true
    if (model === 'tinyAsr') return speech.some((m) => m.languageCodes && hears(m, primary))
    return LOCAL_RECOGNISERS.find((m) => m.id === model)?.codes?.includes(primary) ?? true
  }
  const sizes: Size[] = []
  for (const { id, label, needs, ...plan } of PLANS) {
    const heard = plan.hears.filter(offers)
    const hears = heard.find(understands) ?? heard[0]
    const spoken = plan.speaks.filter((v) => voices.some((m) => m.id === v))
    const fluent = spoken.filter((v) => speaksLanguage(v, language))
    const own = (fluent.length ? fluent : spoken).filter(
      (v) => !sizes.some((s) => s.hears === hears && s.voices.includes(v)),
    )
    if (hears && own[0]) sizes.push({ id, label, needs, hears, speaks: own[0], voices: own })
  }
  return sizes
}

/** The one of `sizes` both choices belong to, or `undefined`: a mix of one's
 *  own, a provider, or nothing chosen. */
export function sizeOf(sizes: Size[], draft: Draft): Size | undefined {
  const t = draft.speech?.transcriber
  const s = draft.voice?.synthesiser
  if (t?.type !== 'local' || s?.type !== 'local') return undefined
  return sizes.find((size) => size.hears === t.model && size.voices.includes(s.voice))
}

/** The draft moved to `size`. The language and the speed stay, and so does the
 *  voice, with its speaker, when it is the one `size` picks or the draft is at
 *  `size` already. */
export function atSize(size: Size, draft: Draft): { speech: SpeechConfig; voice: VoiceConfig } {
  const language = draft.speech?.language ?? null
  const now = draft.voice?.synthesiser
  const stays = now?.type === 'local' && (now.voice === size.speaks || !!sizeOf([size], draft))
  return {
    speech: { transcriber: { type: 'local', model: size.hears }, language },
    voice: {
      synthesiser: stays
        ? now
        : {
            type: 'local',
            voice: size.speaks,
            speaker: startingSpeaker(size.speaks, language),
          },
      speed: draft.voice?.speed ?? 1,
    },
  }
}

/** What the drafted speech model and voice on this computer still need
 *  downloaded: the speech kit, the recogniser, then the voice. */
export function stillToDownload(
  draft: Draft,
  speech: LocalModelInfo[],
  voices: LocalModelInfo[],
): LocalModelInfo[] {
  const wanted: (LocalModelInfo | undefined)[] = []
  const t = draft.speech?.transcriber
  if (t?.type === 'local') {
    wanted.push(speech.find((m) => m.id === 'speechKit'))
    if (t.model !== 'tinyAsr') {
      wanted.push(speech.find((m) => m.id === t.model))
    } else {
      // TinyASR is a pack per language. With none chosen it detects among
      // what is here, so any pack will do, and English is the one to start on.
      const language = draft.speech?.language
      if (language || !isDownloaded(speech, 'tinyAsr')) {
        const first = packsToShow(speech, language || 'en')[0]
        if (first && hears(first, language || 'en')) wanted.push(first)
      }
    }
  }
  const s = draft.voice?.synthesiser
  if (s?.type === 'local') wanted.push(voices.find((m) => m.id === s.voice))
  return wanted.filter((m): m is LocalModelInfo => !!m && !m.installed)
}

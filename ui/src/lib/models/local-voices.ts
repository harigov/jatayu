// The voices the Voice card offers: the speakers of the voices that run on this
// computer, and Gemini's. A Rust test (`jatayu-service`,
// `speech::synth::local`) reads this file to hold the speakers' order and each
// voice's first one to the service's own.

import type { LocalVoice } from '../types'
import { primaryLanguage } from './language'

/** `group` is what a long list is divided by, an accent or a language, and
 *  `language` is given where a voice has speakers of more than one. */
export type Speaker = { value: number; group?: string; language?: string; label: string }

/** Phonon's speakers, as people see them: a name and how it sounds, listed
 *  under their accent. The order is
 *  `jatayu_core::speech::PHONON_SPEAKERS`'s -- a test in
 *  `jatayu-service` (`speech::synth::local`) holds this list to it --
 *  and `value` is the index the voice is asked for by. */
export const PHONON_SPEAKERS: Speaker[] = (
  [
    ['Harper', 'American', 'woman'],
    ['Everly', 'American', 'woman'],
    ['Hadley', 'American', 'woman'],
    ['Delia', 'American', 'woman'],
    ['Juniper', 'American', 'young woman'],
    ['Miles', 'American', 'young man'],
    ['Preston', 'American', 'man'],
    ['Trevor', 'American', 'man'],
    ['Easton', 'American', 'young man'],
    ['Micah', 'American', 'young man'],
    ['Zoey', 'American', 'upbeat woman'],
    ['Russell', 'American', 'energetic man'],
    ['Maeve', 'British', 'woman'],
    ['Bryony', 'British', 'woman'],
    ['Imogen', 'British', 'woman'],
    ['Pippa', 'British', 'woman'],
    ['Lottie', 'British', 'young woman'],
    ['Freya', 'British', 'young woman'],
    ['Elodie-Rose', 'British', 'young woman'],
    ['Edwin', 'British', 'man'],
    ['Hugh', 'British', 'man'],
    ['Spencer', 'British', 'man'],
    ['Toby', 'British', 'man'],
    ['Teddy', 'British', 'young man'],
    ['Alfie', 'British', 'young man'],
  ] as [string, 'American' | 'British', string][]
).map(([name, group, sounds], value) => ({
  value,
  group,
  label: `${name} · ${sounds}`,
}))

/** Kokoro's speakers, in `jatayu_core::speech::KOKORO_SPEAKERS`' order,
 *  which the same test holds this list to. The prefix of each name says who
 *  it is (`af` an American woman, `bm` a British man); the last column is
 *  which one to recommend -- blank for the
 *  others. */
export const KOKORO_SPEAKERS: Speaker[] = (
  [
    ['af_alloy', 'American', ''],
    ['af_aoede', 'American', ''],
    ['af_bella', 'American', ''],
    ['af_heart', 'American', 'recommended'],
    ['af_jessica', 'American', ''],
    ['af_kore', 'American', ''],
    ['af_nicole', 'American', ''],
    ['af_nova', 'American', ''],
    ['af_river', 'American', ''],
    ['af_sarah', 'American', ''],
    ['af_sky', 'American', ''],
    ['am_adam', 'American', ''],
    ['am_echo', 'American', ''],
    ['am_eric', 'American', ''],
    ['am_fenrir', 'American', ''],
    ['am_liam', 'American', ''],
    ['am_michael', 'American', ''],
    ['am_onyx', 'American', ''],
    ['am_puck', 'American', ''],
    ['am_santa', 'American', ''],
    ['bf_alice', 'British', ''],
    ['bf_emma', 'British', ''],
    ['bf_isabella', 'British', ''],
    ['bf_lily', 'British', ''],
    ['bm_daniel', 'British', ''],
    ['bm_fable', 'British', ''],
    ['bm_george', 'British', ''],
    ['bm_lewis', 'British', ''],
  ] as [string, 'American' | 'British', string][]
).map(([id, group, grade], value) => {
  const name = id.slice(3, 4).toUpperCase() + id.slice(4)
  const who = id[1] === 'f' ? 'woman' : 'man'
  return { value, group, label: [name, who, grade].filter(Boolean).join(' · ') }
})

/** Chatterbox Turbo's one speaker, by
 *  `jatayu_core::speech::CHATTERBOX_TURBO_SPEAKERS`' name. */
export const CHATTERBOX_TURBO_SPEAKERS: Speaker[] = (
  [['default', 'Standard']] as [string, string][]
).map(([, label], value) => ({ value, label }))

/** Zonos3-mini's speakers, in `jatayu_core::speech::ZONOS_3_MINI_SPEAKERS`'
 *  order and by the names there, which say the language each speaks best. */
export const ZONOS_3_MINI_SPEAKERS: Speaker[] = (
  [
    ['Savannah_en-American_F_1', 'American', 'woman'],
    ['Wyatt_en-American_M_1', 'American', 'man'],
    ['Imogen_en-British_F_1', 'British', 'woman'],
    ['Rupert_en-British_M_1', 'British', 'man'],
    ['Cillian_en-Irish_M_1', 'Irish', 'man'],
    ['Jett_en-energetic_M_1', 'Characters', 'energetic man'],
    ['Thaddeus_en-announcervoice_M_1', 'Characters', 'announcer'],
    ['Willow_en-asrm_F_1', 'Characters', 'whispering woman'],
    ['Sakura_en-anime_F_1', 'Characters', 'anime girl'],
    ['Morgana_en-witch_F_1', 'Characters', 'witch'],
    ['Sravya_te_F_1', 'Telugu', 'woman'],
    ['Chaitanya_te_M_1', 'Telugu', 'man'],
    ['Ananya_hi_F_1', 'Hindi', 'woman'],
    ['Arjun_hi_M_1', 'Hindi', 'man'],
    ['Ximena_es_F_1', 'Spanish', 'woman'],
    ['Rodrigo_es_M_1', 'Spanish', 'man'],
    ['Gaspard_fr_M_1', 'French', 'man'],
    ['Liesel_de_F_1', 'German', 'woman'],
    ['Wolfgang_de_M_1', 'German', 'man'],
    ['Ginevra_it_F_1', 'Italian', 'woman'],
    ['Lorenzo_it_M_1', 'Italian', 'man'],
    ['Leonor_pt_F_1', 'Portuguese', 'woman'],
    ['Thiago_pt_M_1', 'Portuguese', 'man'],
    ['Meilin_zh-energetic_F_1', 'Chinese', 'energetic woman'],
    ['Haoran_zh-energetic_M_1', 'Chinese', 'energetic man'],
    ['Seoyeon_ko_F_1', 'Korean', 'woman'],
    ['Minjun_ko_M_1', 'Korean', 'man'],
  ] as [string, string, string][]
).map(([id, group, sounds], value) => {
  const [name, language] = id.split('_')
  return { value, group, language: primaryLanguage(language), label: `${name} · ${sounds}` }
})

/** Caramel-2's speakers, in `jatayu_core::speech::CARAMEL_2_SPEAKERS`' order. */
export const CARAMEL_2_SPEAKERS: Speaker[] = (
  [
    ['caramel-2-female', 'Woman'],
    ['caramel-2-male', 'Man'],
  ] as [string, string][]
).map(([, label], value) => ({ value, label }))

/** Maya2's speakers, in `jatayu_core::speech::MAYA_2_SPEAKERS`' order: a
 *  name and how it sounds. */
export const MAYA_2_SPEAKERS: Speaker[] = (
  [
    ['Ahana', 'young woman, bright'],
    ['Vaidehi', 'woman, calm'],
    ['Malini', 'older woman, steady'],
    ['Charvi', 'young woman, upbeat'],
    ['Jahnavi', 'woman, warm'],
    ['Anirban', 'man, steady'],
    ['Nakul', 'young man, bright'],
    ['Vasant', 'older man, steady'],
    ['Siddhant', 'man, clear'],
    ['Satvik', 'young man, warm'],
  ] as [string, string][]
).map(([name, sounds], value) => ({ value, label: `${name} · ${sounds}` }))

/** What a voice speaks: as it is said to somebody, and as the codes a speech
 *  language is held against. */
type Speaks = { languages: string; codes: readonly string[] }

const ENGLISH: Speaks = { languages: 'English only', codes: ['en'] }
const INDIAN: Speaks = {
  languages: 'English and ten Indian languages, Telugu and Hindi among them',
  codes: ['en', 'bn', 'gu', 'hi', 'kn', 'ml', 'mr', 'or', 'pa', 'ta', 'te'],
}

const MANY: Speaks = {
  languages: '43 languages, Telugu and Hindi among them',
  // Norwegian and Tagalog each go by two codes.
  codes: (
    'en fr es de it pt nl el sv da no nb fi pl cs sk hu ro bg ru uk tr ar he ka ' +
    'zh ja ko vi id ms th tl fil hi bn ta te mr gu kn ml pa or ur'
  ).split(' '),
}

/** The voices on this computer, by `LocalVoice`: what the picker calls
 *  them, their speakers, the one each starts at, and what they speak. */
export const LOCAL_VOICES: Record<
  LocalVoice,
  { name: string; speakers: Speaker[]; defaultSpeaker: number } & Speaks
> = {
  phonon: { name: 'Phonon 31M', speakers: PHONON_SPEAKERS, defaultSpeaker: 0, ...ENGLISH },
  kokoro: { name: 'Kokoro 82M', speakers: KOKORO_SPEAKERS, defaultSpeaker: 3, ...ENGLISH },
  chatterboxTurbo: {
    name: 'Chatterbox Turbo',
    speakers: CHATTERBOX_TURBO_SPEAKERS,
    defaultSpeaker: 0,
    ...ENGLISH,
  },
  zonos3Mini: {
    name: 'Zonos3-mini',
    speakers: ZONOS_3_MINI_SPEAKERS,
    defaultSpeaker: 0,
    ...MANY,
  },
  caramel2: { name: 'Caramel-2', speakers: CARAMEL_2_SPEAKERS, defaultSpeaker: 0, ...ENGLISH },
  maya2: { name: 'Maya2', speakers: MAYA_2_SPEAKERS, defaultSpeaker: 0, ...INDIAN },
}

/** The speakers under what divides them, in the order each is first met;
 *  those with nothing to divide them under `null`. */
export function speakersByGroup(
  speakers: Speaker[],
): { group: string | null; speakers: Speaker[] }[] {
  const groups: { group: string | null; speakers: Speaker[] }[] = []
  for (const speaker of speakers) {
    const name = speaker.group ?? null
    let group = groups.find((g) => g.group === name)
    if (!group) groups.push((group = { group: name, speakers: [] }))
    group.speakers.push(speaker)
  }
  return groups
}

/** Whether `voice` can speak `language`, a code such as "en-GB". No language
 *  chosen is nothing to object to. */
export function speaksLanguage(voice: LocalVoice, language: string | null | undefined): boolean {
  const primary = primaryLanguage(language)
  return primary === '' || LOCAL_VOICES[voice].codes.includes(primary)
}

/** The speaker `voice` starts at: its own first one for somebody who speaks
 *  `language`, or else the one it always starts at. */
export function startingSpeaker(voice: LocalVoice, language: string | null | undefined): number {
  const { speakers, defaultSpeaker } = LOCAL_VOICES[voice]
  const primary = primaryLanguage(language)
  return speakers.find((s) => s.language === primary)?.value ?? defaultSpeaker
}

/** Gemini's prebuilt voices, for when its list does not name them. */
export const GOOGLE_VOICES = [
  'Zephyr',
  'Puck',
  'Charon',
  'Kore',
  'Fenrir',
  'Leda',
  'Orus',
  'Aoede',
  'Callirrhoe',
  'Autonoe',
  'Enceladus',
  'Iapetus',
  'Umbriel',
  'Algieba',
  'Despina',
  'Erinome',
  'Algenib',
  'Rasalgethi',
  'Laomedeia',
  'Achernar',
  'Alnilam',
  'Schedar',
  'Gacrux',
  'Pulcherrima',
  'Achird',
  'Zubenelgenubi',
  'Vindemiatrix',
  'Sadachbia',
  'Sadaltager',
  'Sulafat',
]

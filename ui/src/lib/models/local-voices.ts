// The voices the Voice card offers: the speakers of the voices that run on this
// computer, and Gemini's. A Rust test (`jatayu-service`,
// `speech::synth::local`) reads this file to hold the speakers' order and each
// voice's first one to the service's own.

import type { LocalVoice } from '../types'

export type Speaker = { value: number; accent: 'American' | 'British'; label: string }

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
).map(([name, accent, sounds], value) => ({
  value,
  accent,
  label: `${name} · ${sounds}`,
}))

/** Kokoro's speakers, in `jatayu_core::speech::KOKORO_SPEAKERS`' order,
 *  which the same test holds this list to. The prefix of each name says who
 *  it is (`af` an American woman, `bm` a British man); the last column is
 *  hexgrad's own grade of how good each sounds, in words -- blank for the
 *  middling ones. */
export const KOKORO_SPEAKERS: Speaker[] = (
  [
    ['af_alloy', 'American', ''],
    ['af_aoede', 'American', ''],
    ['af_bella', 'American', 'very good'],
    ['af_heart', 'American', 'the best'],
    ['af_jessica', 'American', 'rough'],
    ['af_kore', 'American', ''],
    ['af_nicole', 'American', 'good, soft'],
    ['af_nova', 'American', ''],
    ['af_river', 'American', 'rough'],
    ['af_sarah', 'American', ''],
    ['af_sky', 'American', ''],
    ['am_adam', 'American', 'rough'],
    ['am_echo', 'American', 'rough'],
    ['am_eric', 'American', 'rough'],
    ['am_fenrir', 'American', ''],
    ['am_liam', 'American', 'rough'],
    ['am_michael', 'American', ''],
    ['am_onyx', 'American', 'rough'],
    ['am_puck', 'American', ''],
    ['am_santa', 'American', 'rough'],
    ['bf_alice', 'British', 'rough'],
    ['bf_emma', 'British', 'good'],
    ['bf_isabella', 'British', ''],
    ['bf_lily', 'British', 'rough'],
    ['bm_daniel', 'British', 'rough'],
    ['bm_fable', 'British', ''],
    ['bm_george', 'British', ''],
    ['bm_lewis', 'British', 'rough'],
  ] as [string, 'American' | 'British', string][]
).map(([id, accent, grade], value) => {
  const name = id.slice(3, 4).toUpperCase() + id.slice(4)
  const who = id[1] === 'f' ? 'woman' : 'man'
  return { value, accent, label: [name, who, grade].filter(Boolean).join(' · ') }
})

/** The voices on this computer, by `LocalVoice`: what the picker calls
 *  them, their speakers, and the one each starts at. */
export const LOCAL_VOICES: Record<
  LocalVoice,
  { name: string; speakers: Speaker[]; defaultSpeaker: number }
> = {
  phonon: { name: 'Phonon 31M', speakers: PHONON_SPEAKERS, defaultSpeaker: 0 },
  kokoro: { name: 'Kokoro 82M', speakers: KOKORO_SPEAKERS, defaultSpeaker: 3 },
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

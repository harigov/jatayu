// Behaviour checks for Small, Medium and Large under Settings → Models → Speech
// -- see `src/lib/models/speech-size.ts` -- and for the two helpers about the
// voices on this computer in `local-voices.ts`.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { modules, close } = await load([
  '/src/lib/models/speech-size.ts',
  '/src/lib/models/local-voices.ts',
])
const [z, v] = modules

const model = (id, over = {}) => ({ id, installed: false, ...over })
const pack = (id, languageCodes, over = {}) => model(id, { languageCodes, ...over })
const kit = model('speechKit')
const western = pack('tinyAsr.en-es-it-pt', ['en', 'es', 'it', 'pt'])
const south = pack('tinyAsr.ta-te-kn-ml', ['ta', 'te', 'kn', 'ml'])
const speech = [kit, model('parakeetV3'), model('cohereNano'), model('cohereLarge'), western, south]
const voices = ['phonon', 'kokoro', 'chatterboxTurbo', 'zonos3Mini', 'caramel2', 'maya2'].map(
  (id) => model(id),
)
const ids = (list) => list.map((m) => m.id)

const local = (m, language = null) => ({ transcriber: { type: 'local', model: m }, language })
const spoken = (voice, speaker = 0, speed = 1) => ({
  synthesiser: { type: 'local', voice, speaker },
  speed,
})

// ── What is offered ───────────────────────────────────────────────

const offered = (language, s = speech, w = voices) =>
  z.sizesFor(language, s, w).map((size) => [size.id, size.hears, size.speaks])
const SMALL = ['small', 'tinyAsr', 'phonon']
const ENGLISH = [
  SMALL,
  ['medium', 'cohereNano', 'chatterboxTurbo'],
  ['large', 'cohereLarge', 'maya2'],
]
assert.deepEqual(offered(null), ENGLISH)
assert.deepEqual(offered('en-GB'), ENGLISH)
assert.deepEqual(
  offered('fr'),
  [SMALL, ['medium', 'cohereNano', 'zonos3Mini'], ['large', 'cohereLarge', 'zonos3Mini']],
  'a voice that speaks it, over one that does not',
)
assert.deepEqual(
  offered('te-IN'),
  [SMALL, ['medium', 'tinyAsr', 'zonos3Mini'], ['large', 'tinyAsr', 'maya2']],
  'Cohere does not hear Telugu',
)
const withoutMaya = voices.filter((m) => m.id !== 'maya2')
assert.deepEqual(
  offered('te', speech, withoutMaya),
  [SMALL, ['medium', 'tinyAsr', 'zonos3Mini']],
  'a server without it: Large would be Medium again',
)
assert.deepEqual(offered('xx'), ENGLISH, 'a language nothing here has')
assert.deepEqual(offered(null, [western, model('cohereLarge')]), [
  SMALL,
  ['medium', 'tinyAsr', 'chatterboxTurbo'],
  ['large', 'cohereLarge', 'maya2'],
])
assert.deepEqual(offered(null, speech, [model('phonon')]), [SMALL])
assert.deepEqual(offered(null, [], []), [])

// ── Which size this is ────────────────────────────────────────────

const sizeOf = (s, v) =>
  z.sizeOf(z.sizesFor(s?.language, speech, voices), { speech: s, voice: v })?.id
assert.equal(sizeOf(local('tinyAsr'), spoken('kokoro')), 'small')
assert.equal(sizeOf(local('cohereNano'), spoken('chatterboxTurbo')), 'medium')
assert.equal(sizeOf(local('cohereNano'), spoken('zonos3Mini', 3)), 'medium')
assert.equal(sizeOf(local('cohereNano'), spoken('caramel2', 1)), 'medium')
assert.equal(sizeOf(local('cohereLarge'), spoken('maya2', 4)), 'large')
assert.equal(sizeOf(local('cohereLarge'), spoken('chatterboxTurbo')), 'large')
assert.equal(sizeOf(local('tinyAsr', 'te'), spoken('zonos3Mini', 10)), 'medium')
assert.equal(sizeOf(local('tinyAsr'), spoken('zonos3Mini')), undefined, 'a mix of one’s own')
assert.equal(sizeOf(local('cohereNano', 'fr'), spoken('chatterboxTurbo')), undefined)
assert.equal(sizeOf({ transcriber: { type: 'openAi', model: 'm' } }, spoken('phonon')), undefined)
assert.equal(sizeOf(null, null), undefined)
assert.equal(sizeOf(local('tinyAsr'), null), undefined)

// ── Picking one ───────────────────────────────────────────────────

const pick = (id, draft = {}, w = voices) =>
  z.atSize(
    z.sizesFor(draft.speech?.language, speech, w).find((s) => s.id === id),
    draft,
  )
assert.deepEqual(pick('large'), { speech: local('cohereLarge'), voice: spoken('maya2') })
assert.deepEqual(
  pick('large', { speech: local('cohereNano'), voice: spoken('chatterboxTurbo') }).voice,
  spoken('maya2'),
  'Large’s own voice, though Medium’s would do there too',
)
assert.deepEqual(
  pick('large', { speech: local('cohereLarge'), voice: spoken('chatterboxTurbo') }).voice,
  spoken('chatterboxTurbo'),
  'the size it is at already changes nothing',
)
const telugu = pick('large', { speech: local('tinyAsr', 'te'), voice: spoken('zonos3Mini', 10) })
assert.equal(telugu.voice.synthesiser.voice, 'maya2')
assert.equal(sizeOf(telugu.speech, telugu.voice), 'large', 'where both sizes hear with TinyASR')
assert.deepEqual(
  pick('large', { speech: local('cohereNano', 'fr'), voice: spoken('zonos3Mini', 5) }),
  { speech: local('cohereLarge', 'fr'), voice: spoken('zonos3Mini', 5) },
  'a voice both sizes pick keeps its speaker',
)
assert.deepEqual(
  pick('small', { speech: local('tinyAsr', 'te'), voice: spoken('kokoro', 7, 1.5) }),
  { speech: local('tinyAsr', 'te'), voice: spoken('kokoro', 7, 1.5) },
  'the language and the speed stay',
)
assert.deepEqual(
  pick('small', { voice: spoken('chatterboxTurbo', 0, 1.2) }).voice,
  spoken('phonon', 0, 1.2),
)
assert.deepEqual(
  pick('medium', { speech: local('tinyAsr', 'te'), voice: spoken('chatterboxTurbo') }),
  { speech: local('tinyAsr', 'te'), voice: spoken('zonos3Mini', 10) },
  'a voice that can’t speak it goes, and the new one starts at a Telugu speaker',
)

// ── Still to download ─────────────────────────────────────────────

const need = (draft, s = speech, w = voices) => ids(z.stillToDownload(draft, s, w))
assert.deepEqual(need({ speech: local('cohereNano'), voice: spoken('chatterboxTurbo') }), [
  'speechKit',
  'cohereNano',
  'chatterboxTurbo',
])
assert.deepEqual(need({ speech: local('tinyAsr', 'te'), voice: spoken('phonon') }), [
  'speechKit',
  'tinyAsr.ta-te-kn-ml',
  'phonon',
])
assert.deepEqual(need({ speech: local('tinyAsr') }), ['speechKit', 'tinyAsr.en-es-it-pt'])
const southHere = [kit, western, { ...south, installed: true }]
assert.deepEqual(need({ speech: local('tinyAsr') }, southHere), ['speechKit'], 'any pack will do')
assert.deepEqual(need({ speech: local('tinyAsr', 'en') }, southHere), [
  'speechKit',
  'tinyAsr.en-es-it-pt',
])
assert.deepEqual(
  need({ speech: local('tinyAsr', 'xx') }, southHere),
  ['speechKit'],
  'no pack hears it, so none is asked for',
)
const all = speech.map((m) => ({ ...m, installed: true }))
assert.deepEqual(need({ speech: local('cohereNano'), voice: spoken('phonon') }, all), ['phonon'])
assert.deepEqual(need({ speech: { transcriber: { type: 'openAi', model: 'm' } } }), [])

// ── The voices ────────────────────────────────────────────────────

const groups = (speakers) => v.speakersByGroup(speakers).map((g) => [g.group, g.speakers.length])
assert.deepEqual(groups(v.PHONON_SPEAKERS), [
  ['American', 12],
  ['British', 13],
])
assert.deepEqual(groups(v.MAYA_2_SPEAKERS), [[null, 10]])
assert.deepEqual(groups(v.ZONOS_3_MINI_SPEAKERS).slice(0, 6), [
  ['American', 2],
  ['British', 2],
  ['Irish', 1],
  ['Characters', 5],
  ['Telugu', 2],
  ['Hindi', 2],
])
assert.deepEqual(v.ZONOS_3_MINI_SPEAKERS[10], {
  value: 10,
  group: 'Telugu',
  language: 'te',
  label: 'Sravya · woman',
})
assert.equal(v.startingSpeaker('zonos3Mini', 'hi-IN'), 12)
assert.equal(v.startingSpeaker('zonos3Mini', 'ta'), 0, 'no speaker of its own')
assert.equal(v.startingSpeaker('zonos3Mini', null), 0)
assert.equal(v.startingSpeaker('kokoro', 'en'), 3)
for (const { language } of v.ZONOS_3_MINI_SPEAKERS) {
  assert.ok(v.speaksLanguage('zonos3Mini', language), language)
}
assert.equal(v.speaksLanguage('phonon', ''), true)
assert.equal(v.speaksLanguage('phonon', null), true)
assert.equal(v.speaksLanguage('phonon', 'EN-gb'), true)
assert.equal(v.speaksLanguage('phonon', 'te'), false)
assert.equal(v.speaksLanguage('maya2', 'te-IN'), true)
assert.equal(v.speaksLanguage('maya2', 'fr'), false)

await close()
console.log('speech-size: all checks passed')

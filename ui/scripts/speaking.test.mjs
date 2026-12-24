// How you spoke: the words it is shown in, and the mock that stands in for the
// service in a browser -- leaving a meeting out, the check of the scores,
// rating blind and trusting.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const {
  modules: [fmt, mock, meetings],
  close,
} = await load([
  '/src/lib/meetings/speaking-format.ts',
  '/src/lib/mock/mock-speaking.ts',
  '/src/lib/mock/mock-meetings.ts',
])

// ── pace ──────────────────────────────────────────────────────────────

assert.equal(fmt.paceLabel(141.6), '142 wpm')
for (const none of [undefined, null, 0, -3, Number.NaN]) assert.equal(fmt.paceLabel(none), null)

// ── a meeting's figures ───────────────────────────────────────────────

const observed = (values) => ({
  values: Object.fromEntries(
    Object.entries(values).map(([k, v]) => [
      `meetings.${k}`,
      Array.isArray(v) ? { value: v[0], method: v[1] } : { value: v, method: 'm.1' },
    ]),
  ),
})
const shown = (values, usual) =>
  fmt.speakingFigures(observed(values), usual).map((f) => [f.id, f.value, f.detail])

assert.deepEqual(shown({}), [], 'nothing measured, nothing shown')
assert.deepEqual(shown({ pace: 142 }), [['pace', '142 wpm', undefined]])
assert.match(shown({ pace: [142, 'lines.1'] })[0][2], /length of your lines/)
assert.deepEqual(shown({ share: 0.2, minutes: 0.5 }), [
  ['minutes', 'under a minute', undefined],
  ['share', '<1%', undefined],
])
assert.equal(shown({ loudness: -23 })[0][1], '−23 dB')
assert.equal(shown({ loudness: -23 })[0][2], undefined, 'no usual, nothing set against it')
assert.match(shown({ loudness: -23 }, -24)[0][2], /^as loud as usual/)
assert.match(shown({ loudness: -23 }, -26)[0][2], /^3 dB louder than usual on this microphone$/)
assert.match(shown({ loudness: -30 }, -26)[0][2], /^4 dB quieter/)
assert.ok(!shown({ pitch_range: 6 }).length, 'pitch is kept and not shown')

// ── scores ────────────────────────────────────────────────────────────

const area = (score) => ({ score, quote: 'q', why: '' })
const scored = {
  clarity: area(7),
  concision: area(6),
  structure: area(6.5),
  wording: area(7),
  model: 'm',
  rubric: 1,
}
assert.equal(fmt.scoreLabel(fmt.overallScore(scored)), '6.6')
assert.equal(fmt.scoreLabel(7), '7')
assert.equal(fmt.scoreMethod(scored), 'm/rubric.1')
assert.match(fmt.opinionLine(false), /haven’t been checked/)
assert.doesNotMatch(fmt.opinionLine(true), /checked/)
assert.ok(fmt.sameModel(null, undefined))
assert.ok(!fmt.sameModel(null, { model: 'm', baseUrl: null }))

const view = (meetingsIn, extra = {}) => ({
  method: 'm/rubric.1',
  meetings: meetingsIn,
  running: false,
  trusted: false,
  ...extra,
})
const two = [{ scored: true, own: 5 }, { scored: false }]
assert.equal(fmt.checkCost(view(two)), 'About 2 requests to your AI model, two per meeting.')
assert.equal(fmt.checkProgress(view(two)), '1 of 2 scored · 1 rated')
assert.match(fmt.trustBlocked(view([])), /rate at least 12/)
assert.match(fmt.trustBlocked(view([], { method: null })), /model/)
const report = {
  meetings: 30,
  rated: 14,
  spread: 1.5,
  repeat: 0.5,
  agreement: null,
  allOneNumber: 0,
  passed: false,
  shortOn: ['Too alike.'],
}
assert.equal(fmt.trustBlocked(view([], { report })), 'The check hasn’t passed.')
assert.equal(fmt.trustBlocked(view([], { report: { ...report, passed: true } })), null)
assert.equal(fmt.trustBlocked(view([], { trusted: true })), null, 'it can always be turned off')
assert.deepEqual(fmt.reportLines(report).slice(1), ['Too alike.'], 'why it has not passed')
const passed = { ...report, passed: true, shortOn: [] }
assert.equal(fmt.reportLines(passed).length, 3)
assert.match(fmt.reportLines({ ...passed, allOneNumber: 0.4 })[3], /40%/)

// An older version serves no scoring settings, which stops no save.
assert.equal(fmt.eloquenceProblem(undefined), null)
assert.equal(fmt.eloquenceProblem({ enabled: true }), null)
assert.match(fmt.eloquenceProblem({ enabled: true, model: { model: ' ' } }), /Choose a model/)

// ── the mock ──────────────────────────────────────────────────────────

const ask = (cmd, args = {}) => mock.mockSpeaking(cmd, args)
const note = 'n-meeting-done'

assert.equal(ask('meeting_speaking', { noteId: 'nothing' }), null, 'no transcript, no section')
assert.ok(ask('meeting_speaking', { noteId: note }).observation)

const left = ask('leave_meeting_out', { noteId: note, out: true })
assert.ok(left.leftOut && !left.observation && left.whyNone)
assert.ok(ask('leave_meeting_out', { noteId: note, out: false }).observation)

assert.throws(() => ask('trust_eloquence', { trusted: true }))
ask('start_eloquence_check')
for (let i = 0; i < 100 && ask('eloquence_check').running; i++) {
  await new Promise((r) => setTimeout(r, 100))
}
const done = ask('eloquence_check')
assert.ok(!done.running && done.meetings.every((m) => m.scored))
assert.ok(!('score' in done.meetings[0]), 'the list never carries a score')

const held = ask('meeting_speaking', { noteId: note })
assert.ok(held.rateFirst && !held.eloquence, 'no score before the owner has rated it')
const row = () => ask('eloquence_check').meetings.find((m) => m.noteId === note)
assert.equal(row().locked, false, 'nothing seen yet')
ask('rate_eloquence', { noteId: note, rating: 7 })
assert.equal(row().locked, true, 'rating it shows the score')
assert.throws(() => ask('rate_eloquence', { noteId: note, rating: 6 }), /stands/)
assert.throws(() => ask('rate_eloquence', { noteId: note, rating: null }), /stands/)
ask('rate_eloquence', { noteId: note, rating: 7 })
const after = ask('meeting_speaking', { noteId: note })
assert.ok(!after.rateFirst && after.eloquence)
assert.throws(() => ask('rate_eloquence', { noteId: note, rating: 11 }))

// Rated in the order the scores put them in, the check passes.
for (const [i, { noteId }] of done.meetings.entries()) {
  if (noteId !== note) {
    assert.equal(ask('score_eloquence', { noteId }).eloquence, null)
    const overall = mock.OVERALL[Number(noteId.slice('n-past-'.length)) % mock.OVERALL.length]
    ask('rate_eloquence', { noteId, rating: Math.round(overall) })
  }
  if (i === 5) assert.equal(ask('eloquence_check').report, null, 'too few rated to say')
}
assert.ok(ask('eloquence_check').report.passed)
assert.ok(ask('trust_eloquence', { trusted: true }).trusted)

// A save cannot take the trust away, or grant it.
const { settings } = meetings.mockMeetingSettings()
meetings.mockSaveMeetingSettings({ ...settings, eloquence: { enabled: true } })
assert.ok(ask('eloquence_check').trusted)
assert.ok(!ask('trust_eloquence', { trusted: false }).trusted)

// Another model is another line: what was checked no longer counts.
meetings.mockSaveMeetingSettings({
  ...meetings.mockMeetingSettings().settings,
  eloquence: { enabled: true, model: { model: 'other', baseUrl: null } },
})
assert.ok(ask('eloquence_check').meetings.every((m) => !m.scored))

await close()
console.log('speaking: all checks passed')

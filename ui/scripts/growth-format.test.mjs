// The words feedback is shown in: the talk-time line and what a note is about.

import assert from 'node:assert/strict'
import { load } from './harness.mjs'

const { module: fmt, close } = await load('/src/lib/assistant/growth-format.ts')
const { talkLine, aboutLabel, shareLabel, voiceDetail } = fmt

const stats = {
  minutes: 30,
  speakers: 3,
  yourShare: 0.64,
  yourWords: 640,
  theirWords: 360,
  yourQuestions: 3,
  theirQuestions: 9,
  longestMinutes: 4.2,
}

assert.equal(
  talkLine(stats),
  'You spoke 64% of the words · asked 3 questions (others 9) · longest stretch 4 min',
)
assert.match(talkLine({ ...stats, yourQuestions: 1 }), /asked 1 question \(/)
assert.match(talkLine({ ...stats, yourQuestions: 0 }), /asked 0 questions/)
assert.match(talkLine({ ...stats, longestMinutes: 0.4 }), /longest stretch under a minute$/)
assert.doesNotMatch(talkLine({ ...stats, longestMinutes: 0 }), /longest/)
assert.match(talkLine({ ...stats, yourWords: 0, yourShare: 0 }), /^You did not speak/)
assert.match(talkLine({ ...stats, yourShare: 0.6449 }), /65%|64%/)

assert.equal(aboutLabel({ type: 'person', email: 'sam@example.com', name: 'Sam Lee' }), 'Sam Lee')
assert.equal(
  aboutLabel({ type: 'person', email: 'sam@example.com', name: null }),
  'sam@example.com',
)
assert.equal(
  aboutLabel({ type: 'person', email: 'sam@example.com', name: '  ' }),
  'sam@example.com',
)
assert.equal(
  aboutLabel({ type: 'meeting', noteId: 'n', title: 'Weekly sync' }),
  'the meeting “Weekly sync”',
)
assert.equal(aboutLabel({ type: 'story', key: 'k', title: 'The pre-mortem' }), '“The pre-mortem”')

// A share reads in whole per cent, and somebody who spoke is never at nothing.
const voice = { key: 1, name: 'Petra Raman', you: false, words: 380, share: 0.38 }
assert.equal(shareLabel(voice), '38%')
assert.equal(shareLabel({ ...voice, share: 0.004 }), '<1%')

// Without a level there is only the share to tell.
assert.equal(voiceDetail(voice), '38% of the words')

// Pace is said when there is one, and not otherwise.
assert.equal(voiceDetail({ ...voice, pace: 141.6 }), '38% of the words · 142 words a minute')
assert.equal(voiceDetail({ ...voice, pace: null }), '38% of the words')

// A level is told with its range, and a word only when the range is remarkable.
const heard = (lowDb, highDb, usualDb, lines = 9) => ({
  ...voice,
  level: { medianDb: -27, lowDb, highDb, lines, usualDb },
})
assert.equal(voiceDetail(heard(-31, -22)), '38% of the words · typically −27 dB, from −31 to −22')
assert.match(voiceDetail(heard(-29, -25)), / · steady$/)
assert.match(voiceDetail(heard(-36, -22)), / · up and down$/)

// The person's own level is set against their usual one.
assert.match(voiceDetail(heard(-31, -22, -30)), / · 3 dB louder than your usual$/)
assert.match(voiceDetail(heard(-31, -22, -22)), / · 5 dB quieter than your usual$/)
assert.match(voiceDetail(heard(-31, -22, -25)), / · as loud as usual$/)

await close()
console.log('growth-format: all checks passed')

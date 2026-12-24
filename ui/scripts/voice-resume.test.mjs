// When a voice conversation carries on by itself -- `src/lib/voice/voice-resume.ts`.

import { load, makeCheck } from './harness.mjs'

const { module: m, close } = await load('/src/lib/voice/voice-resume.ts')
const { endedWhileHidden, shouldCarryOn, carryOnExpired, CARRY_ON_WITHIN_MS, FROZEN_FOR_MS } = m
const { check, finish } = makeCheck()

const NOW = 1_000_000

// ── what counts as ended while hidden ───────────────────────────────────

check(
  'an error with the page hidden',
  endedWhileHidden({ error: 'lost', hidden: true, visibleSince: null, now: NOW }),
  true,
)
check(
  'a clean end never is',
  endedWhileHidden({ error: null, hidden: true, visibleSince: null, now: NOW }),
  false,
)
check(
  'visible a second ago: a frozen page hearing late',
  endedWhileHidden({ error: 'lost', hidden: false, visibleSince: NOW - 1000, now: NOW }),
  true,
)
check(
  'visible for a good while: a real failure',
  endedWhileHidden({
    error: 'lost',
    hidden: false,
    visibleSince: NOW - FROZEN_FOR_MS - 1,
    now: NOW,
  }),
  false,
)
check(
  'visible and never seen hidden',
  endedWhileHidden({ error: 'lost', hidden: false, visibleSince: null, now: NOW }),
  false,
)

// ── whether to carry on ─────────────────────────────────────────────────

const remembered = { conversation: 'c1', at: NOW - 60_000, muted: false, hiding: 3, error: 'lost' }
const fine = {
  remembered,
  now: NOW,
  visible: true,
  openConversation: 'c1',
  busy: false,
  locked: false,
  triedHiding: null,
}

check('all in order: carry on', shouldCarryOn(fine), true)
check('nothing remembered', shouldCarryOn({ ...fine, remembered: null }), false)
check('still hidden: wait', shouldCarryOn({ ...fine, visible: false }), false)
check('another conversation is open', shouldCarryOn({ ...fine, openConversation: 'c2' }), false)
check('the microphone is in use', shouldCarryOn({ ...fine, busy: true }), false)
check('the vault is locked', shouldCarryOn({ ...fine, locked: true }), false)
check(
  'tried in this hiding already: never loops',
  shouldCarryOn({ ...fine, triedHiding: 3 }),
  false,
)
check('tried in an earlier hiding: again', shouldCarryOn({ ...fine, triedHiding: 2 }), true)
check(
  'fifteen minutes on',
  shouldCarryOn({ ...fine, now: remembered.at + CARRY_ON_WITHIN_MS }),
  true,
)
check(
  'a moment past fifteen minutes',
  shouldCarryOn({ ...fine, now: remembered.at + CARRY_ON_WITHIN_MS + 1 }),
  false,
)

check(
  'expired: too old',
  carryOnExpired({ ...fine, now: remembered.at + CARRY_ON_WITHIN_MS + 1 }),
  true,
)
check('expired: elsewhere', carryOnExpired({ ...fine, openConversation: null }), true)
check('not expired', carryOnExpired(fine), false)
check('nothing is not expired', carryOnExpired({ ...fine, remembered: null }), false)

await close()
finish('voice-resume')

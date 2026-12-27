// Behaviour checks for the notification service's routing and stacking.
//
// The same reasoning as `quickadd.test.mjs` and `calendar.test.mjs`: most of
// the interface is checked by the type checker and by the fact that it
// compiles, and the exceptions are the modules that are made of decisions.
// `notify-policy.ts` is one -- where a message goes, whether it replaces one
// already on screen, and which one is dropped when there is no room are four
// rules that a later change could reverse without anything failing to build.
//
// They are also rules whose bugs are quiet. A notification routed to the
// operating system when it should have been a toast is not an error; it is a
// banner over the app you were already using. One dropped from a full stack
// because it happened to be oldest is not an error either; it is the message
// about your unsaved journal disappearing behind three remarks about
// calendars.
//
// No test framework, deliberately -- one dependency-free file, run by
// `npm run check`. The TypeScript is loaded through Vite so it is compiled
// exactly as the application compiles it.

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { load } from './harness.mjs'

const { module: notifyPolicy, close } = await load('/src/lib/ui/notify-policy.ts')
const { channelFor, push, toToast, DWELL, MAX_TOASTS } = notifyPolicy

const AWAY = { focused: false, osReady: true }
const HERE = { focused: true, osReady: true }
const MUTED = { focused: false, osReady: false }

// ── where a tap goes ──────────────────────────────────────────────────

// What the computer says a notification opens is kept as far as the system's
// own notification, whose tap has nothing else to go by.
assert.equal(toToast({ title: 'x', opens: '/?conversation=c1' }, 1).opens, '/?conversation=c1')
assert.equal(toToast({ title: 'x', key: 'job:j1' }, 1).opens, null, 'the key says')

// ── routing ───────────────────────────────────────────────────────────

// The default reach never leaves the window, whatever else is true.
assert.equal(channelFor({ title: 'x' }, AWAY), 'toast')
assert.equal(channelFor({ title: 'x', reach: 'app' }, AWAY), 'toast')
assert.equal(
  channelFor({ title: 'x', level: 'error' }, AWAY),
  'toast',
  'reach is absolute: severity alone never buys a notification its way out of the window',
)

// A window in front of the user is told in the window.
assert.equal(channelFor({ title: 'x', reach: 'user' }, HERE), 'toast')
assert.equal(channelFor({ title: 'x', reach: 'user', level: 'error' }, HERE), 'toast')

// Away, and the OS will take it.
assert.equal(channelFor({ title: 'x', reach: 'user', timeout: 5000 }, AWAY), 'os')

// Away, and it will not.
assert.equal(
  channelFor({ title: 'x', reach: 'user', timeout: 5000 }, MUTED),
  'toast',
  'a refused permission must not swallow the message',
)

// Both, when the toast carries something the banner cannot.
assert.equal(
  channelFor(
    { title: 'x', reach: 'user', timeout: 5000, action: { label: 'Undo', run() {} } },
    AWAY,
  ),
  'both',
  'the button is the point, and it only exists on the toast',
)
assert.equal(
  channelFor({ title: 'x', reach: 'user', timeout: null }, AWAY),
  'both',
  'a notification centre retires banners on its own schedule; sticky means sticky',
)
assert.equal(
  channelFor({ title: 'x', reach: 'user', level: 'error' }, AWAY),
  'both',
  'errors are sticky by default, so they get the same treatment without asking',
)

// ── the phone app ─────────────────────────────────────────────────────
//
// There the page is alive only while it is in front, so being in front
// settles nothing: what reaches the person goes to the system, with the
// plain default and the toast fallbacks kept as they are elsewhere.

const PHONE_HERE = { focused: true, osReady: true, phoneApp: true }
const PHONE_AWAY = { focused: false, osReady: true, phoneApp: true }
const PHONE_MUTED = { focused: true, osReady: false, phoneApp: true }

assert.equal(
  channelFor({ title: 'x', reach: 'user', timeout: 5000 }, PHONE_HERE),
  'os',
  'in front, a notification for the person still goes to the system',
)
assert.equal(channelFor({ title: 'x', reach: 'user', timeout: 5000 }, PHONE_AWAY), 'os')
assert.equal(
  channelFor({ title: 'x', reach: 'user', level: 'error' }, PHONE_HERE),
  'both',
  'sticky: the system and the toast',
)
assert.equal(
  channelFor(
    { title: 'x', reach: 'user', timeout: 5000, action: { label: 'Undo', run() {} } },
    PHONE_HERE,
  ),
  'both',
  'a button the person can press in the page: both',
)
assert.equal(
  channelFor({ title: 'Saved', level: 'success' }, PHONE_HERE),
  'toast',
  'feedback on their own action stays a toast',
)
assert.equal(channelFor({ title: 'x', reach: 'app', level: 'error' }, PHONE_HERE), 'toast')
assert.equal(
  channelFor({ title: 'x', reach: 'user', timeout: 5000 }, PHONE_MUTED),
  'toast',
  'the system refused or the switch is off: nothing is lost',
)
assert.equal(
  channelFor({ title: 'x', reach: 'user', level: 'error' }, PHONE_MUTED),
  'toast',
  'and a sticky one is still a toast',
)

// Everywhere else nothing changes, whether or not the flag is spelled out.
assert.equal(
  channelFor({ title: 'x', reach: 'user', timeout: 5000 }, { ...HERE, phoneApp: false }),
  'toast',
)
assert.equal(
  channelFor({ title: 'x', reach: 'user', timeout: 5000 }, { ...AWAY, phoneApp: false }),
  'os',
)

// ── defaults ──────────────────────────────────────────────────────────

assert.equal(toToast({ title: 'x' }, 1).level, 'info', 'info is the unremarkable default')
assert.equal(
  toToast({ title: 'x', level: 'error' }, 1).timeout,
  null,
  'errors wait to be dismissed',
)
assert.equal(toToast({ title: 'x', level: 'success' }, 1).timeout, DWELL.success)
assert.equal(
  toToast({ title: 'x', level: 'error', timeout: 1000 }, 1).timeout,
  1000,
  'an explicit timeout beats the level default',
)
assert.equal(
  toToast({ title: 'x', level: 'success', timeout: null }, 1).timeout,
  null,
  'and null is an explicit timeout, not an absent one',
)

// ── the stack ─────────────────────────────────────────────────────────

const t = (id, opts = {}) => toToast({ title: `t${id}`, ...opts }, id)

// Unkeyed toasts stack in arrival order.
let stack = push(push([], t(1)), t(2))
assert.deepEqual(
  stack.map((x) => x.id),
  [1, 2],
)

// A keyed toast replaces its predecessor *where it stands*. Moving it to the
// end would make one recurring fault look like a queue of new ones.
stack = push(push(push([], t(1, { key: 'save' })), t(2)), t(3, { key: 'save' }))
assert.deepEqual(
  stack.map((x) => x.id),
  [3, 2],
  'the replacement keeps the position and takes a fresh id',
)
assert.equal(stack.length, 2, 'and does not stack a second copy')

// Different keys do not collide.
stack = push(push([], t(1, { key: 'a' })), t(2, { key: 'b' }))
assert.equal(stack.length, 2)

// Overflow drops the oldest dismissible toast, not simply the oldest.
stack = []
stack = push(stack, t(1, { level: 'error' })) // sticky
for (let i = 2; i <= 2 + MAX_TOASTS; i++) stack = push(stack, t(i))
assert.equal(stack.length, MAX_TOASTS)
assert.ok(
  stack.some((x) => x.id === 1),
  'a run of chatter must not push an unresolved error off the screen',
)
assert.deepEqual(
  stack.map((x) => x.id),
  [1, ...Array.from({ length: MAX_TOASTS - 1 }, (_, i) => i + 4)],
  'and the chatter is dropped oldest-first',
)

// When everything on screen is sticky, something still has to give.
stack = []
for (let i = 1; i <= MAX_TOASTS + 1; i++) stack = push(stack, t(i, { timeout: null }))
assert.equal(stack.length, MAX_TOASTS)
assert.equal(stack[0].id, 2, 'the oldest goes, because there is no other rule left')
assert.equal(
  stack.at(-1).id,
  MAX_TOASTS + 1,
  'and the one that just arrived is not the one that goes',
)

// The toast being pushed is never the one dropped to make room for it. A
// stack already full of sticky errors would otherwise find the arrival to be
// its only dismissible toast and drop it before it was ever drawn -- silently,
// and for the user having the worst time.
stack = []
for (let i = 1; i <= MAX_TOASTS; i++) stack = push(stack, t(i, { timeout: null }))
stack = push(stack, t(99))
assert.equal(stack.length, MAX_TOASTS)
assert.ok(
  stack.some((x) => x.id === 99),
  'the arriving toast survives even when every toast it joins is sticky',
)
assert.equal(stack[0].id, 2, 'and the oldest sticky one is what makes room for it')

// The plugin's own `sendNotification` reports success and delivers nothing on
// Linux -- see `crates/jatayu-app/src/notice.rs` -- and fails in no way a
// test here could see, so the one thing to check is that it is not called.
const service = readFileSync(new URL('../src/lib/ui/notify.svelte.ts', import.meta.url), 'utf8')
assert.ok(!/\.sendNotification\(/.test(service), 'post through the shell, not the plugin')
assert.ok(service.includes('api.postNotification('), 'through the shell')
// The key goes through unchanged on the phone too: it is what makes the
// computer's push of the same notice replace this one instead of doubling it.
assert.ok(
  /phoneChannel\(\)[\s\S]*api\.postNotification\(\s*toast\.title,\s*toast\.body,\s*toast\.key,\s*tapAddress\(toast\),/.test(
    service,
  ),
  'the phone app posts through the shell with the key',
)

// What is not for a lock screen says so all the way to the phone's shell.
assert.ok(
  /phoneChannel\(\)[\s\S]*toast\.private,\s*toast\.at,?\s*\)/.test(service) &&
    /private: n\.private/.test(service),
)

// A click on a computer goes where the notice says, else where its key does,
// and otherwise nowhere: the window only comes forward.
const desktop = service.slice(
  service.indexOf('async function tauriChannel'),
  service.indexOf('export interface PhoneGate'),
)
assert.ok(
  /toast\.opens \?\? addressForKey\(toast\.key\) \?\? undefined,\s*toast\.private/.test(desktop),
)
assert.ok(!/RECENT|tapAddress\(/.test(desktop), 'no list of notifications as a fallback')

// So does where a tap goes, which the key does not always say.
assert.ok(/opens: n\.opens/.test(service) && /toast\.opens \?\? addressForKey/.test(service))

await close()
console.log('notify: all checks passed')

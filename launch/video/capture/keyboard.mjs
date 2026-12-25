// Jatayu's real Android keyboard, for the lessons.
//
// The keyboard is the product's own code, compiled by itself from
// crates/jatayu-phone (capture/phone-rig), on an emulated phone with no window.
// This file is the rest of what it needs: the person's computer, which it
// talks to over the same pinned HTTPS and WebSocket as the real one and which
// says what the lesson tells it to; and a page that shows the phone's screen.
// Nothing of the keyboard is drawn here.
//
// Once a day:   node capture/keyboard.mjs start     two minutes, ten on a busy machine; leaves the phone on
// At the end:   node capture/keyboard.mjs stop      always: it holds 4 GB of memory
// Look at it:   node capture/keyboard.mjs shot out.png
// The APK:      capture/phone-rig/build.sh          after the keyboard's code has changed
//
// In a lesson (no phone on? openKeyboard starts one, and stops it at the end):
//
//   import { openKeyboard } from '../capture/keyboard.mjs'
//   let k, p
//   stage: async (t) => {
//     k = await openKeyboard({ name: 'Petra', day: 'Today 8:12', messages: [{ text: 'Are you coming?' }] })
//     p = k.with(t)                                  the same things, photographed
//   },
//   film: async (t) => {
//     await t.use('phone', k.surface)                a 1280×800 page with a phone on it
//     await t.show()
//     await t.look(await k.rect('keyboard'), { max: 2.4 })
//     await p.tap('mic', { on: 'microphone' })       "Listening…"
//     await p.hear('yes I’m on my way with the proofs', { on: 'say' })     words, one by one
//     await p.tap('mic', { on: 'again' })            "Writing it up…", which waits for
//     await p.answer('Yes, I’m on my way with the proofs.', { on: 'clean' })
//   }
//
// Every change is: do it to the phone, wait until its screen is still, take its
// picture and put it on the page. What `k.` does ends with the page showing it;
// what `p.` does also writes it into the take, and takes `on` as everything in
// a lesson does. A step costs one to three seconds of filming, and twenty or
// thirty when the machine is very busy. One lesson at a time: there is one phone.
//
//   the app       k.messages({ name, note, day, messages: [{ me, text }], field })
//                 k.messages([...])                  the same app with other bubbles
//                 k.mail({ to, subject, field })     a letter being written
//                 k.signIn({ title, email, focus: 'password' })    where the keyboard only types
//                 k.put('text')                      what is in the field, cursor at the end
//                 k.select('some of it')             select those words of it
//                 What is not named stays as it was. The send button works.
//   the keyboard  k.tap(what)        press it and let go
//                 k.press(what), k.lift()             down, and up: a pressed key shows between
//                 k.long(what)       hold a top-row key: its number; not let go until lift()
//                 k.type(text)       on the real keys, Shift and symbols and all
//                 k.slide(n)         the cursor along the space bar: n characters, left if negative
//   turning it on k.settings()       the phone's own list of keyboards, Jatayu's off. Then
//                                    k.tap('turn on'), k.tap('OK') twice, k.messages(...),
//                                    k.wait('switch') (the phone's own keyboard is up),
//                                    k.tap('switch'), k.wait('mic')
//                 k.ready()          straight to Jatayu's keyboard, on and up
//   the computer  k.hear('words so far')              what it has heard, all of it, each time
//                 k.answer('text')   what it writes: for a dictation ended, Rewrite or Ask.
//                                    Until then the bar says "Writing it up…", "Rewriting…"
//                                    or "Thinking…"
//                 k.sent             what the keyboard has sent it: [{ name, args }]
//                 k.fail(name, code, message)         say no to the next `name` instead
//   all in one    k.say({ words, clean, by, each }), k.rewrite({ to, replace, each }),
//                 k.ask({ words, answer, insert, each });  each(stage) after every change
//   pictures      k.refresh()        take the phone's picture and show it
//                 k.wait(what)       the same, once that is on the phone: another keyboard is
//                                    slow to come up the first time
//                 k.shot(file)       write the page (or, with { phone: true }, the phone's own picture)
//                 await k.rect(what)                  {x, y, w, h} on the page, for look, point, mark
//   the end       await k.close()
//
// `what` is: 'mic', 'ask', 'rewrite', 'undo', 'insert' ('Replace' for a
// rewrite), 'cancel', 'preview', 'bar', 'said' (the bar's words), 'keys',
// 'keyboard', 'field', 'send', 'header', 'phone', 'switch' (the phone's own
// button that changes keyboard), 'space', 'shift', 'delete', 'enter', 'globe',
// '?123', a key's own letter, any text on the screen, or a list of these (what
// holds them all). `await` it: it asks the phone.

import { execFile, execFileSync, spawn } from 'node:child_process'
import { createHash, X509Certificate } from 'node:crypto'
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:https'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { WebSocketServer } from 'ws'
import { browser, FILM_CSS } from './lib.mjs'

const W = 1280
const H = 800
const CACHE = join(homedir(), '.cache/jatayu-lessons/keyboard-rig')
const APK = join(CACHE, 'build/app/outputs/apk/debug/app-debug.apk')
const APP = 'app.jatayu.rig'
const IME = `${APP}/app.jatayu.phone.JatayuKeyboardService`
const GBOARD = 'com.google.android.inputmethod.latin/com.android.inputmethod.latin.LatinIME'
const VOICE = 'com.google.android.tts/com.google.android.apps.speech.tts.googletts.settings.asr.voiceime.VoiceInputMethodService'
const SDK = process.env.ANDROID_HOME || join(homedir(), 'Android/Sdk')
const PORT = Number(process.env.JL_PHONE_PORT || 5580)
const SERIAL = `emulator-${PORT}`
const PID = join(CACHE, 'phone.pid')
/** How long a key is held before it means its other character, on this phone:
 *  longer than a picture takes. */
const LONG = 4000

/** On the phone: wait until its screen has changed from the last picture (when
 *  told that it will) and is the same twice running, then write the picture. */
const STILL = '/data/local/tmp/jl-still.sh'
const STILL_SH = `last=/data/local/tmp/jl-last
look() { screencap | md5sum; }
now=$(look)
n=0
while [ "$1" = 1 ] && [ "$now" = "$(cat $last 2>/dev/null)" ] && [ $n -lt 12 ]; do now=$(look); n=$((n+1)); done
n=0
while [ $n -lt 16 ]; do was=$now; now=$(look); [ "$now" = "$was" ] && break; n=$((n+1)); done
echo "$now" > $last
screencap -p
`

/** A key down, and the picture once that shows: one command, so that it is
 *  taken before a held key turns into its other character. */
const pressed = (at) => `look() { screencap | md5sum; }; was=$(look); input motionevent DOWN ${at}; for i in 1 2 3 4; do [ "$(look)" != "$was" ] && break; done; screencap -p`

/** The phone's own description of what is on its screen, printed. */
const LOOK = 'uiautomator dump --windows /data/local/tmp/ui.xml >/dev/null 2>&1; cat /data/local/tmp/ui.xml 2>/dev/null; rm -f /data/local/tmp/ui.xml'

/** On a busy machine a phone kills what does not answer it within seconds, its
 *  own status bar included, and never finishes starting. This makes it wait
 *  twenty times as long. It is read once, as Android starts, so Android starts
 *  again. */
const PATIENT = 'su 0 setprop ro.hw_timeout_multiplier 20 && su 0 sh -c "stop; start" && echo patient'

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const until = async (yes, seconds) => {
  for (let i = 0; !yes() && i < seconds * 10; i++) await sleep(100)
}
const hash = (b) => createHash('md5').update(b).digest('hex')

// ── the phone ──────────────────────────────────────────────────────────────

function adb(args, o = {}) {
  return new Promise((ok, no) => {
    const c = execFile(join(SDK, 'platform-tools/adb'), ['-s', SERIAL, ...args], { encoding: 'buffer', maxBuffer: 1 << 26, timeout: o.timeout ?? 60000 }, (e, out, err) => {
      if (e) no(new Error(`adb ${args.join(' ').slice(0, 90)}: ${e.killed ? 'it took too long' : String(err.length ? err : e.message).trim()}`))
      else ok(o.raw ? out : out.toString())
    })
    if (o.input !== undefined) c.stdin.end(o.input)
  })
}
const sh = (command, o) => adb(['shell', command], o)

const on = () => sh('getprop sys.boot_completed', { timeout: 8000 }).then((s) => s.trim() === '1', () => false)

/** Start the phone if it is off: the AVD `ky_pixel7`, with no window, no sound,
 *  and nothing it does kept. True when this started it. */
export async function startPhone({ avd = 'ky_pixel7', log = console.log } = {}) {
  if (await on()) return false
  mkdirSync(join(CACHE, 'logs'), { recursive: true })
  const out = openSync(join(CACHE, 'logs/emulator.log'), 'w')
  // No display to open a window on, and no sound card to open.
  const env = { ...process.env, QEMU_AUDIO_DRV: 'none' }
  delete env.DISPLAY
  delete env.WAYLAND_DISPLAY
  const c = spawn(join(SDK, 'emulator/emulator'), ['-avd', avd, '-port', String(PORT), '-read-only', '-no-window', '-no-audio', '-no-boot-anim', '-gpu', 'swiftshader_indirect', '-no-snapshot-load', '-no-snapshot-save'], { detached: true, stdio: ['ignore', out, out], env })
  closeSync(out)
  c.unref()
  let gone = null
  c.on('exit', (code) => (gone = code ?? 1))
  writeFileSync(PID, String(c.pid))
  log('the phone is starting (two minutes, or ten on a busy machine)')
  const by = Date.now() + 900000
  let patient = false
  while (!(await on())) {
    if (gone !== null) throw new Error(`the emulator stopped (${gone}): see ${CACHE}/logs/emulator.log`)
    if (Date.now() > by) throw new Error(`the phone did not start in fifteen minutes: see ${CACHE}/logs/emulator.log`)
    if (!patient) patient = await sh(PATIENT, { timeout: 30000 }).then((s) => s.includes('patient'), () => false)
    await sleep(patient ? 3000 : 700)
  }
  return true
}

/** Stop the phone, if this file started it. */
export function stopPhone() {
  if (!existsSync(PID)) return false
  try {
    execFileSync(join(SDK, 'platform-tools/adb'), ['-s', SERIAL, 'emu', 'kill'], { stdio: 'ignore', timeout: 15000 })
  } catch {
    try {
      process.kill(Number(readFileSync(PID, 'utf8')))
    } catch {}
  }
  rmSync(PID, { force: true })
  return true
}

/** Unlocked, and able to say what is on its screen. For the first few minutes
 *  after it starts, a phone on a busy machine is neither. */
async function settled() {
  const by = Date.now() + 600000
  for (;;) {
    const out = await sh(`input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard; sleep 1; dumpsys window policy | grep -m1 showing=false && ${LOOK}`, { timeout: 60000 }).catch(() => '')
    if (out.includes('<window')) return
    if (Date.now() > by) throw new Error('the phone is on, but ten minutes later it is still locked or too slow to use')
    await sleep(3000)
  }
}

/** The keyboard installed and chosen, and a phone that is tidy and still. */
async function dressPhone({ clock = '0820', hours = 24, indicator = false } = {}) {
  if (!existsSync(APK)) throw new Error(`there is no ${APK}: run capture/phone-rig/build.sh`)
  const has = await sh(`md5sum $(pm path ${APP} 2>/dev/null | cut -d: -f2) 2>/dev/null | cut -d' ' -f1`).catch(() => '')
  if (has.trim() !== hash(readFileSync(APK))) await adb(['install', '-r', '-t', '-g', APK], { timeout: 180000 })
  await sh(`cat > ${STILL}`, { input: STILL_SH })
  await settled()
  const demo = (c) => `am broadcast -a com.android.systemui.demo -e command ${c} >/dev/null`
  await sh([
    ...['window_animation_scale', 'transition_animation_scale', 'animator_duration_scale'].map((s) => `settings put global ${s} 0`),
    'settings put system screen_off_timeout 86400000',
    'settings put system font_scale 1.0',
    `settings put system time_12_24 ${hours}`,
    `settings put secure long_press_timeout ${LONG}`,
    'settings put secure show_ime_with_hard_keyboard 1',
    'settings put global heads_up_notifications_enabled 0',
    'settings put global sysui_demo_allowed 1',
    'settings put global hide_error_dialogs 1',
    'svc power stayon true',
    // Android's green mark while an app listens, which comes and goes over the
    // battery. It is the phone's, not the keyboard's.
    `su 0 device_config put privacy camera_mic_icons_enabled ${indicator}`,
    'cmd uimode night no >/dev/null',
    `pm grant ${APP} android.permission.RECORD_AUDIO`,
    `ime enable ${IME} >/dev/null`,
    `ime set ${IME} >/dev/null`,
    `ime disable ${VOICE} >/dev/null`,
    // The whole app, where this phone has it, is a second keyboard of the same
    // name. Nothing done to this phone is kept.
    'pm disable-user --user 0 app.jatayu.Jatayu >/dev/null 2>&1',
    demo('exit'),
    demo('enter'),
    demo(`clock -e hhmm ${clock}`),
    demo('battery -e level 100 -e plugged false'),
    demo('network -e wifi show -e level 4 -e fully true'),
    demo('network -e mobile hide'),
    demo('notifications -e visible false'),
    // A phone that has just started is slow at all of this.
  ].join('; '), { timeout: 300000 })
}

// ── the computer the keyboard is connected to ──────────────────────────────

/** A certificate of its own, as the person's computer has: the keyboard knows
 *  it by its fingerprint. */
function identity() {
  const key = join(CACHE, 'computer.key')
  const crt = join(CACHE, 'computer.crt')
  if (!existsSync(crt)) {
    mkdirSync(CACHE, { recursive: true })
    execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-days', '3650', '-subj', '/CN=jatayu', '-keyout', key, '-out', crt], { stdio: 'ignore' })
  }
  const cert = readFileSync(crt)
  return { key: readFileSync(key), cert, pin: new X509Certificate(cert).fingerprint256.replaceAll(':', '').toLowerCase() }
}

/** `/v1/call/{name}` and `/v1/dictation`, as crates/jatayu-server has them.
 *  It writes nothing until it is told what. */
async function computer() {
  const { key, cert, pin } = identity()
  const pc = { pin, sent: [], heard: '', socket: null, waiting: null, refuse: {}, audio: 0 }
  const server = createServer({ key, cert }, (req, res) => {
    const chunks = []
    req.on('data', (c) => chunks.push(c))
    req.on('end', async () => {
      const name = req.url.replace('/v1/call/', '')
      const args = JSON.parse(Buffer.concat(chunks).toString() || '{}')
      const say = (code, body) => {
        res.writeHead(code, { 'content-type': 'application/json' })
        res.end(JSON.stringify(body))
      }
      // The keyboard's look, each time it opens, at whether the computer is there.
      if (name !== 'list_tools') pc.sent.push({ name, args })
      const no = pc.refuse[name]
      delete pc.refuse[name]
      if (no) return say(no.code === 'unauthorized' ? 401 : 409, no)
      if (name === 'list_tools') return say(200, {})
      const result = await new Promise((ok) => (pc.waiting = ok))
      say(200, { id: 'assist-1', original: args.text, result })
    })
  })
  const wss = new WebSocketServer({ noServer: true })
  server.on('upgrade', (req, socket, head) => {
    if (req.url !== '/v1/dictation') return socket.destroy()
    wss.handleUpgrade(req, socket, head, (ws) => {
      const event = (event) => ws.readyState === 1 && ws.send(JSON.stringify({ type: 'event', event }))
      ws.on('message', (data, binary) => {
        if (binary) return void (pc.audio += data.length - 1)
        const m = JSON.parse(data.toString())
        if (m.type === 'open') {
          pc.sent.push({ name: 'dictation', args: m })
          pc.heard = ''
          ws.send('{"type":"opened"}')
          event({ type: 'state', state: 'listening' })
          pc.socket = { ws, event }
        } else if (m.type === 'stop') {
          event({ type: 'state', state: 'finishing' })
          event({ type: 'ended', reason: 'stopped', text: pc.heard, error: null })
          pc.socket = null
          ws.close()
        } else if (m.type === 'cancel') pc.socket = null
      })
      ws.on('close', () => {
        if (pc.socket?.ws === ws) pc.socket = null
      })
      ws.on('error', () => {})
    })
  })
  // What is open here must not keep a finished film from ending.
  server.on('connection', (s) => s.unref())
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok))
  server.unref()
  pc.port = server.address().port
  pc.close = () => {
    for (const ws of wss.clients) ws.terminate()
    server.closeAllConnections()
    server.close()
  }
  return pc
}

// ── what is on its screen ──────────────────────────────────────────────────

const ENT = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" }
const plain = (s) => s.replace(/&(#x?[\da-f]+|\w+);/gi, (m, e) => (e[0] === '#' ? String.fromCodePoint(e[1] === 'x' ? parseInt(e.slice(2), 16) : Number(e.slice(1))) : (ENT[e] ?? m)))

/** Every view on the screen, from the phone's own description of it. */
function views(xml) {
  const all = []
  let window = ''
  for (const [tag, kind] of xml.matchAll(/<(window|node)\b[^>]*>/g)) {
    const a = Object.fromEntries([...tag.matchAll(/([\w-]+)=(?:"([^"]*)"|'([^']*)')/g)].map(([, k, v, w]) => [k, plain(v ?? w)]))
    if (kind === 'window') {
      window = a.type
      continue
    }
    const [x, y, r, b] = a.bounds.match(/-?\d+/g).map(Number)
    if (r > x && b > y) all.push({ window, text: a.text, desc: a['content-desc'], id: a['resource-id'].split('/').pop(), type: a.class.split('.').pop(), hint: a.hint ?? '', x, y, w: r - x, h: b - y })
  }
  return all
}

const around = (rs) => {
  const x = Math.min(...rs.map((r) => r.x))
  const y = Math.min(...rs.map((r) => r.y))
  return { x, y, w: Math.max(...rs.map((r) => r.x + r.w)) - x, h: Math.max(...rs.map((r) => r.y + r.h)) - y }
}

function find(all, what, px) {
  if (Array.isArray(what)) return around(what.map((w) => find(all, w, px)))
  const ime = all.filter((v) => v.window === 'TYPE_INPUT_METHOD')
  const app = all.filter((v) => v.window === 'TYPE_APPLICATION')
  const keys = ime.filter((v) => v.type === 'Button')
  const pad = ime.find((v) => v.type === 'ViewGroup')
  const button = (text) => ime.find((v) => v.type === 'TextView' && v.text === text)
  const key = (desc) => keys.find((v) => v.desc === desc)
  const bar = pad && { x: 0, y: pad.y - 126, w: px.w, h: 126 }
  const cancel = button('Cancel')
  const named = {
    phone: () => ({ x: 0, y: 0, w: px.w, h: px.h }),
    keyboard: () => ime[0],
    keys: () => pad,
    bar: () => bar,
    mic: () => ime.find((v) => v.desc === 'Dictate' || v.desc === 'Stop'),
    undo: () => ime.find((v) => v.desc === 'Undo'),
    ask: () => button('Ask'),
    rewrite: () => button('Rewrite'),
    insert: () => button('Insert') ?? button('Replace'),
    replace: () => button('Replace'),
    cancel: () => cancel,
    // The smallest box that holds Cancel and what is over it.
    preview: () => cancel && ime.filter((v) => v.type === 'LinearLayout' && v.w < px.w && v.h > cancel.h * 1.5 && v.x <= cancel.x && v.y <= cancel.y && v.y + v.h >= cancel.y + cancel.h).sort((a, b) => a.h - b.h)[0],
    said: () => bar && ime.find((v) => v.type === 'TextView' && v.y >= bar.y && !['Ask', 'Rewrite'].includes(v.text)),
    switch: () => ime.find((v) => v.id === 'input_method_nav_ime_switcher'),
    field: () => app.find((v) => v.id === 'field'),
    // In the phone's settings.
    'turn on': () => app.find((v) => v.type === 'Switch' && v.desc === 'Jatayu keyboard'),
    password: () => app.find((v) => v.id === 'secret'),
    send: () => app.find((v) => v.desc === 'Send message'),
    header: () => ({ x: 0, y: 136, w: px.w, h: 153 }),
    space: () => key('Space'),
    delete: () => key('Delete'),
    shift: () => keys.find((v) => /^(Shift|Caps lock)/.test(v.desc)),
    enter: () => pad && keys[keys.length - 1],
    globe: () => key('Next keyboard'),
    '?123': () => key('Symbols'),
    abc: () => key('Letters'),
  }
  const v = named[what]?.() ?? key(what) ?? key(what.toUpperCase()) ?? all.find((v) => v.text === what || v.desc === what) ?? all.find((v) => v.text.includes(what))
  if (!v) throw new Error(`"${what}" is not on the phone's screen`)
  return v
}

// ── the page ───────────────────────────────────────────────────────────────

/** Where the phone's screen is on the page, in CSS pixels. */
const SCREEN = (() => {
  const h = 736
  const w = Math.round((h * 1080) / 2400)
  return { x: (W - w) / 2, y: (H - h) / 2, w, h }
})()

const HTML = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Phone</title><style>
  * { box-sizing: border-box; margin: 0 }
  html, body { width: ${W}px; height: ${H}px; overflow: hidden }
  body { background: radial-gradient(90% 80% at 82% -8%, #cfdcea 0%, transparent 60%), radial-gradient(80% 90% at 0% 110%, #e9d9c6 0%, transparent 58%), #dfe1df }
  .body { position: absolute; left: ${SCREEN.x - 9}px; top: ${SCREEN.y - 9}px; width: ${SCREEN.w + 18}px; height: ${SCREEN.h + 18}px; border-radius: 45px; background: #1b1917; box-shadow: 0 0 0 1.5px #45413b, 0 34px 70px -10px rgba(40,34,24,.40), 0 10px 24px rgba(40,34,24,.18) }
  .side { position: absolute; left: ${SCREEN.x + SCREEN.w + 10}px; width: 3px; border-radius: 0 2px 2px 0; background: #2d2a26 }
  img { position: absolute; left: ${SCREEN.x}px; top: ${SCREEN.y}px; width: ${SCREEN.w}px; height: ${SCREEN.h}px; border-radius: 36px; background: #fff }
  .eye { position: absolute; left: ${W / 2 - 5}px; top: ${SCREEN.y + 12}px; width: 10px; height: 10px; border-radius: 5px; background: #1b1917 }
  ${FILM_CSS}
</style></head><body><div class="side" style="top:190px;height:46px"></div><div class="side" style="top:262px;height:84px"></div><div class="body"></div><img alt=""><div class="eye"></div></body></html>`

// ── the whole thing ────────────────────────────────────────────────────────

/** o: what `messages` takes, for the first screen, or `scene: { kind, … }`;
 *  clock '0820', hours 24 or 12; indicator: true keeps Android's green mark at
 *  the top while the microphone is open; dpr 3. */
export async function openKeyboard(o = {}) {
  const mine = await startPhone()
  if (mine && !process.env.JL_KEEP_PHONE) process.once('exit', stopPhone)
  await dressPhone(o)
  const pc = await computer()
  await sh(`run-as ${APP} sh -c 'mkdir -p files && cat > files/keyboard.json'`, {
    input: JSON.stringify({ host: `10.0.2.2:${pc.port}`, fingerprint: pc.pin, name: 'Computer', user: 'sam', token: 'lesson', deviceId: 'phone', connectionId: 'lesson' }),
  })

  const b = await browser()
  const dpr = o.dpr ?? 3
  const context = await b.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: dpr, locale: 'en-US' })
  const page = await context.newPage()
  await page.setContent(HTML)

  let now = '' // the picture on the page
  let seen = null // the views in it, once somebody asks
  let px = { w: 1080, h: 2400 }
  let field = '' // what is in the field, as far as is known
  let caret = null // where in it the cursor has been slid to; null is the end
  let down = null

  const picture = () => adb(['exec-out', 'screencap', '-p'], { raw: true })
  const put = async (png) => {
    const id = hash(png)
    if (id === now) return
    px = { w: png.readUInt32BE(16), h: png.readUInt32BE(20) }
    await page.evaluate(async (src) => {
      const img = document.querySelector('img')
      img.src = src
      await img.decode()
    }, `data:image/png;base64,${png.toString('base64')}`)
    now = id
    seen = null
  }
  const screen = async () => {
    if (!seen) {
      for (let i = 0; ; i++) {
        const out = await sh(LOOK).catch(() => '')
        seen = views(out)
        if (seen.length) break
        if (i > 7) throw new Error('the phone would not say what is on its screen')
        await sleep(500 * i)
      }
    }
    return seen
  }
  const spot = async (what) => {
    const v = typeof what === 'object' && !Array.isArray(what) ? what : find(await screen(), what, px)
    return { x: Math.round(v.x + v.w / 2), y: Math.round(v.y + v.h / 2) }
  }

  const k = {
    page,
    surface: { page, kind: 'desk', touch: true, viewport: { width: W, height: H }, dpr },
    sent: pc.sent,
    /** Bytes of sound the keyboard has sent, all of it silence. */
    get audio() {
      return pc.audio
    },

    /** Show the phone as it is now, once it is still. `changed`: something was
     *  done to it, so wait for that to show (up to three seconds) first. */
    async refresh({ changed = false } = {}) {
      if (changed) seen = null
      await put(await adb(['exec-out', `sh ${STILL} ${changed ? 1 : 0}`], { raw: true }))
      return k
    },
    /** Until `what` is on the phone's screen; then show it. */
    async wait(what, seconds = 60) {
      for (const by = Date.now() + seconds * 1000; ; await sleep(500)) {
        seen = null
        try {
          find(await screen(), what, px)
          return k.refresh()
        } catch (e) {
          if (Date.now() > by) throw e
        }
      }
    },
    async shot(file, { phone = false } = {}) {
      if (phone) writeFileSync(file, await picture())
      else await page.screenshot({ path: file })
      return file
    },
    async rect(what) {
      const v = find(await screen(), what, px)
      const s = SCREEN.w / px.w
      return { x: SCREEN.x + v.x * s, y: SCREEN.y + v.y * s, w: v.w * s, h: v.h * s }
    },
    /** Everything on the phone's screen: { text, desc, id, x, y, w, h }. */
    views: screen,

    // ── the app under it ───────────────────────────────────────────────
    async scene(scene) {
      const kind = scene.kind ?? k.kind ?? 'messages'
      if (kind !== k.kind) field = ''
      k.kind = kind
      caret = null
      if (scene.field !== undefined) field = scene.field
      const extra = Buffer.from(JSON.stringify({ kind, ...scene })).toString('base64')
      await sh(`am start -W -n ${APP}/.StageActivity --es scene ${extra} >/dev/null`)
      return k.refresh({ changed: true })
    },
    messages: (m) => k.scene({ kind: 'messages', ...(Array.isArray(m) ? { messages: m } : m) }),
    mail: (m) => k.scene({ kind: 'mail', ...m }),
    signIn: (m) => k.scene({ kind: 'signin', ...m }),
    put: (text) => k.scene({ field: text }),
    async select(words) {
      const text = await k.text()
      const at = text.indexOf(words)
      if (at < 0) throw new Error(`"${words}" is not in the field: "${text}"`)
      return k.scene({ select: [at, at + words.length] })
    },
    /** What is in the field. */
    async text() {
      const v = find(await screen(), 'field', px)
      return (field = v.text === v.hint ? '' : v.text)
    },

    // ── the keyboard ───────────────────────────────────────────────────
    async tap(what, { wait = true } = {}) {
      caret = null
      const p = await spot(what)
      const asked = pc.sent.length
      const heard = pc.socket
      await sh(`input tap ${p.x} ${p.y}`)
      // These speak to the computer. On a slow phone the screen can be still
      // before they have.
      if (wait && what === 'globe') await sh('for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do dumpsys window | grep mCurrentFocus | grep -q Switcher && break; sleep 0.5; done')
      if (wait && ['mic', 'ask', 'rewrite'].includes(what)) await until(() => pc.sent.length > asked && (!heard || pc.sent.at(-1).name !== 'dictation'), 20)
      return k.refresh({ changed: wait })
    },
    async press(what) {
      down = await spot(what)
      await put(await adb(['exec-out', pressed(`${down.x} ${down.y}`)], { raw: true }))
      return k
    },
    async lift() {
      if (!down) return k
      await sh(`input motionevent UP ${down.x} ${down.y}`)
      down = null
      return k.refresh({ changed: true })
    },
    async long(what) {
      down = await spot(what)
      await sh(`input motionevent DOWN ${down.x} ${down.y}; sleep ${(LONG + 400) / 1000}`)
      return k.refresh()
    },
    /** `each(i, letter)` with every key pressed down, and once at the end. */
    async type(text, { each } = {}) {
      await k.text()
      let keys = null // where they are on the face that is up
      const face = async () => (keys ??= Object.fromEntries((await screen()).filter((v) => v.window === 'TYPE_INPUT_METHOD' && v.type === 'Button').map((v) => [v.desc.replace(/^(Shift|Caps lock).*/, 'Shift').replace(/^[A-Z]$/, (c) => c.toLowerCase()), v])))
      const go = async (name) => {
        const v = (await face())[name]
        await sh(`input tap ${v.x + v.w / 2} ${v.y + v.h / 2}`)
        keys = seen = null
        await sleep(120)
      }
      for (let i = 0; i < text.length; i++) {
        const c = text[i]
        const low = c.toLowerCase()
        const name = c === ' ' ? 'Space' : c === '\n' ? 'Enter' : low
        if (!(await face())[name]) {
          await go((await face()).Letters && /[a-z]/.test(low) ? 'Letters' : 'Symbols')
          if (!(await face())[name]) await go('More symbols')
          if (!(await face())[name]) throw new Error(`there is no key for "${c}"`)
        }
        // Capitals come by themselves where a sentence starts.
        const capital = k.kind !== 'signin' && /(^|[.!?]\s+|\n)$/.test(field.slice(0, caret ?? field.length))
        if (/[a-z]/.test(low) && (c !== low) !== capital) await sh(`input tap ${keys.Shift.x + 40} ${keys.Shift.y + 40}`)
        const v = keys[name]
        const at = `${v.x + v.w / 2} ${v.y + v.h / 2}`
        if (each) {
          await put(await adb(['exec-out', pressed(at)], { raw: true }))
          await each(i, c)
          await sh(`input motionevent UP ${at}`)
        } else await sh(`input tap ${at}`)
        if (caret === null) field += c
        else field = field.slice(0, caret) + c + field.slice(caret++)
        // A space after a symbol is back to letters.
        if (c === ' ' && !keys.q) keys = seen = null
      }
      await k.refresh({ changed: true })
      if (each) await each(text.length, '')
      return k
    },
    /** Slide on the space bar; `each(i, finger)` after every character, with
     *  where the finger is on the page. */
    async slide(n, { each } = {}) {
      caret = (caret ?? (await k.text()).length) + n
      const at = await spot('space')
      const way = Math.sign(n)
      const d = 2.625
      let x = at.x - way * 9 * d * (Math.abs(n) / 2)
      await sh(`input motionevent DOWN ${Math.round(x)} ${at.y}; input motionevent MOVE ${Math.round((x += way * 17 * d))} ${at.y}`)
      for (let i = 0; i < Math.abs(n); i++) {
        x += way * 9 * d + way * 0.2
        await sh(`input motionevent MOVE ${Math.round(x)} ${at.y}`)
        if (each) {
          await k.refresh({ changed: true })
          const s = SCREEN.w / px.w
          await each(i, { x: SCREEN.x + x * s, y: SCREEN.y + at.y * s, down: true })
        }
      }
      await sh(`input motionevent UP ${Math.round(x)} ${at.y}`)
      return k.refresh({ changed: !each })
    },

    // ── turning it on ──────────────────────────────────────────────────
    /** The phone's own list of keyboards, with Jatayu's still off. After it,
     *  the app under the keyboard comes up with the phone's own keyboard. */
    async settings() {
      await sh([
        `ime set ${GBOARD}`,
        `ime disable ${IME}`,
        `ime disable ${VOICE}`,
        'am force-stop com.android.settings',
        'am start -W -a android.settings.INPUT_METHOD_SETTINGS',
      ].map((c) => `${c} >/dev/null 2>&1`).join('; '))
      return k.refresh({ changed: true })
    },
    /** Jatayu's keyboard up, on and connected, however things were left. */
    async ready() {
      await sh(`am broadcast -a android.intent.action.CLOSE_SYSTEM_DIALOGS >/dev/null; ime enable ${IME} >/dev/null; ime set ${IME} >/dev/null`)
      for (let i = 0; ; i++) {
        // A cold phone brings it up late, and it looks for the computer then.
        seen = null
        if ((await screen()).some((v) => v.desc === 'Dictate')) break
        if (i > 15) throw new Error(`the keyboard did not come up connected. It says: ${seen.filter((v) => v.window === 'TYPE_INPUT_METHOD' && v.text).map((v) => v.text).join(' / ') || 'nothing'}`)
        await sleep(700)
      }
      return k.refresh()
    },

    // ── the computer ───────────────────────────────────────────────────
    async hear(words) {
      await until(() => pc.socket, 20)
      if (!pc.socket) throw new Error('the keyboard is not listening: tap the microphone or Ask first')
      pc.heard = words
      pc.socket.event({ type: 'heard', text: words, pending: '' })
      return k.refresh({ changed: true })
    },
    async answer(text) {
      await until(() => pc.waiting, 20)
      if (!pc.waiting) throw new Error('the keyboard has asked for nothing: end the dictation, or tap Rewrite')
      const go = pc.waiting
      pc.waiting = null
      go(text)
      return k.refresh({ changed: true })
    },
    fail(name, code, message = '') {
      pc.refuse[name] = { code, message }
    },

    // ── all in one ─────────────────────────────────────────────────────
    /** Dictate: `words` come `by` at a time, then `clean` takes their place. */
    async say({ words, clean, by = 1, what = 'mic', each = () => {} }) {
      await k.tap(what)
      await each('listening')
      const parts = words.split(/(?<=\s)/)
      for (let i = by; i < parts.length + by; i += by) {
        await k.hear(parts.slice(0, i).join('').trimEnd())
        await each('words')
      }
      await k.tap('mic')
      await each('writing')
      await k.answer(clean)
      await each('done')
      return k
    },
    /** Rewrite what is selected, or the words before the cursor. */
    async rewrite({ to, replace = true, each = () => {} }) {
      await k.tap('rewrite')
      await each('writing')
      await k.answer(to)
      await each('preview')
      if (replace) {
        await k.tap('replace')
        await each('done')
      }
      return k
    },
    /** Ask, out loud: the words stay in the bar and the answer is shown first. */
    async ask({ words, answer, insert = true, by, each = () => {} }) {
      await k.say({ words, clean: answer, by, what: 'ask', each: (s) => each(s === 'done' ? 'preview' : s) })
      if (insert) {
        await k.tap('insert')
        await each('done')
      }
      return k
    },

    /** The same, photographed for a lesson: `const p = k.with(t)`. */
    with(t) {
      const show = (fn) => async (o = {}) => {
        await fn()
        await t.show(o)
      }
      return {
        /** The pointer goes to it, presses, and what comes of it is shown. */
        async tap(what, o = {}) {
          await t.click(await k.rect(what), { settle: 60, ...o, then: () => k.tap(what) })
        },
        async point(what, o = {}) {
          await t.point(await k.rect(what), o)
        },
        /** Words heard, `by` at a time, at `pace` words a second. */
        async hear(words, o = {}) {
          const by = o.by ?? 1
          const parts = words.split(/(?<=\s)/)
          await t.frames(Math.ceil(parts.length / by), async (i) => {
            await k.hear(parts.slice(0, (i + 1) * by).join('').trimEnd())
          }, { on: o.on, fps: (o.pace ?? 3) / by, each: 0 })
        },
        answer: (text, o) => show(() => k.answer(text))(o),
        put: (text, o) => show(() => k.put(text))(o),
        select: (words, o) => show(() => k.select(words))(o),
        messages: (m, o) => show(() => k.messages(m))(o),
        press: (what, o) => show(() => k.press(what))(o),
        lift: (o) => show(() => k.lift())(o),
        long: (what, o) => show(() => k.long(what))(o),
        /** On the keys, each one seen going down, `cps` a second. */
        async type(text, o = {}) {
          // Taken first, then handed over: how many there are is only known then.
          const seq = []
          await k.type(text, { each: () => seq.push(page.evaluate(() => document.querySelector('img').src)) })
          const srcs = await Promise.all(seq)
          await t.frames(srcs.length, (i) => page.evaluate(async (src) => {
            const img = document.querySelector('img')
            img.src = src
            await img.decode()
          }, srcs[i]), { on: o.on, fps: o.cps ?? 6, each: 0, sound: 'type' })
        },
        /** The cursor along the space bar, with the finger on it. */
        async slide(n, o = {}) {
          const at = []
          await k.slide(n, { each: async (i, f) => at.push({ ...f, src: await page.evaluate(() => document.querySelector('img').src) }) })
          await t.frames(at.length, async (i) => {
            await page.evaluate(async (src) => {
              const img = document.querySelector('img')
              img.src = src
              await img.decode()
            }, at[i].src)
            return { x: at[i].x, y: at[i].y, down: true }
          }, { on: o.on, fps: o.fps ?? 8, each: 0 })
          now = ''
          await k.refresh()
          await t.show({ fade: 3 })
        },
      }
    },

    async close() {
      pc.close()
      await context.close()
    },
  }

  await k.scene(o.scene ?? { kind: 'messages', name: o.name ?? 'Petra', note: o.note ?? '', day: o.day ?? '', messages: o.messages ?? [], field: o.field ?? '' })
  return k.ready()
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [what, file] = process.argv.slice(2)
  if (what === 'start') {
    await startPhone()
    await dressPhone()
    console.log(`the phone is on (${SERIAL}); \`node capture/keyboard.mjs stop\` when you are done`)
  } else if (what === 'stop') console.log(stopPhone() ? 'the phone is off' : 'no phone here was started by this script')
  else if (what === 'shot' && file) writeFileSync(file, await adb(['exec-out', 'screencap', '-p'], { raw: true }))
  else {
    console.error('usage: node capture/keyboard.mjs start | stop | shot <file.png>')
    process.exitCode = 1
  }
}

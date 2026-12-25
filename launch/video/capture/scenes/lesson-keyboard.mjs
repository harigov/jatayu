// What the keyboard lesson needs of its own: Jatayu's app on the very phone the
// keyboard is filmed on, so that the whole lesson happens on one phone.
//
// The app runs as it always does (the take's `app` surface, a phone-sized
// page nobody sees), and each picture of it is put on the rig's phone, under
// that phone's own clock and battery.

import { execFile } from 'node:child_process'
import { homedir } from 'node:os'
import { join } from 'node:path'

/** The rig's phone, in the page's CSS pixels and in its own (411 x 914 dp). */
const S = { x: 474.5, y: 32, w: 331, h: 736 }
const DP = { w: 411, h: 914 }
const Z = S.w / DP.w

/** What Jatayu has been asked to wait for: the chat, and the watch it began. */
const WAITING = 'Nadia’s reply about invoice 0142'
const watch = `
;((what) => {
  const init = mockJobsInit
  mockJobsInit = function (lend) {
    if (sink) return
    init(lend)
    const now = new Date()
    const friday = new Date(now)
    friday.setDate(friday.getDate() + 4)
    friday.setHours(18, 0, 0, 0)
    const at = now.toISOString()
    const c = 'c-nadia'
    jobs.length = 0
    jobs.push({ id: 'job-nadia', reason: '', progress: '', steps: 0, outputs: [], summary: '', conversationId: null, answered: false, attempts: 1, seen: true, updates: [],
      kind: { type: 'watch', what, probe: { type: 'assistant', how: 'Check the inbox for a reply from Nadia about invoice 0142.' } },
      askedIn: c, status: 'waiting', createdAt: at, startedAt: at, finishedAt: null,
      rules: { notifyWhen: 'when Nadia answers', act: '', everyMinutes: 15, until: friday.toISOString(), callMe: true },
      wakeAt: new Date(now.getTime() + 15 * 60000).toISOString(),
      observed: { fingerprint: 'n1', last: 'No reply yet.', checkedAt: at, checks: 1, failures: 0, trouble: '' } })
    lend.putConversation({ id: c, title: 'Nadia’s reply', createdAt: at, updatedAt: at })
    const call = 'call-nadia'
    lend.addMessage(message(c, 'user', 'Call me when Nadia writes back about the invoice. Keep looking until Friday.', { createdAt: at }))
    lend.addMessage(message(c, 'assistant', 'I’ll look every 15 minutes until Friday at 6 PM, and call you when Nadia answers.', { createdAt: at, toolCalls: [{ id: call, name: 'start_watch', arguments: { what, notify_when: 'when Nadia answers', call_me: true } }] }))
    lend.addMessage(message(c, 'tool', 'watching: ' + what, { toolCallId: call, createdAt: at }))
  }
})(${JSON.stringify(WAITING)})`

/** How the app is opened for it. */
export const APP = { kind: 'phone', viewport: { width: DP.w, height: DP.h }, dpr: 3, append: { 'mock-jobs.ts': watch } }

/** A word to the phone itself, for what the rig has no name for. */
export const phone = (command) =>
  new Promise((ok, no) => {
    const adb = join(process.env.ANDROID_HOME || join(homedir(), 'Android/Sdk'), 'platform-tools/adb')
    execFile(adb, ['-s', `emulator-${process.env.JL_PHONE_PORT || 5580}`, 'shell', command], { timeout: 60000 }, (e, out) => (e ? no(e) : ok(out)))
  })

/** The phone's own keyboard. It is shown in use, and its name is not. */
const OWN = 'com.google.android.inputmethod.latin'

/** A tap that moves the page under the finger, so that a button nobody should
 *  press comes up where it was: the tap is seen, the finger goes, and then the
 *  page changes. `act` does it, and `o.on` is the word it lands on. */
export async function tapAway(t, at, act, o) {
  await t.click(at, { on: o.on, settle: 60 })
  t.hide({ on: o.on })
  t.hold(0.2)
  await act()
  await t.show({ on: o.on, fade: 4 })
}

/** `t.mark` on the second word of a beat. That one first looks whether the
 *  screen has changed, and the soft shading behind the phone is not drawn alike
 *  twice, so it often shows the same picture again and the ring comes late. */
export async function ring(t, at, o) {
  t.push({ kind: 'mark', rect: await t.rect(at), pad: o.pad ?? 6, on: o.on, for: o.for ?? 1.8 })
}

/** The app on the phone `k` holds, for take `t`. */
export async function appOn(k, t) {
  const page = t.surfaces.app.page
  // The server of the filmed copy read this card before the app's words for it
  // changed, and does not look again. Asked for by another name, it reads the
  // file as it is.
  await page.route(/\/KeyboardCard\.svelte$/, async (route) => route.fulfill({ response: await route.fetch({ url: `${route.request().url()}?now` }) }))
  // Clear of the phone's status bar and gesture pill. The assistant's own head
  // does not clear the status bar by itself (ChatPanel's floating `.head` is
  // laid from the panel's edge, inside its padding), so it is moved here.
  await page.addStyleTag({ content: `
    :root { --edge-top: 52px !important; --edge-bottom: 24px !important }
    .panel.floating > .head { top: var(--safe-top) !important }` })
  // The bird drawn once, still. Animated, it takes every picture of the
  // phone's own page past its thirty seconds.
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await k.page.evaluate(({ S }) => {
    const box = document.createElement('div')
    box.id = 'jl-app'
    box.style.cssText = `position:absolute;left:${S.x}px;top:${S.y}px;width:${S.w}px;height:${S.h}px;border-radius:36px;overflow:hidden;background:#fff;visibility:hidden`
    const shot = document.createElement('img')
    shot.id = 'jl-shot'
    shot.style.cssText = `left:0;top:0;width:100%;height:100%;border-radius:0`
    const top = document.createElement('div')
    top.id = 'jl-top'
    top.style.cssText = `position:absolute;left:0;top:0;width:100%;height:${(136 / 2400) * S.h}px;background:0 0/100% auto;mix-blend-mode:multiply`
    const pill = document.createElement('div')
    pill.style.cssText = `position:absolute;left:50%;bottom:6.5px;width:87px;height:3px;margin-left:-43.5px;border-radius:2px;background:#5f5e62`
    box.append(shot, top, pill)
    document.querySelector('.eye').before(box)
  }, { S })
  // The phone's own top line, as it is over the messages, on white.
  const strip = () => k.page.evaluate(() => void (document.querySelector('#jl-top').style.backgroundImage = `url(${document.querySelector('img').src})`))
  await strip()

  const mod = {
    panels: '/src/lib/ui/panels.svelte.ts',
    state: '/src/lib/state.svelte.ts',
    agent: '/src/lib/assistant/agent.svelte.ts',
    calls: '/src/lib/phone/calls.svelte.ts',
    api: '/src/lib/api.ts',
    mail: '/src/lib/mail/mail.svelte.ts',
  }
  const a = {
    page,
    mod,
    /** Go to an app, or to the front of Settings, with nothing filmed. */
    async section(name) {
      await page.evaluate(async ([m, name]) => {
        const { panels } = await window.__jl.mod(m.panels)
        const { app } = await window.__jl.mod(m.state)
        if (name === 'settings') return panels.openSettings()
        panels.closeSettings?.()
        await app.setSection(name)
      }, [mod, name])
      await page.waitForTimeout(1500)
    },
    /** Keyboard & voice in Settings, once the keyboard is on and set up. */
    async card() {
      await page.evaluate(async (m) => {
        const { api } = await window.__jl.mod(m.api)
        await api.keyboardSetup()
        await api.keyboardOpenSettings()
        // Shut first: open already, it would not look again at what is done.
        const { panels } = await window.__jl.mod(m.panels)
        panels.closeSettings()
        await new Promise((r) => setTimeout(r, 600))
        panels.openSettings('keys')
      }, mod)
      await page.getByText('Tap the globe or keyboard button at the bottom').waitFor()
      await page.waitForTimeout(700)
    },
    /** A conversation out of the inbox, if it is still there. */
    async archived(id) {
      if (!(await page.locator(`[data-thread="${id}"]`).count())) return
      await page.evaluate(async ([m, id]) => (await window.__jl.mod(m.mail)).mail.archive(id), [mod, id])
      await page.waitForTimeout(1200)
    },
    /** The chat in which it was asked to call. */
    async waiting() {
      await page.evaluate(async (m) => {
        const { agent } = await window.__jl.mod(m.agent)
        await agent.load()
        if (!agent.open) await agent.toggle()
        await agent.openThread('c-nadia')
      }, mod)
      await page.waitForTimeout(1800)
    },
    /** The phone rings, as the computer makes it (`onRing`), over whatever
     *  is open. */
    async ring() {
      await page.evaluate(async ([m, title]) => {
        const { agent } = await window.__jl.mod(m.agent)
        if (agent.open) await agent.toggle()
        ;(await window.__jl.mod(m.calls)).calls.ringing = { id: 'call-nadia', title, conversation: 'c-nadia', ringing: true }
      }, [mod, 'Watch: ' + WAITING])
      await page.waitForTimeout(1200)
      // No key was pressed, so no ring of the keyboard's round Answer.
      await page.evaluate(() => document.activeElement?.blur())
    },
    /** The phone's own list of keyboards, with Jatayu's the only one in it. */
    async list() {
      await phone(`pm disable-user --user 0 ${OWN} >/dev/null`)
      await k.settings()
    },
    /** The phone's own keyboard again, and in use. */
    async own() {
      const ime = `${OWN}/com.android.inputmethod.latin.LatinIME`
      await phone(`pm enable ${OWN} >/dev/null; sleep 1; ime enable ${ime} >/dev/null; ime set ${ime} >/dev/null`)
    },
    /** Another time of day, on the phone and in the app: '1442'. The messages
     *  must be what the phone itself is showing. */
    async clock(hhmm) {
      await phone(`am broadcast -a com.android.systemui.demo -e command clock -e hhmm ${hhmm} >/dev/null`)
      await k.refresh()
      await strip()
      const now = await page.evaluate(() => Date.now())
      const then = new Date(now)
      then.setUTCHours(+hhmm.slice(0, 2), +hhmm.slice(2), 0)
      await page.context().clock.setFixedTime(then)
      await page.waitForTimeout(1300)
    },
    /** Let an Undo run out. */
    async later(seconds) {
      const now = await page.evaluate(() => Date.now())
      await page.context().clock.setFixedTime(new Date(now + seconds * 1000))
      await page.waitForTimeout(1300)
    },
    /** Put the app, as it is now, on the phone. */
    async up() {
      const png = await page.screenshot({ type: 'png', animations: 'allow' })
      await k.page.evaluate(async (src) => {
        const img = document.querySelector('#jl-shot')
        img.src = src
        await img.decode()
        document.querySelector('#jl-app').style.visibility = 'visible'
      }, `data:image/png;base64,${png.toString('base64')}`)
    },
    /** Take it away: the phone is back at its messages. */
    down: () => k.page.evaluate(() => void (document.querySelector('#jl-app').style.visibility = 'hidden')),
    /** Where something in the app is on the page: a locator, a CSS rect of
     *  the app's, or a list of those. */
    async rect(what) {
      if (Array.isArray(what)) {
        const rs = await Promise.all(what.map((w) => a.rect(w)))
        const x = Math.min(...rs.map((r) => r.x))
        const y = Math.min(...rs.map((r) => r.y))
        return { x, y, w: Math.max(...rs.map((r) => r.x + r.w)) - x, h: Math.max(...rs.map((r) => r.y + r.h)) - y }
      }
      if ('w' in what) return { x: S.x + what.x * Z, y: S.y + what.y * Z, w: what.w * Z, h: what.h * Z }
      await what.first().waitFor({ state: 'visible', timeout: 8000 })
      const b = await what.first().boundingBox()
      return a.rect({ x: b.x, y: b.y, w: b.width, h: b.height })
    },
    async settle(ms = 500) {
      await page.waitForTimeout(ms)
    },
    /** Do something to the app, then show it. */
    async change(fn, o = {}) {
      await fn()
      await a.settle(o.settle)
      await a.up()
      await t.show(o)
    },
    /** A finger on something in the app. */
    async tap(what, o = {}) {
      await t.click(await a.rect(what), {
        settle: 60,
        on: o.on,
        fade: o.fade,
        then: async () => {
          await what.first().tap()
          if (o.then) await o.then()
          await a.settle(o.settle)
          await a.up()
        },
      })
    },
    /** A finger drawn across a row and let go. `path` is where it goes, in the
     *  app's pixels from where it began, and how many pictures each way takes:
     *  [[-120, 18], [-120, 10], [-250, 14]]. */
    async swipe(row, path, o = {}) {
      const b = await row.first().boundingBox()
      const y = b.y + b.height / 2
      const x0 = path[0][0] > 0 ? b.x + b.width * 0.26 : b.x + b.width * 0.86
      const cdp = await page.context().newCDPSession(page)
      const touch = (type, x) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] })
      await touch('touchStart', x0)
      const ease = (k) => (k < 0.5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2)
      const at = []
      let from = 0
      for (const [to, n] of path) {
        for (let i = 1; i <= n; i++) at.push(x0 + from + (to - from) * ease(i / n))
        from = to
      }
      await t.frames(at.length, async (i) => {
        await touch('touchMove', at[i])
        await a.settle(20)
        await a.up()
        return { x: S.x + at[i] * Z, y: S.y + y * Z, down: true }
      }, { on: o.on, fps: 30, each: 0 })
      await touch('touchEnd')
      await cdp.detach()
      await a.settle(o.settle ?? 900)
      await a.up()
      await t.show({ fade: 6 })
      t.hide()
    },
  }
  return a
}

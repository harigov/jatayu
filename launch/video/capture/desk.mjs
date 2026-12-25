// A desktop for the lessons where Jatayu works over other apps: dictating
// into one, rewriting what is selected in one, the card before a call. The
// desktop and the other apps are plain invented ones drawn here; Jatayu's own
// parts are its real pages (`panel.html`, `writing.html`) in frames, fed what
// the desktop shell sends them.
//
//   const d = await openDesk({ now })              then t.use('desk', d.surface)
//   await d.win('letter', { title: 'Letter', x: 170, y: 90, w: 700, h: 600, html: '<p>…' })
//   await d.panel([card])                          the cards top right; [] for none.
//                                                  A card is PanelCard's JSON (ui/src/lib/types,
//                                                  crates/jatayu-app/src/voicetyping/pill.rs, offers/card.rs)
//   await d.writing({ text, x, y }, answers)       writing help over a selection;
//                                                  answers: { improve: 'the new text', ... }
//   await d.words('letter', '.body', 'text so far')
//   await d.select('letter', 'p:nth-child(2)')     select a paragraph; its rect comes back
//   d.applied()                                    what writing help handed back

import { browser, FILM_CSS, settle } from './lib.mjs'
import { BASE, NOW } from './world.mjs'

const W = 1280
const H = 800

/** What the pages in frames find where the desktop shell would be. */
const SHELL = `(() => {
  const page = location.pathname
  if (page !== '/panel.html' && page !== '/writing.html') return
  let next = 1
  const cbs = new Map(), listeners = {}
  const state = (window.__desk = { stack: [], answers: {}, applied: null, selection: null, height: 0, actions: [] })
  window.__emit = (event, payload) => { for (const id of listeners[event] ?? []) cbs.get(id)?.({ event, id, payload }) }
  window.__TAURI_INTERNALS__ = {
    transformCallback(cb) { const id = next++; cbs.set(id, cb); return id },
    unregisterCallback(id) { cbs.delete(id) },
    convertFileSrc: (p) => p,
    async invoke(cmd, args) {
      switch (cmd) {
        case 'plugin:event|listen': (listeners[args.event] ??= []).push(args.handler); return args.handler
        case 'panel_state': return JSON.parse(JSON.stringify(state.stack))
        case 'panel_theme': return '__THEME__'
        case 'panel_resize': state.height = args.height; if (window.frameElement) window.frameElement.style.height = args.height + 'px'; return null
        case 'panel_action': state.actions.push(args); return null
        case 'writing_selection': return state.selection
        case 'writing_apply': state.applied = args.text; if (window.frameElement) window.frameElement.style.display = 'none'; return { outcome: 'replaced' }
        case 'writing_dismiss': if (window.frameElement) window.frameElement.style.display = 'none'; return null
        case 'call': {
          if (args.name === 'rewrite_selection' || args.name === 'ask_assistant') {
            await new Promise((r) => (state.go = r))
            return { id: 'assist-1', result: state.answers[args.args.action ?? 'agent'] ?? args.args.text }
          }
          return null
        }
        default: return null
      }
    },
    metadata: { currentWindow: { label: page.slice(1, -5) }, currentWebview: { windowLabel: page.slice(1, -5), label: page.slice(1, -5) } },
  }
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
})()`

const HTML = (clock) => `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Desk</title>
<link rel="stylesheet" href="/src/styles/fonts.css">
<style>
  * { box-sizing: border-box; margin: 0 }
  html, body { width: ${W}px; height: ${H}px; overflow: hidden; font: 400 14px/1.5 "Inter Variable", "Inter", system-ui, sans-serif; color: #26231f; -webkit-font-smoothing: antialiased }
  body { background: radial-gradient(90% 80% at 82% -8%, #cfdcea 0%, transparent 60%), radial-gradient(80% 90% at 0% 110%, #e9d9c6 0%, transparent 58%), #dfe1df }
  .bar { position: absolute; inset: 0 0 auto 0; height: 30px; display: flex; align-items: center; justify-content: center; font-size: 12.5px; font-weight: 560; color: #37332d; background: rgba(255,255,255,.36); z-index: 5000 }
  .w { position: absolute; background: #fff; border-radius: 12px; box-shadow: 0 24px 60px -14px rgba(40,34,24,.34), 0 0 0 1px rgba(40,34,24,.09); display: flex; flex-direction: column; overflow: hidden }
  .w > header { height: 40px; flex: none; display: flex; align-items: center; padding: 0 14px; font-size: 13px; font-weight: 580; color: #55504a; border-bottom: 1px solid rgba(40,34,24,.08); background: #faf9f7 }
  .w > header b { flex: 1; font-weight: 580; text-align: center }
  .w > header i { width: 11px; height: 11px; border-radius: 6px; background: #dad6cf; margin-left: 7px }
  .w > .in { flex: 1; min-height: 0; overflow: hidden; position: relative }
  .doc { padding: 34px 44px; font-size: 16px; line-height: 1.65 }
  .doc h1 { font-size: 26px; line-height: 1.25; margin-bottom: 16px; font-weight: 640; letter-spacing: -.02em }
  .doc p { margin-bottom: 14px }
  .caret::after { content: ''; display: inline-block; width: 2px; height: 1.15em; vertical-align: -.2em; margin-left: 1px; background: #2b4596 }
  .chat { padding: 18px 20px; display: flex; flex-direction: column; gap: 10px; height: 100%; justify-content: flex-end; font-size: 14.5px }
  .chat .m { max-width: 74%; padding: 9px 14px; border-radius: 16px; background: #f0eeea }
  .chat .m.me { align-self: flex-end; background: #dde5f7 }
  .chat .box { margin-top: 8px; min-height: 44px; border: 1.5px solid rgba(40,34,24,.18); border-radius: 13px; padding: 10px 14px; color: #26231f }
  .chat .box:empty::before { content: 'Message'; color: #98928a }
  ::selection { background: #c9d6f5 }
  iframe { position: absolute; border: 0; background: transparent; color-scheme: normal }
  ${FILM_CSS}
</style></head><body><div class="bar">${clock}</div></body></html>`

export async function openDesk(o = {}) {
  const b = await browser()
  const theme = o.theme ?? 'light'
  const context = await b.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: o.dpr ?? 2.25, timezoneId: 'Europe/Lisbon', locale: 'en-US', colorScheme: theme === 'light' ? 'light' : 'dark' })
  const now = new Date(o.now ?? NOW)
  await context.clock.setFixedTime(now)
  await context.addInitScript(`try { localStorage.setItem('jatayu.theme', '${theme}') } catch {}`)
  await context.addInitScript(SHELL.replace('__THEME__', theme))
  const clock = now.toLocaleString('en-US', { timeZone: 'Europe/Lisbon', weekday: 'short', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }).replace(/, (?=\d+:)/, '  ')
  await context.route(`${BASE}/__desk`, (r) => r.fulfill({ contentType: 'text/html', body: HTML(o.clock ?? clock) }))
  const page = await context.newPage()
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto(`${BASE}/__desk`)
  await settle(page, 300)

  const frame = async (id, src, box, z) => {
    if (!(await page.$(`#${id}`))) {
      await page.evaluate(({ id, src, box, z }) => {
        const f = document.createElement('iframe')
        f.id = id
        f.src = src
        f.allowTransparency = 'true'
        Object.assign(f.style, { left: `${box.x}px`, top: `${box.y}px`, width: `${box.w}px`, height: `${box.h}px`, zIndex: z })
        document.body.append(f)
        return new Promise((r) => (f.onload = r))
      }, { id, src, box, z })
      await page.waitForTimeout(700)
    }
    return page.frame({ url: (u) => u.pathname === src })
  }

  const d = {
    page,
    errors,
    /** For `t.use('desk', d.surface)`: a whole desktop, with no window round it. */
    surface: { page, kind: 'desk', viewport: { width: W, height: H }, dpr: o.dpr ?? 2.25 },
    /** A window of some other app. kind: 'doc' (default) or 'chat', or none
     *  for bare html. Calling it again with the same id changes it. */
    async win(id, { title = '', x = 160, y = 80, w = 700, h = 600, kind = 'doc', html = '', z } = {}) {
      await page.evaluate((o) => {
        let el = document.getElementById(o.id)
        if (!el) {
          el = document.createElement('section')
          el.id = o.id
          el.className = 'w'
          el.innerHTML = '<header><i></i><i></i><i></i><b></b></header><div class="in"></div>'
          document.body.append(el)
        }
        Object.assign(el.style, { left: `${o.x}px`, top: `${o.y}px`, width: `${o.w}px`, height: `${o.h}px`, zIndex: o.z ?? '' })
        el.querySelector('header b').textContent = o.title
        el.querySelector('.in').innerHTML = o.kind ? `<div class="${o.kind}">${o.html}</div>` : o.html
      }, { id, title, x, y, w, h, kind, html, z })
    },
    async close(id) {
      await page.evaluate((id) => document.getElementById(id)?.remove(), id)
    },
    /** Put text in part of a window, with a caret after it. */
    async words(id, sel, text, caret = true) {
      await page.evaluate(({ id, sel, text, caret }) => {
        const el = document.querySelector(`#${id} ${sel}`)
        el.textContent = text
        el.classList.toggle('caret', caret)
      }, { id, sel, text, caret })
    },
    /** Select part of a window, as a mouse would; where it is comes back. */
    async select(id, sel) {
      return page.evaluate(({ id, sel }) => {
        const el = document.querySelector(`#${id} ${sel}`)
        const r = document.createRange()
        r.selectNodeContents(el)
        getSelection().removeAllRanges()
        getSelection().addRange(r)
        const b = r.getBoundingClientRect()
        return { x: b.x, y: b.y, w: b.width, h: b.height }
      }, { id, sel })
    },
    /** Jatayu's cards, top right of the screen. */
    async panel(cards, { x = W - 392, y = 40, w = 380 } = {}) {
      const f = await frame('panel', '/panel.html', { x, y, w, h: 10 }, 4000)
      await f.evaluate((cards) => {
        window.__desk.stack = cards
        window.__emit('jatayu://panel/state', cards)
      }, cards)
      await page.waitForTimeout(o.panelWait ?? 450)
      return f
    },
    /** Writing help over a selection. It waits at "Improving…" until `answer()`. */
    async writing({ text, x, y, app = 'Letter' }, answers = {}) {
      const f = await frame('writing', '/writing.html', { x: 0, y: 0, w: W, h: H }, 4500)
      await page.evaluate(() => (document.getElementById('writing').style.display = ''))
      d.seq = (d.seq ?? 0) + 1
      await f.evaluate(({ sel, answers }) => {
        window.__desk.answers = answers
        window.__desk.applied = null
        window.__emit('jatayu://writing/open', sel)
      }, { sel: { seq: d.seq, text, app, mode: 'overlay', x, y }, answers })
      await page.waitForTimeout(350)
      // The app's popup has the keyboard as it opens, so 1 to 4 can be pressed.
      await f.evaluate(() => { window.focus(); document.querySelector('.choice')?.focus() })
      return f
    },
    async answer() {
      const f = page.frame({ url: (u) => u.pathname === '/writing.html' })
      await f.evaluate(() => window.__desk.go?.())
      await page.waitForTimeout(250)
      return f.evaluate(() => window.__desk.applied)
    },
  }
  return d
}

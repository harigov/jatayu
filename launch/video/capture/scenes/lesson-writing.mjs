// What the lesson on writing help (lessons/writing.mjs) stages of its own.
//
// One Monday. Invoice 0142 is late, and Sam cannot find the words to say so:
// that is the message to Nadia, in a form on Osei Maps' website, on a plain
// desktop (capture/desk.mjs). The notes for the four o'clock call with Yuki
// are the empty page. Nadia's answer comes by mail, at a quarter past twelve.
//
// Writing help's popup is the real page (ui/writing.html). It hands its answer
// to the shell, which pastes it over what was selected: `paste` does both.

import { THREADS } from '../sam/mail.mjs'

// ── What is written, and what comes back ─────────────────────────────────

export const ROUGH = 'hey nadia, so sorry to bother you!! any news on invoice 0142? was due the 1st i think, i know your busy'
/** Improve this: clearer, the same length, the same voice. */
export const BETTER = 'Hey Nadia, sorry to bother you. Is there any news on invoice 0142? I think it was due on the 1st. I know you’re busy.'
export const ORDER = 'Make this firmer, and ask for a date:'
/** The date and the four maps are in the invoice Sam mailed on November 29. */
export const FIRM = 'Hi Nadia, invoice 0142 for the four maps was due on December 1, and it’s still open. Which day this week will you pay it?'

export const ONE_LINE = 'Write Yuki an update on the cover: what’s decided, what’s left.'
/** Everything in it is in Sam's mail, tasks and calendar (capture/sam/). */
export const UPDATE = `Hi Yuki,

Petra’s team picked cover B, the girl with the lantern, without the gold foil.

What’s left:
- Raise the title: today
- Leave 12 mm for the spine: today
- Export it for the printer: Wednesday
- Send it to Petra: Thursday at noon

The cover review is on Wednesday at 3.

Sam`

// ── The desktop ──────────────────────────────────────────────────────────

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')

/** The form on Osei Maps' website, with `text` in it, or what comes up once
 *  it is sent. */
export const form = (d, text = '', sent = false) =>
  d.win('form', {
    title: 'Browser', x: 60, y: 62, w: 690, h: 610, kind: '', z: 2,
    html: `<div style="padding:10px 14px;border-bottom:1px solid rgba(40,34,24,.08)"><div style="background:#f3f1ed;border-radius:9px;padding:5px 14px;font-size:13px;color:#6d675f">oseimaps.example.com/contact</div></div>
      <div style="padding:20px 30px 0"><h1 style="font-size:23px;letter-spacing:-.02em;font-weight:640;line-height:1.2">Write to Osei Maps</h1>
      ${sent
        ? '<p style="font-size:21px;font-weight:600;margin-top:34px">Thank you, Sam.</p><p style="font-size:17px;margin-top:8px">Your message is on its way to Nadia, who answers by mail.</p>'
        : `<p style="font-size:14.5px;font-weight:560;color:#6d675f;margin-top:22px">Your message</p>
           <div class="box" style="margin-top:4px;border:1.5px solid rgba(40,34,24,.2);border-radius:11px;white-space:pre-wrap;font-size:17px;line-height:1.5;padding:10px 16px;height:298px">${esc(text)}</div>
           <div class="send" style="margin-top:14px;display:inline-block;background:#3c4a3e;color:#fff;border-radius:9px;padding:8px 20px;font-size:14.5px;font-weight:560">Send</div>`}</div>`,
  })

/** The notes for the call, behind the form, with `text` on the page. */
export const notes = (d, text = '', z = 1) =>
  d.win('notes', {
    title: 'Notes', x: 520, y: 92, w: 700, h: 640, kind: '', z,
    html: `<div class="doc" style="padding:30px 42px"><h1>For Yuki, before the call</h1><p class="page" style="white-space:pre-wrap;font-size:16.5px;line-height:1.55">${esc(text)}</p></div>`,
  })

/** Where words are on a page, `sel` holding them in one piece of text; all of
 *  that text without `words`. `from` and `to` are where a mouse would start
 *  and stop to select them. */
export const find = (page, sel, words) =>
  page.evaluate(({ sel, words }) => {
    const walk = document.createTreeWalker(document.querySelector(sel), NodeFilter.SHOW_TEXT)
    let text = walk.nextNode()
    while (words && text && !text.data.includes(words)) text = walk.nextNode()
    if (!text) throw new Error(`"${words}" is not in ${sel}`)
    const r = document.createRange()
    const box = (a, b) => {
      r.setStart(text, a)
      r.setEnd(text, b)
      const q = r.getBoundingClientRect()
      return { x: q.x, y: q.y, w: q.width, h: q.height }
    }
    const from = words ? text.data.indexOf(words) : 0
    const to = words ? from + words.length : text.length
    const a = box(from, from + 1)
    const b = box(to - 1, to)
    return { ...box(from, to), from: { x: a.x + 0.5, y: a.y + a.h * 0.5, w: 2, h: 2 }, to: { x: b.x + b.w + (to < text.length ? -1 : 4), y: b.y + b.h * 0.6, w: 2, h: 2 } }
  }, { sel, words })

/** Select a part of a window with the mouse, on film. */
export async function select(t, page, sel, o = {}) {
  // No caret beside a selection.
  await page.evaluate(() => document.querySelectorAll('.caret').forEach((e) => e.classList.remove('caret')))
  const r = await find(page, sel, o.words)
  await t.drag(r.from, r.to, { frames: 16, settle: 120, ...o })
  return r
}

/** Press the shortcut over what is selected: the popup comes up beside the
 *  pointer, with the keyboard in it. */
export async function help(t, d, text, r, answers, o = {}) {
  await t.press('Space', {
    keys: ['Ctrl', 'Alt', 'Space'], label: 'Writing help', settle: 200, ...o,
    do: () => d.writing({ text, x: r.to.x, y: r.to.y }, answers),
  })
}

/** Jatayu works on it for `s` seconds: the popup's ring goes round. */
export const busy = (t, d, s) =>
  t.frames(Math.round(s * 15), (i) =>
    d.page.frame({ url: (u) => u.pathname === '/writing.html' }).evaluate((ms) => {
      for (const a of document.getAnimations()) {
        if (a.effect.getTiming().iterations !== Infinity) continue
        a.pause()
        a.currentTime = ms
      }
    }, (i * 1000) / 15), { fps: 15, each: 10 })

/** The answer comes, and is pasted over what was selected. */
export const paste = (t, d, id, sel, text, o = {}) =>
  t.change(async () => {
    const got = await d.answer()
    if (got !== text) throw new Error(`writing help handed back ${JSON.stringify(got)}`)
    await d.words(id, sel, text)
  }, { settle: 150, ...o })

/** Type into a window, letter by letter, `rest` staying after the cursor. */
export async function type(t, d, id, sel, text, o = {}) {
  const every = o.every ?? 2
  await t.frames(Math.ceil(text.length / every), async (i) => {
    await d.page.evaluate(({ id, sel, text, rest }) => {
      const el = document.querySelector(`#${id} ${sel}`)
      el.classList.toggle('caret', !rest)
      el.textContent = text + rest
    }, { id, sel, text: text.slice(0, (i + 1) * every), rest: o.rest ? `\n${o.rest}` : '' })
  }, { fps: (o.cps ?? 26) / every, on: o.on, sound: 'type', each: 15 })
  await t.show({ fade: 3 })
}

// ── The app ──────────────────────────────────────────────────────────────

const NADIA = 'So sorry, it was sitting with our accountant. You’ll have the money on Friday.\n\nAlso, we’d love two more maps for the spring. Could we talk this week?\n\nNadia'
/** What Sam types after Ctrl+G, and the reply it becomes. Wednesday at 1 and
 *  Friday at 11 are free in capture/sam/calendar.mjs; Jatayu names the day and
 *  the date with each time, and leaves a blank line between paragraphs (the
 *  prompt and `text_to_html` behind draft_with_ai). */
export const GIST = 'thanks, yes to two more maps, offer two times'
export const TIMES = 'Wednesday, Dec 9 at 1 PM or Friday, Dec 11 at 11 AM'
export const REPLY = ['Hi Nadia,', `Got it, Friday works. I’d love to draw two more maps for the spring. Could we talk on ${TIMES}?`, 'Sam']
export const FLAT = 'Got it, Friday works.'
export const WARM = 'Friday is perfect, thank you.'
/** What Sam types under How you write. */
export const HOW = 'First names, and short. I don’t say sorry for asking.'
const LEARNED = [
  'Saying yes: in the first sentence, then the one detail that matters.',
  'Turning something down: once, plainly, with one reason.',
  'Finding a time: offers two, and asks which suits.',
  'Long replies get cut in half before they’re sent.',
].join('\n')

export const OPEN = {
  section: 'mail',
  now: '2026-12-07T12:40:00Z',
  sam: {
    mail: {
      // The rest of the mail came when it came: hours before twenty past eight.
      threads: THREADS.map((t) => ({ ...t, messages: t.messages.map(([who, h, ...more]) => [who, h + 13 / 3, ...more]) })).map((t) => t.id === 'th-invoice'
        ? { ...t, box: 'inbox', category: 'priority', follow: 'reply', unread: true, messages: [t.messages[0], ['nadia', 0.4, NADIA]] }
        : t),
    },
  },
  append: {
    'mock-mail.ts': `mockWriting = { instructions: '', useCalendar: true, learn: true, sendChecks: [] };`,
    'mock-mailwrite.ts': `learning = { notes: ${JSON.stringify(LEARNED)}, learnedAt: '2026-12-06T19:10:00Z', repliesRead: 46, edited: false };`,
  },
  answers: {
    needs_reply: `async () => ({ needed: false })`,
    // Nothing waits in Activity: a count there is another lesson's.
    list_notices: `async () => []`,
    draft_with_ai: `async () => {
      await new Promise((r) => setTimeout(r, 300))
      const p = ${JSON.stringify(REPLY)}
      return { bodyText: p.join('\\n\\n'), bodyHtml: p.map((x) => '<p>' + x + '</p>').join('<p></p>') }
    }`,
    improve_writing: `async (a) => {
      await new Promise((r) => setTimeout(r, 300))
      if (a.mode !== 'friendlier' || a.text.trim() !== ${JSON.stringify(FLAT)}) throw new Error('not what was selected: ' + a.text)
      return { bodyText: ${JSON.stringify(WARM)}, bodyHtml: ${JSON.stringify(`<p>${WARM}</p>`)} }
    }`,
  },
}

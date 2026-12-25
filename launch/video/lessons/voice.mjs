// Voice: say a message in place of typing it, move the call it was about by
// asking, and have the reading done while the hands are full.

import { openDesk } from '../capture/desk.mjs'
import { COVER } from '../capture/scenes/lesson-meetings.mjs'
import { ASK, CANCEL, CANCEL_ASKS, CANCELLED, CLEAN, DAY, FIVE, LATE, MOVE, MOVED, MOVE_ASKS, ON_FOUR, OPEN, RAMBLE, THANKS, THANKS_SAID, TOLD, chat, talkCard, turns, typingCard } from '../capture/scenes/lesson-voice.mjs'

const { you, jatayu } = turns
const at = (hms) => new Date(`2026-12-07T${hms}Z`)
const button = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o })
const inCard = (t) => t.page.frameLocator('#panel')

/** The chat and the card beside it, both whole, with room under them for a key
 *  or a line of words. */
const BOTH = { x: 520, y: 34, w: 760, h: 475 }
/** The same, for a card with two exchanges and a question in it. */
const TALL = { x: 400, y: 34, w: 880, h: 550 }
/** The same card with room under it for what Sam is saying. */
const ROOMY = { x: 260, y: 34, w: 1020, h: 637 }
/** The cover Sam is at work on, clear of both; small, it is clear of ROOMY. */
const cover = (t, small) => t.desk.win('cover', { title: small ? 'cover-b.png' : 'cover-b-girl-with-lantern.png', x: 16, y: 48, ...(small ? { w: 238, h: 314 } : { w: 380, h: 492 }), kind: '', html: COVER })
const LOOKING = ['list_events', 'Looking through your calendar…', 'calendar']
const UPDATING = ['update_event', 'Updating your calendar…', 'calendar']

/** A new picture, seen from where it is wanted from its first frame. */
const cut = async (t, target, { on = 0, pad = 1, max = 2 } = {}) => {
  await t.show({ on })
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad, max, on, dur: 1 })
}
const clock = async (t, time, said) => {
  await t.desk.page.context().clock.setFixedTime(at(time))
  await t.desk.page.evaluate((s) => (document.querySelector('.bar').textContent = s), `Mon, Dec 7  ${said}`)
}
const talk = (t, messages) => t.desk.win('chat', { title: 'Yuki Tanaka', x: 552, y: 48, w: 308, h: 372, kind: 'chat', html: chat(messages) })
/** The card as it is now, without the wait that a first one needs. */
const put = (t, c) => t.page.frame({ url: (u) => u.pathname === '/panel.html' }).evaluate((c) => {
  window.__desk.stack = [c]
  window.__emit('jatayu://panel/state', [c])
}, c)
/** Somebody talking: the card's level moves, and what is heard goes to `step`. */
const speak = (t, id, n, step, o) => t.frames(n, async (i) => {
  await step?.(i)
  await t.page.frame({ url: (u) => u.pathname === '/panel.html' }).evaluate(([id, level]) => window.__emit('jatayu://panel/level', { id, level }), [id, 0.25 + 0.55 * Math.abs(Math.sin(i * 1.3)) * Math.abs(Math.cos(i * 0.45))])
}, { fps: 8, ...o })
/** What Sam says out loud to Jatayu, written under the window for as long as
 *  it is being said: the card has the words only when they are all said. */
const saying = (t, words, o) => t.words(`“${words.replace(/\.$/, '')}”`, o)
const upTo = (text, k) => {
  const w = text.split(' ')
  return w.slice(0, Math.max(1, Math.ceil(w.length * k))).join(' ')
}
/** The first `n` words of the ramble. */
const rambled = (n) => RAMBLE.split(' ').slice(0, n).join(' ')
const settings = async (t, tab, part, section) => {
  await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings?.())
  await t.eval(async (a) => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings(...a), [tab, part, section ?? null])
  await t.page.mouse.move(640, 24)
  await t.settle(section ? 2400 : 900)
}
/** Scroll a thing to the middle of the page, or as near as it goes. */
const middle = async (t, what) => {
  await what.evaluate((el) => el.scrollIntoView({ block: 'center' }))
  await t.settle(400)
  return what.boundingBox()
}
const toggle = (t, name) => t.page.getByRole('switch', { name })
/** Where the words themselves are: the line they are on may be far wider. */
const wordsAt = async (what, words) => {
  // Measured from its own box, which Playwright gives in the page's
  // coordinates for what is inside the card's frame too.
  const at = await what.boundingBox()
  const r = await what.evaluate((el, words) => {
    const range = document.createRange()
    range.selectNodeContents(el)
    const text = [...el.childNodes].find((n) => n.nodeType === 3 && words && n.data.includes(words))
    if (text) {
      range.setStart(text, text.data.indexOf(words))
      range.setEnd(text, text.data.indexOf(words) + words.length)
    }
    const a = el.getBoundingClientRect()
    const b = range.getBoundingClientRect()
    return { x: b.x - a.x, y: b.y - a.y, w: b.width, h: b.height }
  }, words ?? null)
  return { ...r, x: at.x + r.x, y: at.y + r.y }
}
/** The brief's card on Home, from its left edge to a gap between its figures,
 *  and up to a gap in the card above it. */
const briefAt = async (t) => {
  const b = await t.page.locator('section.card', { has: t.page.locator('.brief-actions') }).first().boundingBox()
  return { x: b.x - 8, y: b.y - 166, w: 853, h: 533 }
}
/** The story, from the edge of its own part of the window, and the bar over
 *  it. */
const storyAt = async (t) => {
  const { x } = await t.page.locator('article.story').first().boundingBox()
  return { x, y: 0, w: 1280 - x, h: (1280 - x) / 1.6 }
}
/** The settings from a row down, as wide as they are, so nothing is cut. */
const under = async (t, text) => {
  const b = await t.page.getByText(text, { exact: true }).last().boundingBox()
  const h = Math.min(569, 800 - (b.y - 16))
  return { x: 805 - h * 0.8, y: b.y - 16, w: h * 1.6, h }
}
/** The card opened out, before it is looked at. */
const expand = async (t) => {
  await inCard(t).getByRole('button', { name: 'Expand' }).click()
  await t.page.mouse.move(640, 700)
  await t.settle(500)
}

export default {
  id: 'voice',
  title: 'Voice',
  promise: 'Say it. Don’t type it.',
  about: 'Type by talking in any app, ask Jatayu for things out loud, and have the long reads read to you.',
  app: 'assistant',
  symbol: 'mic',
  help: ['voice'],
  read: { 'Ctrl+Alt+M': 'Control Alt M', 'Ctrl+Alt+A': 'Control Alt A' },
  open: OPEN,

  stage: async (t) => {
    t.desk = await openDesk({ now: '2026-12-07T14:50:00Z' })
    // A computer with other work on it can be a minute over a picture.
    for (const p of [t.page, t.desk.page]) p.setDefaultTimeout(90000)
    await t.eval(async () => {
      // The afternoon goes by in minutes here: not a reason to lock.
      const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
      app.status = { ...app.status, autoLockSeconds: 0 }
      // The speech models on this computer, under names of nobody's.
      const names = ['Harbor 3', 'Harbor 3 Large', 'Tern 2', 'Tern 2 Small']
      const list = (await window.__jl.mod('/src/lib/meetings/meetings-format.ts')).LOCAL_RECOGNISERS
      list.forEach((m, i) => (m.name = names[i] ?? m.name))
    })
  },

  beats: [
    {
      id: 'say',
      chapter: 'Talk instead of typing',
      say: 'Some messages take longer to type than to say. So say them. In any app, click where you’d type, press Ctrl+Alt+M, and talk.',
      film: async (t) => {
        const d = t.desk
        await t.use('desk', d.surface)
        await cover(t)
        await talk(t, [ON_FOUR])
        await d.words('chat', '.box', '')
        await cut(t, { x: 10, y: 40, w: 856, h: 535 })
        const slow = 'Hi Yuki, teh'
        await t.frames(slow.length, (i) => d.words('chat', '.box', slow.slice(0, i + 1)), { on: 'messages', fps: 7, sound: 'type' })
        await t.change(async () => { await d.words('chat', '.box', '', false) }, { on: 'So' })
        await t.look(BOTH, { on: 'any', pad: 1, dur: 22 })
        await t.click('#chat .box', { on: 'click', at: { x: 0.5, y: 0.6 }, then: async () => { await d.words('chat', '.box', '') } })
        await t.press('', { do: async () => { await d.panel([typingCard('listening')]) }, keys: ['Ctrl', 'Alt', 'M'], label: 'Type by voice', on: 'press' })
        t.hide({ on: 'talk' })
        // Typed as it is said, which is how it comes on Windows and a Mac.
        await speak(t, 'voice-typing', 7, (i) => i > 1 && d.words('chat', '.box', rambled(i - 1)), { on: 'talk', fps: 7 })
      },
    },
    {
      id: 'tidy',
      say: 'On Windows or a Mac, Jatayu types while you talk, ums and all. So turn off Type while you speak in Settings.',
      film: async (t) => {
        const d = t.desk
        t.words('On a Mac: ⌃⌥M', { on: 'Mac', for: 2.2 })
        await speak(t, 'voice-typing', 16, (i) => d.words('chat', '.box', rambled(i + 6)), { on: 0.1, fps: 7 })
        await t.mark('#chat .box', { on: 'ums', for: 1.2, pad: 4 })
        await t.use('app')
        await settings(t, 'keys', 'typing')
        await cut(t, { x: 350, y: 231, w: 910, h: 569 }, { on: 'So' })
        await t.click(toggle(t, 'Type while you speak'), { on: 'Type' })
        t.words('Settings → Keyboard & voice → Voice typing', { on: 'speak', for: 1.6 })
      },
    },
    {
      id: 'ramble',
      say: 'Now ramble. Repeat yourself. Change your mind halfway. Stop talking, and it types what you meant.',
      film: async (t) => {
        const d = t.desk
        await t.use('desk')
        await talk(t, [ON_FOUR])
        await d.words('chat', '.box', '')
        await d.panel([])
        await d.panel([typingCard('listening')])
        await expand(t)
        await cut(t, BOTH, { on: 0 })
        await speak(t, 'voice-typing', 26, (i) => put(t, typingCard('listening', upTo(RAMBLE, (i + 1) / 25))), { on: 0.3, fps: 7 })
        await t.change(async () => { await d.panel([typingCard('writing', RAMBLE)]) }, { on: 'stop' })
        await t.change(async () => { await d.words('chat', '.box', CLEAN); await d.panel([typingCard('typed')]) }, { on: 'types' })
        await t.mark('#chat .box', { on: 'meant', for: 1.4, pad: 4 })
        t.hold(0.6)
      },
    },
    {
      id: 'names',
      say: 'It knows who you’re meeting today. Add other names in Settings, under Words to spell right. If others are talking, record your voice once, and turn on Only listen to my voice.',
      film: async (t) => {
        await t.mark(await wordsAt(t.page.locator('#chat .box'), 'Yuki'), { on: 'who', for: 1.5, pad: 4 })
        await t.use('app')
        await settings(t, 'models', 'speech', 'Words to spell right')
        const box = t.page.getByRole('textbox', { name: 'Names and words' })
        await box.focus()
        await t.page.keyboard.press('Control+End')
        await t.page.keyboard.press('Enter')
        t.hide({ on: 'Add' })
        await cut(t, await under(t, 'Language'), { on: 'Add' })
        t.words('Settings → Models → Speech', { on: 'names', for: 1.9 })
        await t.type('azulejo', { on: 'under', cps: 10 })
        // Leaving the box is what saves it.
        await t.change(async () => { await box.blur() }, { on: 'right>' })
        await settings(t, 'keys', 'microphone')
        await cut(t, { x: 350, y: 60, w: 910, h: 569 }, { on: 'If' })
        await t.click(button(t, 'Record my voice (20s)'), { on: 'record', at: { x: 0.93, y: 0.72 } })
        await t.change(async () => { await t.eval(() => window.__jlVoice.recorded?.()) }, { on: 'once>' })
        await t.click(toggle(t, 'Only listen to my voice'), { on: 'Only' })
        t.hide({ on: 'end' })
      },
    },
    {
      id: 'ask',
      chapter: 'Ask out loud',
      say: 'Jatayu can answer, too. Turn on Talk to Jatayu from anywhere, press Ctrl+Alt+A, and ask what’s left today.',
      film: async (t) => {
        await settings(t, 'keys', 'talk')
        await cut(t, { x: 350, y: 60, w: 910, h: 569 })
        await t.click(toggle(t, 'Talk to Jatayu from anywhere'), { on: 'Talk' })
        t.hide({ on: 'from' })
        await t.use('desk')
        const d = t.desk
        await clock(t, '14:56:00', '2:56 PM')
        await cover(t, true)
        await talk(t, [ON_FOUR, ['me', CLEAN], FIVE])
        await d.words('chat', '.box', '', false)
        await d.panel([])
        t.hide({ on: 'anywhere' })
        // The whole desktop: this works over any of it.
        await cut(t, null, { on: 'anywhere' })
        await t.look(BOTH, { on: 'press', pad: 1, dur: 24 })
        await t.press('', { do: async () => { await d.panel([talkCard('listening')]) }, keys: ['Ctrl', 'Alt', 'A'], label: 'Talk to Jatayu', on: 'press' })
        saying(t, ASK, { on: 'what’s', for: 1 })
        await speak(t, 'talk', 10, (i) => i === 0 && put(t, talkCard('hearing')), { on: 'ask' })
        await t.change(async () => { await d.panel([talkCard('thinking', { turns: [you(ASK)], tool: LOOKING })]) }, { on: 'today>' })
        t.hold(0.3)
      },
    },
    {
      id: 'move',
      quotes: 'sam',
      say: 'Heard enough? Talk over it. “Move my four o’clock to five, and tell me who that affects.” Yuki would hear about it, so nothing moves until you click Allow.',
      film: async (t) => {
        const d = t.desk
        const day = [you(ASK), jatayu(DAY)]
        // It is still talking when Sam begins, and stops there.
        await t.stream(DAY, (s) => put(t, talkCard('speaking', { turns: [you(ASK), jatayu(s, true)] })), { on: 0, fps: 7.5 })
        saying(t, MOVE, { on: 'Move', for: 3.5 })
        await speak(t, 'talk', 26, (i) => i === 0 && put(t, talkCard('hearing', { turns: day })), { on: 'Move' })
        await t.look(TALL, { on: 'affects>', pad: 1, dur: 18 })
        await t.change(async () => { await d.panel([talkCard('thinking', { turns: [...day, you(MOVE)], tool: LOOKING })]) }, { on: 'affects>' })
        await t.change(async () => { await d.panel([talkCard('click', { turns: [...day, you(MOVE)], quote: MOVE_ASKS, outward: true })]) }, { on: 'would' })
        await t.mark(inCard(t).getByText('Its guests are told'), { on: 'hear', for: 1.9, pad: 5 })
        await t.click(inCard(t).getByRole('button', { name: 'Allow', exact: true }), { on: 'click', at: { x: 0.86, y: 0.72 }, then: async () => { await d.panel([talkCard('typing', { turns: [...day, you(MOVE)], tool: UPDATING })]) } })
        t.hide({ on: 'end' })
        await t.stream(MOVED, (s) => put(t, talkCard('speaking', { turns: [...day, you(MOVE), jatayu(s, true)] })), { fps: 11, words: 2 })
        await t.look(ROOMY, { pad: 1, dur: 18 })
      },
    },
    {
      id: 'yes',
      quotes: 'sam',
      say: '“And cancel tonight’s run.” That one’s only yours, so your voice is enough. It asks, you say yes, and it’s done. “That’s all” ends it.',
      film: async (t) => {
        const d = t.desk
        const moved = [you(MOVE), jatayu(MOVED)]
        const all = [...moved, you(CANCEL), jatayu(CANCELLED)]
        saying(t, CANCEL, { on: 'And', for: 1.6 })
        await speak(t, 'talk', 13, (i) => i === 0 && put(t, talkCard('hearing', { turns: [you(ASK), jatayu(DAY), ...moved] })), { on: 0.1 })
        await t.change(async () => { await d.panel([talkCard('thinking', { turns: [...moved, you(CANCEL)], tool: LOOKING })]) }, { on: 'That' })
        await t.look(TALL, { on: 'one’s', pad: 1, dur: 24 })
        await t.change(async () => { await d.panel([talkCard('asking', { turns: [...moved, you(CANCEL)], quote: CANCEL_ASKS })]) }, { on: 'enough>' })
        await t.mark(await wordsAt(inCard(t).getByText('Say yes or no')), { on: 'asks', for: 1.1, pad: 2 })
        saying(t, 'Yes.', { on: 'yes', for: 0.8 })
        await t.change(async () => { await d.panel([talkCard('typing', { turns: [...moved, you(CANCEL)], tool: ['delete_event', 'Updating your calendar…', 'calendar'] })]) }, { on: 'yes>' })
        await t.change(async () => { await d.panel([talkCard('speaking', { turns: [...all.slice(0, 3), { ...all[3], pending: true }] })]) }, { on: 'done' })
        saying(t, 'That’s all.', { on: 'That’s', for: 0.9 })
        await speak(t, 'talk', 7, (i) => i === 0 && put(t, talkCard('hearing', { turns: all })), { on: 'That’s' })
        await t.change(async () => { await d.panel([talkCard('ended', { turns: all })]) }, { on: 'ends' })
        t.hold(0.6)
      },
    },
    {
      id: 'name',
      chapter: 'Say its name',
      quotes: 'sam',
      say: 'Brush in your hand? Turn on Call by name, and say, “Jatayu, type I’ll be ten minutes late.” It goes in at your cursor, and waits for you to press Enter.',
      film: async (t) => {
        const d = t.desk
        await t.use('app')
        await settings(t, 'keys', 'talk')
        const s = toggle(t, 'Answer when you say “Jatayu”')
        // The page goes on a little below its last line here: the switch is
        // well above the words under the window, and so is what it opens.
        const room = await t.page.addStyleTag({ content: 'main.pane.scroll { padding-bottom: 320px !important }' })
        await middle(t, s)
        await cut(t, await under(t, 'Carry on the last chat'))
        t.words('Needs a speech model on this computer', { on: 'hand>', for: 2 })
        await t.click(s, { on: 'Turn' })
        t.hide({ on: 'and' })
        await room.evaluate((el) => el.remove())
        await t.use('desk')
        await clock(t, '16:52:00', '4:52 PM')
        const said = [ON_FOUR, ['me', CLEAN], FIVE]
        await talk(t, said)
        await d.words('chat', '.box', '')
        await d.panel([])
        t.hide({ on: 'say' })
        await cut(t, BOTH, { on: 'say' })
        // Nothing on screen hears it out: the card comes when it is all said.
        saying(t, `Jatayu, type ${LATE}`, { on: 'Jatayu', for: 3 })
        await t.change(async () => { await d.panel([talkCard('thinking', { woken: true, turns: [you(`type ${LATE}`)] })]) }, { on: 'late>' })
        await t.change(async () => { await d.words('chat', '.box', LATE); await d.panel([talkCard('typing', { woken: true, turns: [you(`type ${LATE}`)], tool: ['type_text', 'Typing it…', 'typing'] })]) }, { on: 'goes>' })
        await t.change(async () => { await d.panel([talkCard('listening', { woken: true, turns: [you(`type ${LATE}`)] })]) }, { on: 'and#2' })
        await t.mark('#chat .box', { on: 'waits', for: 1.1, pad: 4 })
        await t.press('Enter', { label: 'Send', on: 'Enter', do: async () => { await talk(t, [...said.slice(1), ['me', LATE]]); await d.words('chat', '.box', '') } })
        t.hold(0.55)
      },
    },
    {
      id: 'listen',
      chapter: 'Have it read to you',
      say: 'While the ink dries, have something read to you. Press Listen on your brief, or open a message or a story and press P. Skip a sentence, speed it up, or press the microphone to ask about it. It waits. Say “that’s all,” and it goes on.',
      film: async (t) => {
        await t.use('app')
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings?.())
        await t.eval(async () => (await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')).agent.startThread())
        // The app's own day is still at breakfast. The bar over the story says
        // what is next, and by now that is the call, at five.
        await t.eval(async () => {
          const { glance } = await window.__jl.mod('/src/lib/shell/glance.svelte.ts')
          const read = glance.refresh.bind(glance)
          glance.refresh = async () => {
            await read()
            const next = glance.data?.nextEvent
            if (next) glance.data = { ...glance.data, nextEvent: { ...next, title: 'Call with Yuki', start: '2026-12-07T17:00:00.000Z', end: '2026-12-07T17:30:00.000Z' } }
          }
          await glance.refresh()
        })
        // Home, drawn: its cards take a while the first time.
        await button(t, 'Home').first().click()
        await t.settle(5000)
        // The bird over the chat holds still: a moving one takes a minute a
        // picture here.
        await t.page.emulateMedia({ reducedMotion: 'reduce' })
        await t.page.mouse.move(640, 24)
        await t.settle(300)
        t.hide({ on: 0 })
        await cut(t, null)
        await t.look(await briefAt(t), { on: 'read', pad: 1, dur: 26 })
        await t.mark(t.page.locator('.brief-actions').getByRole('button', { name: 'Listen' }), { on: 'Listen', for: 1.1, pad: 5 })
        await button(t, 'Feed').first().click()
        await t.settle(900)
        await t.page.getByText('Printing with fewer inks').first().click()
        await t.settle(1200)
        await t.page.mouse.move(640, 24)
        await cut(t, null, { on: 'or' })
        await t.look(await storyAt(t), { on: 'open', pad: 1, max: 2.25, dur: 24 })
        await t.press('p', { label: 'Listen', on: 'P', settle: 700 })
        await t.click(button(t, 'Forward a sentence'), { on: 'sentence', at: { x: 0.6, y: 0.75 } })
        await t.click(t.page.getByRole('button', { name: /^Speed/ }), { on: 'speed', at: { x: 0.8, y: 0.8 } })
        await t.click(button(t, 'Ask about this'), { on: 'microphone', settle: 500, at: { x: 0.62, y: 0.78 } })
        t.hide()
        await t.look(await storyAt(t), { on: 'ask', pad: 1, max: 2.25, dur: 20 })
        await t.change(async () => {
          await t.page.mouse.move(640, 24)
          await t.wait(2600)
          await t.eval(() => window.__jlVoice.hear())
          await t.page.getByText(TOLD).first().waitFor()
        }, { on: 'about' })
        await t.mark(t.page.locator('.player .hint'), { on: 'waits', for: 1, pad: 6 })
        // It stays paused until somebody ends the talk
        // (`resumeAfterVoice`, ui/src/lib/player/player.svelte.ts).
        saying(t, 'That’s all.', { on: 'that’s', for: 0.9 })
        await t.change(async () => {
          await t.eval(() => window.__jlVoice.bye())
          await button(t, 'Pause').first().waitFor()
        }, { on: 'goes' })
        t.hold(0.5)
      },
    },
    {
      id: 'hears',
      chapter: 'What it hears',
      say: 'Jatayu hears nothing until you start it. Call by name does listen, on this computer only, and forgets whatever’s said without the name. Choose a speech model on this computer, and your voice never leaves it. Only the words go to your AI provider.',
      film: async (t) => {
        await t.page.emulateMedia({ reducedMotion: 'no-preference' })
        await t.eval(async () => {
          ;(await window.__jl.mod('/src/lib/player/listen.svelte.ts')).listening.stop()
          const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
          if (agent.open) await agent.toggle()
        })
        await t.use('desk')
        await clock(t, '17:40:00', '5:40 PM')
        await t.desk.close('chat')
        await t.desk.win('cover', { title: 'cover-b-girl-with-lantern.png', x: 370, y: 50, w: 540, h: 716, kind: '', html: COVER })
        await t.desk.panel([])
        await cut(t, null)
        await t.use('app')
        await settings(t, 'keys', 'talk')
        const s = toggle(t, 'Answer when you say “Jatayu”')
        await middle(t, s)
        t.hide({ on: 0 })
        await cut(t, await under(t, 'Shortcut'), { on: 'Call' })
        await t.mark(await wordsAt(t.page.getByText('Nothing said without the name')), { on: 'forgets', for: 2, pad: 5 })
        await settings(t, 'models', 'speech')
        await cut(t, { x: 350, y: 60, w: 910, h: 569 }, { on: 'Choose' })
        await t.mark([t.page.getByText('Where your speech is turned into text'), t.page.locator('select').first()], { on: 'speech', for: 2.4, pad: 10 })
        const d = t.desk
        await t.use('desk')
        await cover(t)
        await talk(t, [['me', LATE], ['yuki', 'Good call today. See you on Wednesday!']])
        await d.words('chat', '.box', '')
        await d.panel([typingCard('writing', THANKS_SAID)])
        await expand(t)
        await cut(t, BOTH, { on: 'Only#2' })
        await t.change(async () => { await d.words('chat', '.box', THANKS); await d.panel([typingCard('typed')]) }, { on: 'AI' })
        t.hold(0.9)
      },
    },
    {
      id: 'recap',
      say: 'So say your next message. Ask what’s left today. And let something long be read to you.',
      recap: [
        { text: 'Press Ctrl+Alt+M and say a message', on: 'say' },
        { text: 'Press Ctrl+Alt+A and ask about today', on: 'Ask' },
        { text: 'Open a long story and press P', on: 'let' },
      ],
    },
  ],
}

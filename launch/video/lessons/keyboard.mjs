// The phone's keyboard: one chat about a market stall, answered without
// typing, and what is left of it swept away with a thumb.
//
// Everything is on one phone. The keyboard is the real one, on the rig
// (capture/keyboard.mjs); Jatayu itself is put on the same phone by
// capture/scenes/lesson-keyboard.mjs. Each beat sets up its own beginning, so
// that one can be filmed without playing the others. `setup` leaves the keyboard
// turned off, though, and `switch` turns it on: film those two together, or
// `setup` last.

import { openKeyboard } from '../capture/keyboard.mjs'
import { APP, appOn, phone, ring, tapAway } from '../capture/scenes/lesson-keyboard.mjs'

const ASKED = { text: 'Morning! Is it a yes for stall 14? I need to know by tonight.' }
const YES = { me: true, text: 'Yes please, stall 14 for the 19th. I’ll borrow a table from Harold.' }
const POWER = { text: 'Great, it’s yours! Do you need power?' }
const GOOD = 'Yes please. I’ll need power for two lamps, thanks.'
const LAMPS = { me: true, text: GOOD }
const SIGN = { text: 'No problem. When can you come by on Thursday to sign?' }
const FREE = { me: true, text: 'I’m free on Thursday from noon until 8.' }

const LEFT = { text: 'Perfect. 3 PM at the office, then.' }

const SAID = 'yes please um stall 14 for the 20th no the 19th I’ll I’ll borrow a table from Harold'
const ROUGH = 'Yes pls il need powr 4 two lamps thx'

let k, p, a

/** The chat, as a beat finds it. */
const chat = async (messages, field = '') => {
  await a.down()
  await k.messages({ name: 'Marcus', note: '', day: 'Today 8:12', messages, field })
}
/** What is read: the last message, the words being written, the bar over the
 *  keys. The phone is 331 wide, and this is the closest it stays sharp. */
const CLOSE = { x: 384, y: 344, w: 512, h: 320 }
/** Harold's name in what was dictated. */
const HAROLD = { x: 620, y: 467, w: 45, h: 16 }
/** The upper part of the phone: a page of Jatayu's, or of the phone's own
 *  settings, from its name down. */
const UPPER = { x: 384, y: 78, w: 512, h: 320 }
/** Jatayu's three steps, done, with room for a line under them. */
const DONE = { x: 384, y: 170, w: 512, h: 320 }
/** The same page, with the phone's question over it. */
const ASKING = { x: 384, y: 203, w: 512, h: 320 }
/** The keys, down to the phone's lower edge. */
const LOWER = { x: 384, y: 456, w: 512, h: 320 }

const film = (fn) => async (t) => {
  if (!t.live) return
  await t.use('phone')
  await fn(t)
}

export default {
  id: 'keyboard',
  title: 'Your phone’s keyboard',
  promise: 'Say it, fix it, look it up.',
  about: 'Talk instead of typing in any app on your phone, fix what you typed, and put an answer from your calendar into a message.',
  app: 'assistant',
  symbol: 'smartphone',
  help: ['devices', 'voice'],
  open: { ...APP, section: 'todo' },

  stage: async (t) => {
    k = await openKeyboard({ name: 'Marcus', day: 'Today 8:12', hours: 12, messages: [ASKED] })
    p = k.with(t)
    await t.use('phone', k.surface)
    a = await appOn(k, t)
    // A second keyboard of the phone's own, which has no part in this.
    await phone('pm disable-user --user 0 com.google.android.tts')
    await a.own()
    await k.ready()
  },

  beats: [
    {
      id: 'setup',
      chapter: 'Turn it on once',
      say: 'Typing on a phone is slow. Jatayu’s keyboard lets you talk instead, in any app. In Jatayu on your phone, tap More, Settings, then Keyboard & voice. Tap Set up keyboard, allow the microphone, then Keyboard settings.',
      film: film(async (t) => {
        await chat([ASKED])
        const button = (n) => a.page.getByRole('button', { name: n, exact: true })
        await t.show({ on: 0 })
        await t.look(CLOSE, { on: 'keyboard', pad: 1, max: 2.6 })
        // Down to where Jatayu's bar will be, before it is there.
        await t.look(LOWER, { on: 'any', pad: 1, max: 2.6, dur: 24 })
        await a.section('todo')
        await button('Home').last().tap()
        await a.settle(1500)
        // To where the first figures of the brief are clear of the bar.
        await a.page.getByText('Show all 6').evaluate((el) => {
          let box = el.parentElement
          while (box.scrollHeight <= box.clientHeight + 1 || !/auto|scroll/.test(getComputedStyle(box).overflowY)) box = box.parentElement
          box.scrollTop = 66
        })
        await a.settle()
        await a.up()
        await t.show({ on: 'In#2', fade: 6 })
        // Each page is waited for: on a busy machine it is late.
        await a.tap(button('More'), { on: 'More', settle: 700, then: () => button('Edit bar').waitFor() })
        await a.tap(button('Settings'), { on: 'Settings', settle: 1000, then: () => a.page.getByPlaceholder('Search settings').waitFor() })
        await t.look(UPPER, { on: 'Settings>', pad: 1, max: 2.6, dur: 20 })
        await a.tap(a.page.getByText('Keyboard & voice', { exact: true }), { on: 'Keyboard#2', settle: 900, then: () => button('Set up keyboard').waitFor() })
        // The page grows shorter, and Remove comes up where the finger was.
        await tapAway(t, await a.rect(button('Set up keyboard')), async () => {
          await button('Set up keyboard').tap()
          await a.settle(900)
          // Off the button, which would stay dark as if still pressed.
          await a.page.mouse.move(2, 450)
          await a.settle(300)
          await a.up()
        }, { on: 'Set' })
        const mic = a.page.locator('li', { hasText: 'Can use the microphone' })
        await t.mark(await a.rect([mic.locator('svg'), mic.locator('b')]), { on: 'microphone', for: 1.2 })
        await t.click(await a.rect(button('Keyboard settings')), {
          on: 'Keyboard#4', settle: 60, then: async () => { await a.list(); await a.down() },
        })
      }),
    },
    {
      id: 'switch',
      say: 'Turn it on. Android warns about any new keyboard: tap OK twice. An iPhone needs Allow Full Access, too. Then, in any app, tap the globe to switch.',
      film: film(async (t) => {
        await a.down()
        await a.list()
        await a.settle(900)
        await t.look(UPPER, { on: 0, pad: 1, max: 2.6, dur: 1 })
        await p.tap('turn on', { on: 'on' })
        t.hide()
        await t.look(ASKING, { on: 'Android', pad: 1, max: 2.6, dur: 20 })
        await p.tap('OK', { on: 'OK' })
        await p.tap('OK', { on: 'twice>' })
        t.hide()
        await t.look(DONE, { on: 'An', pad: 1, max: 2.6, dur: 14 })
        await a.card()
        await a.up()
        await t.show({ on: 'An', fade: 8 })
        t.words('iPhone: open Keyboards, turn on Jatayu and Allow Full Access', { on: 'iPhone', for: 2.6 })
        await a.own()
        await chat([ASKED])
        await k.wait('switch')
        await t.show({ on: 'Then', fade: 8 })
        await t.look(LOWER, { on: 'Then', pad: 1, max: 2.6 })
        await t.click(await k.rect('switch'), { on: 'globe', settle: 60, then: async () => { await k.tap('switch'); await k.wait('mic') } })
      }),
    },
    {
      id: 'dictate',
      chapter: 'Talk, don’t type',
      say: 'Marcus wants an answer. Tap the microphone, and talk. Ums, repeats, a change of mind: leave them in. Tap again, and the clean version takes their place.',
      film: film(async (t) => {
        await chat([ASKED])
        await t.show({ on: 0 })
        await t.look(CLOSE, { on: 0, pad: 1, max: 2.6, dur: 20 })
        await p.tap('mic', { on: 'microphone' })
        t.hide()
        await p.hear(SAID, { on: 'talk', by: 2, pace: 4.5 })
        await p.tap('mic', { on: 'again' })
        t.hide()
        await p.answer(YES.text, { on: 'clean' })
      }),
    },
    {
      id: 'names',
      say: 'Jatayu can spell the names of the people you keep in touch with. Until you type again, the arrow takes it all back.',
      film: film(async (t) => {
        if (!(await k.views()).some((v) => v.desc === 'Undo')) {
          await chat([ASKED])
          await k.say({ words: SAID, clean: YES.text, by: 20 })
        }
        await t.show({ on: 0 })
        await t.look(CLOSE, { on: 0, pad: 1, max: 2.6, dur: 1 })
        await t.mark(HAROLD, { on: 'names', for: 1.4, pad: 4 })
        await t.mark(await k.rect('undo'), { on: 'arrow', for: 1.6 })
      }),
    },
    {
      id: 'rewrite',
      chapter: 'Fix what you typed',
      say: 'Can’t talk? Type it badly, and tap Rewrite. You see the better version first, then tap Replace. To fix one sentence, select it first.',
      film: film(async (t) => {
        await chat([ASKED, YES, POWER], ROUGH.slice(0, 20))
        await t.show({ on: 0 })
        await t.look(CLOSE, { on: 0, pad: 1, max: 2.6, dur: 20 })
        await p.type(ROUGH.slice(20), { on: 'Type', cps: 14 })
        await p.tap('rewrite', { on: 'Rewrite' })
        t.hide()
        await p.answer(GOOD, { on: 'better' })
        // Send comes up where Replace was.
        await tapAway(t, await k.rect('insert'), () => k.tap('insert'), { on: 'Replace' })
        await p.select('I’ll need power for two lamps, thanks.', { on: 'select' })
      }),
    },
    {
      id: 'ask',
      chapter: 'Let it look things up',
      say: 'Now Marcus asks when you’re free. Tap Ask, say “When am I free on Thursday?”, and tap the square.',
      film: film(async (t) => {
        await chat([ASKED, YES, POWER, LAMPS, SIGN])
        await t.show({ on: 0 })
        await t.look(CLOSE, { on: 0, pad: 1, max: 2.6 })
        await p.tap('ask', { on: 'Ask' })
        t.hide()
        await p.hear('when am I free on Thursday', { on: 'When#2', pace: 3 })
        await p.tap('mic', { on: 'square' })
      }),
    },
    {
      id: 'insert',
      say: 'Jatayu checks your calendar, mail and notes. Nothing goes in until you tap Insert. It can’t see the chat, so ask the whole question.',
      film: film(async (t) => {
        if (!(await k.views()).some((v) => v.text === 'Thinking…')) {
          await chat([ASKED, YES, POWER, LAMPS, SIGN])
          await k.tap('ask')
          await k.hear('when am I free on Thursday')
          await k.tap('mic')
          await t.show({ on: 0 })
          await t.look(CLOSE, { on: 0, pad: 1, max: 2.6, dur: 1 })
        }
        t.hide({ on: 0 })
        await p.answer(FREE.text, { on: 'notes>' })
        // Send comes up where Insert was.
        await tapAway(t, await k.rect('insert'), () => k.tap('insert'), { on: 'Insert' })
        await t.mark(await k.rect(SIGN.text), { on: 'can’t', for: 2 })
      }),
    },
    {
      id: 'private',
      chapter: 'What gets sent',
      say: 'What you type isn’t sent. Tap one of these, and your words and the text around them go to your computer, then to the AI model you chose. So keep the computer on, with your vault unlocked.',
      // Long enough to read the line that comes up at its end.
      pause: 1.3,
      film: film(async (t) => {
        await chat([ASKED, YES, POWER, LAMPS, SIGN, FREE, LEFT])
        await t.show({ on: 0 })
        await t.look(CLOSE, { on: 0, pad: 1, max: 2.6, dur: 1 })
        await p.type('Thx see you then', { on: 0.1, cps: 10 })
        await t.mark(await k.rect(['ask', 'rewrite', 'mic']), { on: 'one', for: 0.9 })
        await p.tap('rewrite', { on: 'words' })
        t.hide()
        t.words('Your phone → your computer → the AI model you chose', { on: 'words', for: 5.4 })
        await p.answer('Thanks. See you then.', { on: 'chose>' })
        t.words('Away from home, phone and computer need Tailscale', { on: 'unlocked', for: 2.4 })
        // Out of the way of what comes next.
        await k.tap('cancel')
      }),
    },
    {
      id: 'password',
      say: 'In password fields, the buttons are gone.',
      film: film(async (t) => {
        await k.signIn({ title: 'Riverside Market', email: 'sam@studio.weatherby.example.com', focus: 'password' })
        await t.show({ on: 0, fade: 8 })
        await t.look({ x: 360, y: 208, w: 560, h: 350 }, { on: 0, pad: 1, max: 2.6, dur: 12 })
        await ring(t, await k.rect('password'), { on: 'password', for: 1.1, pad: 3 })
        await ring(t, await k.rect('said'), { on: 'buttons', for: 1.6 })
      }),
    },
    {
      id: 'swipe',
      chapter: 'Swipes and calls',
      say: 'In Jatayu’s Tasks, swipe right for done, or left to change the date. In Mail, left archives, and all the way left is Trash.',
      film: film(async (t) => {
        await a.section('todo')
        await a.up()
        await t.show({ on: 0, fade: 8 })
        await t.look({ x: 384, y: 60, w: 512, h: 320 }, { on: 0, pad: 1, max: 2.6 })
        await a.swipe(a.page.getByText('Tell Marcus about stall 14'), [[150, 20], [150, 8]], { on: 'right' })
        // Let go of on Tomorrow, where the task then is.
        await a.swipe(a.page.getByText('Leave 12 mm for the spine'), [[-140, 10], [-140, 12]], { on: 'left' })
        await a.section('mail')
        await a.page.getByText('Can you confirm the market stall').first().waitFor()
        await a.settle(700)
        await a.up()
        await t.show({ on: 'In#2', fade: 8 })
        // Held at Archive, and then at Trash, while each is named.
        await a.swipe(a.page.getByText('Can you confirm the market stall'), [[-120, 14], [-120, 34], [-260, 16], [-260, 28], [-120, 12]], { on: 'left#2' })
      }),
    },
    {
      id: 'ring',
      // The call is on the screen long enough to be read.
      pause: 0.6,
      say: 'Waiting for a reply? Ask Jatayu to call you. It looks for eight hours, or up to a week if you ask. When the reply comes, your phone rings.',
      film: film(async (t) => {
        await a.section('mail')
        // Archived by the swipe, when that has been played.
        await a.archived('th-stall')
        await a.later(30)
        await a.waiting()
        await a.up()
        await t.show({ on: 0, fade: 8 })
        await t.look({ x: 384, y: 150, w: 512, h: 320 }, { on: 0, pad: 1, max: 2.6 })
        await t.mark(await a.rect(a.page.getByText('Call me when Nadia writes back')), { on: 'call', for: 1.6 })
        await t.mark(await a.rect(a.page.getByText(/Until December 11/)), { on: 'week', for: 1.7 })
        await t.look({ x: 384, y: 240, w: 512, h: 320 }, { on: 'comes>', pad: 1, max: 2.6, dur: 14 })
        await a.ring()
        await a.up()
        await t.show({ on: 'your' })
      }),
    },
    {
      id: 'recap',
      say: 'So turn on the keyboard. Say your next message. Before you go looking, tap Ask.',
      recap: [
        { text: 'Turn on the Jatayu keyboard', on: 'turn' },
        { text: 'Say your next message', on: 'Say' },
        { text: 'Tap Ask before you go looking', on: 'before' },
      ],
    },
  ],
}

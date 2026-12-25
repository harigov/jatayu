// Meeting notes: save a question for somebody, listen, and find the answer
// two days after the call.

import { openDesk } from '../capture/desk.mjs'
import { ANSWER, ASK, COVER, LATER, LEFT, LINE, OPEN, QUESTION, SCRAWL, SHORT, TITLE, beforeCard, callWindow, notesCard, recordingCard, turnTo } from '../capture/scenes/lesson-meetings.mjs'

const at = (hms, day = 9) => new Date(`2026-12-${String(day).padStart(2, '0')}T${hms}Z`)
const button = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o })
const inCard = (t) => t.page.frameLocator('#panel')

/** The desktop at another time, and the card as it is then. */
async function desk(t, time, card, said) {
  const d = t.desk
  await d.page.context().clock.setFixedTime(at(time))
  await d.page.evaluate((s) => (document.querySelector('.bar').textContent = s), `Wed, Dec 9  ${said}`)
  if (card) await d.panel([card].flat())
}
/** Pieces of the desktop, each with whole windows in it: what Sam is painting
 *  and the card beside it, its top and its foot, and the call and the card. */
const CARD = { x: 500, y: 36, w: 780, h: 487 }
const FOOT = { x: 500, y: 147, w: 780, h: 487 }
const CALL = { x: 576, y: 38, w: 704, h: 440 }
const cover = (d) => d.win('cover', { title: 'cover-b-girl-with-lantern.png', x: 512, y: 154, w: 350, h: 364, kind: '', html: COVER })
const call = (d, on = 'petra') => d.win('call', { title: 'Cover review', x: 584, y: 56, w: 290, h: 412, kind: '', html: callWindow(['petra', 'yuki'], on) })
/** A new picture, seen from where it is wanted from its first frame. */
const cut = async (t, target, { on = 0, pad = 1.12, max = 2 } = {}) => {
  await t.show({ on })
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad, max, on, dur: 1 })
}
const settings = (t, ...where) => t.eval(async (w) => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings(...w), where)
const clock = async (t, time) => {
  await t.page.context().clock.setFixedTime(at(time))
  await t.eval(async () => (await window.__jl.mod('/src/lib/shell/glance.svelte.ts')).glance.refresh())
}

export default {
  id: 'meetings',
  title: 'Meeting notes',
  promise: 'Listen. Jatayu writes it down.',
  about: 'Walk in prepared, listen instead of typing, and find what was said long after the call.',
  app: 'calendar',
  symbol: 'mic',
  help: ['meetings'],
  read: { '&': 'and' },
  open: OPEN,

  stage: async (t) => {
    t.desk = await openDesk({ now: '2026-12-07T16:12:00Z' })
    await t.eval(async () => {
      // The afternoon goes by in minutes here: not a reason to lock.
      const { app } = await window.__jl.mod('/src/lib/state.svelte.ts')
      app.status = { ...app.status, autoLockSeconds: 0 }
      // The speech model on this computer, under a name of nobody's.
      for (const m of (await window.__jl.mod('/src/lib/meetings/meetings-format.ts')).LOCAL_RECOGNISERS) if (m.id === 'parakeetV3') m.name = 'Harbor 3'
    })
    await settings(t, 'meetings')
    await t.page.getByText('Take meeting notes').waitFor()
    await t.settle(900)
  },

  beats: [
    {
      id: 'on',
      chapter: 'Go in prepared',
      say: 'It’s hard to listen and take notes at once. So listen, and let Jatayu take them. First, in Settings, choose a speech model and turn on Take meeting notes.',
      film: async (t) => {
        const d = t.desk
        await t.use('desk', d.surface)
        await d.win('call', { title: 'Call with Yuki', x: 50, y: 64, w: 720, h: 660, kind: '', html: callWindow(['yuki'], 'yuki') })
        await d.win('mine', { title: 'Untitled', x: 800, y: 120, w: 430, h: 440, html: SCRAWL })
        await t.show()
        const typed = 'wait, by when? ask agai'
        await t.frames(12, (i) => d.words('mine', '.now', typed.slice(0, (i + 1) * 2)), { on: 'at', fps: 10, sound: 'type' })
        await t.change(async () => {
          await d.close('mine')
          await d.win('call', { title: 'Call with Yuki', x: 210, y: 54, w: 860, h: 710, kind: '', html: callWindow(['yuki'], 'yuki') })
        }, { on: 'So' })
        await t.use('app')
        await t.show({ on: 'First' })
        await t.look({ x: 330, y: 202, w: 950, h: 594 }, { on: 'Settings', pad: 1, max: 1.6 })
        await t.mark([t.page.getByText('Speech model', { exact: true }), t.page.getByText('Also used for voice typing'), t.page.getByText('Harbor 3, on this computer')], { on: 'speech', for: 1.2, pad: 10 })
        await t.click(t.page.getByRole('switch', { name: /Take meeting notes/ }), { on: 'Take#3' })
        await t.click(button(t, 'Save'), { on: 'notes>#2' })
      },
    },
    {
      id: 'raise',
      say: 'A question for Petra? Make it a task, press More, and add Petra under Raise with.',
      film: async (t) => {
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings?.())
        await button(t, 'Tasks').first().click()
        await t.page.locator('.side-nav').getByRole('button', { name: /^Inbox/ }).first().click()
        await t.settle(900)
        t.hide({ on: 0 })
        await cut(t, { x: 328, y: 48, w: 952, h: 595 }, { pad: 1 })
        await t.click(t.page.getByText(QUESTION).first(), { on: 'Petra' })
        await t.look({ x: 752, y: 157, w: 528, h: 330 }, { on: 'Make', pad: 1, max: 2.45 })
        await t.click(button(t, 'More').last(), { on: 'press' })
        await t.reveal(t.page.locator('input[aria-label="Raise with"]'), { on: 'More>', to: 'center', frames: 16 })
        t.hide()
        const who = await t.page.locator('input[aria-label="Raise with"]').boundingBox()
        await t.look({ x: 752, y: who.y - 146, w: 528, h: 330 }, { on: 'add', pad: 1, max: 2.45, dur: 16 })
        await t.type('Petra', { target: 'input[aria-label="Raise with"]', on: 'Petra#2', cps: 14 })
        await t.page.mouse.move(700, 790)
        await t.change(async () => { await t.page.keyboard.press('Enter') }, { on: 'with' })
      },
    },
    {
      id: 'card',
      say: 'A minute before you meet, a card comes up: who’s coming, what you wanted to ask, and what’s still open between you.',
      film: async (t) => {
        const d = t.desk
        await t.use('desk')
        await d.close('call')
        await d.win('list', { title: 'Untitled', x: 40, y: 154, w: 420, h: 364, html: LEFT })
        await cover(d)
        await desk(t, '14:59:05', [], '2:59 PM')
        await cut(t, null)
        await t.change(async () => { await d.panel([beforeCard()]) }, { on: 'card' })
        const c = inCard(t)
        await t.look(CARD, { on: 'comes', pad: 1 })
        await t.mark([c.getByText('Who’s coming'), c.getByText('Printer at Oficina Mendes.')], { on: 'who’s', for: 1.2 })
        await t.look(FOOT, { on: 'what', pad: 1 })
        await t.mark([c.getByText('To raise'), c.getByText(QUESTION), c.getByText('with Petra', { exact: true })], { on: 'wanted', for: 1.4 })
        await t.mark([c.getByText('Worth covering'), c.getByText('You owe Petra')], { on: 'still', for: 1.9 })
      },
    },
    {
      id: 'start',
      chapter: 'Listen, don’t type',
      say: 'Press Join & start recording. No bot joins the call: Jatayu hears your microphone and your computer’s sound. The others can’t see that, so tell them.',
      film: async (t) => {
        const d = t.desk
        const began = at('15:00:02').getTime()
        await t.click(inCard(t).getByRole('button', { name: 'Join & start recording' }), {
          on: 'start',
          then: async () => {
            await d.close('cover')
            await call(d)
            await desk(t, '15:00:20', recordingCard(began), '3:00 PM')
          },
          away: { x: 540, y: 620 },
        })
        t.hide()
        await t.look(CALL, { on: 'recording', pad: 1 })
        await t.mark(inCard(t).locator('.meter').first(), { on: 'hears', pad: 9, for: 2.2 })
        await t.frames(20, async (i) => {
          const f = t.page.frame({ url: (u) => u.pathname === '/panel.html' })
          await f.evaluate((level) => window.__emit('jatayu://panel/level', { id: 'recording:rec-dec9', level }), 0.25 + 0.5 * Math.abs(Math.sin(i * 1.3)) * Math.abs(Math.cos(i * 0.45)))
        }, { on: 'hears', fps: 9 })
        // The one speaking has the blue line round them: Yuki, then Sam.
        await t.change(async () => { await call(d, 'yuki') }, { on: 'others' })
        await t.change(async () => { await call(d, 'sam') }, { on: 'tell' })
      },
    },
    {
      id: 'during',
      say: 'Use the pencil to write down one line word for word. Missed something? Press the stars, and ask. On a fast computer, the answer comes mid-call.',
      film: async (t) => {
        const c = inCard(t)
        const began = at('15:00:02').getTime()
        // No red line under a name while it is typed.
        await t.page.frame({ url: (u) => u.pathname === '/panel.html' }).evaluate(() => document.documentElement.setAttribute('spellcheck', 'false'))
        await call(t.desk)
        await desk(t, '15:03:10', recordingCard(began), '3:03 PM')
        await cut(t, CALL, { pad: 1 })
        await t.click(c.getByRole('button', { name: 'Note', exact: true }), { on: 'pencil' })
        t.hide()
        await t.type(LINE, { on: 'write', cps: 30, every: 2 })
        await t.change(async () => {
          await t.page.keyboard.press('Enter')
          await desk(t, '15:03:20', recordingCard(began, { notes: [[LINE, '3 min']] }), '3:03 PM')
        }, { on: 'word>#2' })
        await t.change(async () => {
          await call(t.desk, 'yuki')
          await desk(t, '15:07:20', null, '3:07 PM')
        }, { on: 'Missed' })
        await t.click(c.getByRole('button', { name: 'Ask', exact: true }), { on: 'Press' })
        t.hide()
        await t.type(ASK, { on: 'stars', cps: 36, every: 3 })
        await t.change(async () => {
          await t.page.keyboard.press('Enter')
          await t.desk.panel([recordingCard(began, { notes: [[LINE, '3 min']], asks: [[ASK, ANSWER]] })])
        }, { on: 'answer' })
      },
    },
    {
      id: 'stop',
      say: 'The square stops it. Forget, and it stops once the meeting’s over. To keep nothing, press the clock in the app bar, then Discard.',
      film: async (t) => {
        await call(t.desk, 'yuki')
        await desk(t, '15:27:40', recordingCard(at('15:00:02').getTime(), { notes: [[LINE, '3 min']], asks: [[ASK, ANSWER]] }), '3:27 PM')
        await t.show({ on: 0 })
        await t.point(inCard(t).getByRole('button', { name: 'Stop', exact: true }), { on: 'square' })
        await t.use('app')
        await clock(t, '15:27:40')
        await t.eval(() => window.__jlMeet.capture({ elapsedMs: 27 * 60000 + 38000 }))
        await t.eval(() => document.activeElement?.blur())
        await t.page.keyboard.press('Escape')
        await t.settle(900)
        await cut(t, { x: 0, y: 0, w: 740, h: 462 }, { on: 'To', pad: 1, max: 1.9 })
        await t.click(t.page.locator('button[aria-label^="Recording "]'), { on: 'clock' })
        await t.mark(button(t, 'Discard'), { on: 'Discard', for: 1.4 })
      },
    },
    {
      id: 'after',
      chapter: 'Read what you agreed',
      say: 'Once it stops, Jatayu writes it up: what was decided, and what you said you’d do. Press the check, and it’s a task.',
      film: async (t) => {
        await t.use('desk')
        await t.desk.close('call')
        await cover(t.desk)
        await desk(t, '15:31:30', [], '3:31 PM')
        t.hide({ on: 0 })
        await cut(t, CARD, { pad: 1 })
        await t.change(async () => { await t.desk.panel([notesCard()]) }, { on: 'Jatayu' })
        const c = inCard(t)
        await t.mark(c.getByText(/^Decided: the title/), { on: 'decided', for: 1 })
        await t.mark([c.getByText('Action items'), c.getByText('Today', { exact: true }), c.getByRole('button', { name: /^Add to your tasks: Send a picture/ })], { on: 'said', for: 1.2 })
        await t.click(c.getByRole('button', { name: /^Add to your tasks: Send Petra an address/ }), { on: 'check', then: async () => { await t.desk.panel([notesCard('accepted')]) } })
        t.hide({ on: 'task' })
      },
    },
    {
      id: 'note',
      say: 'To write this, the transcript went to your AI provider. The sound is deleted. Below, for you only, is how you spoke: pace, pauses, and your share of the talking.',
      film: async (t) => {
        await t.use('app')
        await t.eval(() => { window.__jlMeet.capture(null); window.__jlTask() })
        await clock(t, '15:33:00')
        await t.page.keyboard.press('Escape')
        await button(t, 'Notes').first().click()
        await t.settle(700)
        await t.page.getByText(TITLE).first().click()
        await t.settle(1200)
        t.hide({ on: 0 })
        await cut(t, { x: 330, y: 48, w: 950, h: 594 }, { pad: 1 })
        await t.look({ x: 390, y: 280, w: 690, h: 431 }, { on: 'transcript', pad: 1, max: 1.9 })
        await t.reveal(t.page.getByText('Your notes', { exact: true }).last(), { on: 'provider', to: 'center', frames: 36 })
        await t.reveal(t.page.locator('section.panel .head'), { on: 'deleted', to: 'center', frames: 26 })
        const b = await t.page.locator('section.panel .head').boundingBox()
        await t.look({ x: b.x - 10, y: b.y + 80 - 400, w: 640, h: 400 }, { on: 'Below', pad: 1 })
        const said = (name) => t.page.locator('section.spoke').getByText(name, { exact: true }).last()
        await t.mark([said('Pace'), said('146 wpm')], { on: 'pace', for: 0.8 })
        await t.mark([said('Pauses'), said('16%')], { on: 'pauses', for: 0.9 })
        await t.mark([said('Share'), said('41%')], { on: 'share', for: 1.6 })
      },
    },
    {
      id: 'who',
      say: 'When a voice has no name, open the transcript, and press Who is this? With Match voices to names on, Jatayu knows it next time.',
      film: async (t) => {
        await t.click(t.page.locator('section.panel .head'), { on: 'transcript' })
        const b = await t.page.locator('section.panel .chips').boundingBox()
        const w = 1214 - (b.x - 16)
        await t.look({ x: b.x - 16, y: 768 - w * 0.625, w, h: w * 0.625 }, { on: 'transcript>', pad: 1, max: 1.9, dur: 20 })
        await t.click(button(t, 'Who is this?'), { on: 'Who' })
        await t.click(t.page.locator('.who .option', { hasText: 'Yuki' }), { on: 'this>' })
        await settings(t, 'meetings', 'voices')
        await t.page.getByText('Match voices to names').first().waitFor()
        await t.settle(900)
        t.hide({ on: 'Match' })
        await cut(t, { x: 345, y: 172, w: 905, h: 340 }, { on: 'Match', pad: 1 })
        await t.mark([t.page.getByText('Match voices to names').first(), t.page.getByText('Voiceprints are biometric data'), t.page.getByRole('switch', { name: /Match voices/ })], { on: 'names', pad: 12, for: 1.2 })
        await t.mark([t.page.getByText('Yuki Tanaka').first(), t.page.getByText('1 sample')], { on: 'knows', for: 1.6 })
      },
    },
    {
      id: 'shape',
      chapter: 'Make the notes yours',
      say: 'Every note follows a template. Under each heading, a line says what to write. In Settings, make one for each kind of meeting. Then press Rewrite summary, and choose it.',
      pause: 1.9,
      film: async (t) => {
        const panels = '/src/lib/ui/panels.svelte.ts'
        await settings(t, 'templates')
        await t.page.getByText('Shop visits').first().waitFor()
        await t.settle(900)
        await button(t, 'Edit').nth(1).click()
        await t.settle(900)
        await cut(t, { x: 355, y: 190, w: 660, h: 412 }, { pad: 1, max: 1.95 })
        const box = await t.page.locator('textarea').first().boundingBox()
        const line = (n, w) => ({ x: box.x + 9, y: box.y + 9 + n * 19.4, w, h: 19 })
        await t.mark(line(0, 72), { on: 'heading', pad: 2, for: 1 })
        await t.mark(line(1, 476), { on: 'line', pad: 2, for: 1.8 })
        await t.eval(async (p) => (await window.__jl.mod(p)).panels.closeSettings?.(), panels)
        await t.settle(300)
        await settings(t, 'templates')
        await t.page.getByText('Shop visits').first().waitFor()
        await t.settle(700)
        await cut(t, { x: 355, y: 124, w: 905, h: 566 }, { on: 'In', pad: 1 })
        await t.mark(button(t, 'New template'), { on: 'make', for: 1.4 })
        await t.eval(async (p) => (await window.__jl.mod(p)).panels.closeSettings?.(), panels)
        await button(t, 'Notes').first().click()
        await t.settle(700)
        const head = t.page.locator('section.panel .head')
        if ((await head.getAttribute('aria-expanded')) !== 'true') await head.click()
        await t.page.locator('section.panel .toolbar').waitFor()
        await t.eval(() => {
          const b = document.querySelector('section.panel .head')
          let p = b
          while (p && !(p.scrollHeight > p.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(p).overflowY))) p = p.parentElement
          p.scrollTop += b.getBoundingClientRect().top - 165
        })
        await t.page.mouse.move(700, 790)
        await t.settle(700)
        // Under the toolbars, down to between two lines, with the choice of template open or not.
        await cut(t, { x: 384, y: 154, w: 870, h: 544 }, { on: 'Then', pad: 1 })
        await t.click(button(t, 'Rewrite summary…'), { on: 'Rewrite' })
        await t.change(async () => { await t.page.locator('.rewrite select').selectOption({ label: SHORT }) }, { on: 'and' })
        await t.click(button(t, 'Preview'), { then: async () => { await t.page.locator('.rewrite .preview').waitFor() } })
        t.hide()
        const p = await t.page.locator('.rewrite .preview').boundingBox()
        const w = p.width + 44
        await t.look({ x: p.x - 22, y: 723 - w * 0.625, w, h: w * 0.625 }, { pad: 1, max: 2, dur: 18 })
        await t.scroll('.rewrite .preview', 120, { frames: 18 })
        t.hold(0.7)
      },
    },
    {
      id: 'spell',
      say: 'If Jatayu gets a name wrong, add it to Words to spell right.',
      film: async (t) => {
        await settings(t, 'models', 'speech', 'Words to spell right')
        await t.page.getByText('Names and words').first().waitFor()
        await t.settle(2600)
        const s = await t.page.getByText('Words to spell right').first().boundingBox()
        await cut(t, { x: 360, y: 425, w: 600, h: 375 }, { pad: 1, max: 2.2 })
        t.words('Settings → Models → Speech', { on: 0, for: 6 })
        await t.page.getByRole('textbox', { name: 'Names and words' }).focus()
        await t.page.keyboard.press('Control+End')
        await t.page.keyboard.press('Enter')
        await t.type('Yuki Tanaka', { on: 'name', cps: 14 })
      },
    },
    {
      id: 'later',
      chapter: 'Find it later',
      say: 'By Friday, the details are gone. Press A and ask: what did Petra say about my copies? Jatayu finds the call, and answers.',
      pause: 1.4,
      film: async (t) => {
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings?.())
        await turnTo(t, at('10:05:00', 11))
        await button(t, 'Tasks').first().click()
        await t.page.locator('.side-nav').getByRole('button', { name: /^Today/ }).first().click()
        await t.page.mouse.move(700, 790)
        await t.settle(900)
        await t.eval(async () => (await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')).agent.startThread())
        // The side panel away, so there is room for the list beside a wide chat.
        await t.eval(async () => (await window.__jl.mod('/src/lib/shell/sidebar.svelte.ts')).sidebar.toggle('todo'))
        await t.settle(700)
        await cut(t, { x: 0, y: 48, w: 560, h: 350 }, { pad: 1, max: 2.4 })
        await t.mark(t.page.getByText('Send Petra an address').first(), { on: 'details', for: 1.3 })
        await t.look(null, { on: 'gone', dur: 22 })
        await t.press('a', { label: 'Ask Jatayu', on: 'A', settle: 900 })
        await t.look({ x: 520, y: 325, w: 760, h: 475 }, { on: 'ask', pad: 1 })
        await t.type(LATER, { on: 'what', cps: 34, every: 2 })
        await t.expectTurn({ title: 'My copies' })
        await t.change(async () => { await t.page.keyboard.press('Enter') }, { on: 'copies' })
        await t.look({ x: 520, y: 46, w: 760, h: 475 }, { on: 'copies>', pad: 1, dur: 20 })
        await t.turn([
          // What a step says beside it is the service's own (service_tools.rs, plain).
          { tool: 'list_meeting_notes', args: { attendee: 'Petra' }, summary: '2 results', took: 0.1 },
          { tool: 'get_transcript', args: { note_id: 'note-dec9' }, summary: '', took: 0.1 },
          'In Wednesday’s cover review, Petra said **you get twenty copies**. They’ll reach you in March, when the book is printed.\n\nThe address Petra needs is due today. It’s on your list.',
        ], { on: 'copies>', words: 4 })
        await t.mark(t.page.getByText('you get twenty copies').last(), { for: 1.6 })
      },
    },
    {
      id: 'recap',
      say: 'So save one question for your next call. Then put your notes away, and listen.',
      recap: [
        { text: 'Put a question in Tasks, and a name in Raise with', on: 'save' },
        { text: 'Record your next call', on: 'next' },
        { text: 'Press A, and ask what was agreed', on: 'away' },
      ],
    },
  ],
}

// Writing help: a message about a late invoice that keeps coming out wrong,
// put right where it was typed, and the answer that comes by mail.
//
// The form and the notes are plain windows on an invented desktop; the popup
// over them is Jatayu's own page. What is staged is in
// capture/scenes/lesson-writing.mjs.

import { openDesk } from '../capture/desk.mjs'
import * as W from '../capture/scenes/lesson-writing.mjs'

let d
/** The message being written, the popup under it, and room for a key cap. */
const FORM = { x: 60, y: 220, w: 690, h: 431 }
/** The page of the notes, down to the end of what is written on it. */
const PAGE = { x: 528, y: 132, w: 684, h: 428 }
/** Nadia's message, and the reply begun under it. */
const REPLY = { x: 718, y: 300, w: 562, h: 351 }
/** The reply, whole, down to Jatayu's button in the corner. */
const DRAFT = { x: 718, y: 434, w: 562, h: 351 }
/** Settings: its list of pages, and as much beside it as has whole words. */
const PAGES = { x: 0, y: 215, w: 868, h: 542.5 }
/** Settings → Mail writing, without the list: how you write, the calendar, Save. */
const HOW = { x: 344, y: 186, w: 912, h: 570 }
/** Its last tab, from the tabs down to Save. */
const LEARNED = { x: 328, y: 137, w: 940, h: 587.5 }

const choice = (n) => d.page.frameLocator('#writing').locator('.choice').nth(n - 1)

export default {
  id: 'writing',
  title: 'Writing help',
  promise: 'Say what you mean, in any program.',
  about: 'Select what you wrote in any program and have it improved, or ask for exactly what you want, in your own voice.',
  app: 'assistant',
  symbol: 'pencil',
  help: ['search-and-shortcuts'],
  read: { 'Ctrl+Alt+Space': 'Control, Alt, Space' },
  open: W.OPEN,

  stage: async (t) => {
    d = await openDesk()
    await t.use('desk', d.surface)
    await W.notes(d)
    await W.form(d, W.ROUGH)
  },

  beats: [
    {
      id: 'select',
      chapter: 'Fix it where you wrote it',
      say: 'You know what you mean, and it comes out wrong. Jatayu can fix it, in any program. Select the text, and press Ctrl+Alt+Space.',
      film: async (t) => {
        await t.show()
        await t.look(FORM, { on: 'out', pad: 1, max: 2 })
        const r = await W.select(t, d.page, '#form .box', { on: 'Select', frames: 20 })
        await W.help(t, d, W.ROUGH, r, { improve: W.BETTER }, { on: 'Ctrl+Alt+Space', label: 'On a Mac: ⌃⌥Space' })
      },
    },
    {
      id: 'improve',
      say: 'Press 1 to improve it. Your text goes to your AI provider, and a better version is pasted over it. Your computer may ask once to allow that.',
      film: async (t) => {
        await t.press('1', { label: 'Improve this', on: '1' })
        await W.busy(t, d, 4.4)
        await W.paste(t, d, 'form', '.box', W.BETTER, { on: 'pasted' })
        t.hide({ on: 'pasted' })
        await t.mark(await W.find(d.page, '#form .box'), { on: 'over', for: 1.8 })
      },
    },
    {
      id: 'again',
      say: 'Liked yours better? Ctrl+Z brings it back, as after any paste. Or try another: 2 only corrects the grammar, 3 makes it concise.',
      film: async (t) => {
        await t.press('z', { keys: ['Ctrl', 'Z'], label: 'On a Mac: ⌘Z', on: 'Ctrl+Z', do: () => d.words('form', '.box', W.ROUGH) })
        const r = await W.select(t, d.page, '#form .box', { on: 'any', frames: 14 })
        await W.help(t, d, W.ROUGH, r, {}, { on: 'try', label: 'On a Mac: ⌃⌥Space' })
        await t.mark(choice(2), { on: '2', for: 1.3, pad: 2 })
        await t.mark(choice(3), { on: '3', for: 1.2, pad: 2 })
      },
    },
    {
      id: 'order',
      chapter: 'Ask for exactly what you want',
      say: 'The fourth choice is the one to remember. Above your text, write what you want: make this firmer, and ask for a date. Select it all, press the same keys, then 4, Ask Jatayu.',
      film: async (t) => {
        await t.mark(choice(4), { on: 'fourth', for: 1.7, pad: 2 })
        await t.change(async () => {
          await d.page.keyboard.press('Escape')
          await d.words('form', '.box', W.ROUGH, false)
        }, { on: 'Above', settle: 100 })
        t.hide({ on: 'Above' })
        await W.type(t, d, 'form', '.box', W.ORDER, { on: 'make', rest: W.ROUGH, cps: 22 })
        const r = await W.select(t, d.page, '#form .box', { on: 'Select' })
        await W.help(t, d, `${W.ORDER} ${W.ROUGH}`, r, { agent: W.FIRM }, { on: 'same' })
        await t.press('4', { label: 'Ask Jatayu', on: '4' })
        await W.busy(t, d, 1.4)
      },
    },
    {
      id: 'firm',
      pause: 0.8,
      say: 'Your instruction is gone, and the message does what you asked. Jatayu even looked up the due date, in mail you’ve let it read.',
      film: async (t) => {
        await W.paste(t, d, 'form', '.box', W.FIRM, { on: 'Your' })
        t.hide({ on: 'Your' })
        const line = (s) => W.find(d.page, '#form .box', s)
        await t.mark(await line('Which day this week will you pay it?'), { on: 'message', for: 1.6 })
        await t.mark(await line('due on December 1'), { on: 'due', for: 1.4 })
        await t.click(d.page.locator('#form .send'), { on: 'read', settle: 100, then: () => W.form(d, '', true) })
        await t.look(null, { on: 'end', dur: 24 })
      },
    },
    {
      id: 'nothing',
      say: 'An empty page works, too. Type one line about what you need, select it, press the same keys, then 4. The decision came from your mail, the list from your tasks, the review from your calendar.',
      film: async (t) => {
        await t.click({ x: 1010, y: 420, w: 2, h: 2 }, { on: 'page', settle: 100, then: () => W.notes(d, '', 3) })
        await t.look(PAGE, { on: 'works', pad: 1, max: 2 })
        await W.type(t, d, 'notes', '.page', W.ONE_LINE, { on: 'Type', cps: 44 })
        const r = await W.select(t, d.page, '#notes .page', { on: 'select', frames: 14 })
        await W.help(t, d, W.ONE_LINE, r, { agent: W.UPDATE }, { on: 'same' })
        await t.press('4', { label: 'Ask Jatayu', on: '4' })
        await W.busy(t, d, 0.8)
        await W.paste(t, d, 'notes', '.page', W.UPDATE, { on: 'came' })
        t.hide({ on: 'came' })
        const line = (s) => W.find(d.page, '#notes .page', s)
        await t.mark(await line('Petra’s team picked cover B, the girl with the lantern, without the gold foil.'), { on: 'mail', for: 0.75 })
        await t.mark(await line('- Raise the title: today\n- Leave 12 mm for the spine: today\n- Export it for the printer: Wednesday\n- Send it to Petra: Thursday at noon'), { on: 'list', for: 1.2 })
        await t.mark(await line('The cover review is on Wednesday at 3.'), { on: 'review', for: 1.6 })
      },
    },
    {
      id: 'mail',
      chapter: 'In Mail, give the gist',
      say: 'The answer comes by mail. Here, with writing help on, there’s nothing to select. Press R, then Ctrl+G, and type the gist. Jatayu reads the conversation first. Let it see your calendar, and it offers times you’re free.',
      film: async (t) => {
        await t.use('app')
        await t.show({ on: 0 })
        // The top bar counts one unread less once it is read, as the list does.
        const counted = async () => {
          await t.wait(900)
          await t.eval(async () => (await window.__jl.mod('/src/lib/shell/glance.svelte.ts')).glance.refresh())
        }
        await t.click('button[data-thread="th-invoice"]', { on: 'mail', settle: 1300, then: counted })
        await t.look(REPLY, { on: 'Here', pad: 1, max: 2.2 })
        t.hide({ on: 'Here' })
        t.words('Turn it on in Settings, under AI features', { on: 'writing', for: 2.6 })
        await t.press('r', { label: 'Reply', on: 'R', settle: 900 })
        await t.press('g', { keys: ['Ctrl', 'G'], label: 'On a Mac: ⌘G', on: 'Ctrl+G', do: () => t.page.keyboard.press('Control+g') })
        await t.look(DRAFT, { on: 'Ctrl+G', pad: 1, max: 2.2, dur: 22 })
        await t.type(W.GIST, { on: 'type', cps: 28 })
        await t.press('Enter', { on: 'reads', settle: 900 })
        await t.mark(await W.find(t.page, '.ProseMirror', W.TIMES), { on: 'times', for: 1.7 })
      },
    },
    {
      id: 'sentence',
      say: 'One sentence still off? Select only that, press Improve, and pick Friendlier. Nothing else changes.',
      film: async (t) => {
        const improve = t.page.getByRole('button', { name: 'Improve what you wrote' })
        await W.select(t, t.page, '.ProseMirror', { words: W.FLAT, on: 'off>', frames: 10 })
        await t.point(improve, { on: 'press', settle: 900 })
        await t.click(improve, { on: 'Improve', settle: 300 })
        await t.click(t.page.getByRole('menuitem', { name: 'Friendlier' }), { on: 'Friendlier', settle: 900 })
        t.hide({ on: 'Nothing' })
        await t.mark(await W.find(t.page, '.ProseMirror', W.WARM), { on: 'Nothing', for: 1.6 })
      },
    },
    {
      id: 'how',
      chapter: 'Teach it how you write',
      say: 'It sounds like you because Jatayu has read mail you’ve sent. Anything your mail doesn’t show, write in Settings, under Mail writing: first names, short, no apologies. The calendar switch is there, too. Press Save.',
      film: async (t) => {
        await t.look(null, { on: 'mail', dur: 24 })
        await t.click(t.page.getByRole('button', { name: 'Settings', exact: true }), { on: 'mail#2', settle: 1500, at: { x: 0.84, y: 0.25 } })
        await t.look(PAGES, { on: 'show', pad: 1, max: 2, dur: 22 })
        const row = t.page.locator('button.side-row', { hasText: 'Mail writing' })
        await t.reveal(row, { to: 'center', frames: 20 })
        await t.click(row, { on: 'Mail#3', settle: 1000, at: { x: 0.82, y: 0.5 } })
        await t.look(HOW, { on: 'writing', pad: 1, max: 2 })
        t.hide({ on: 'writing' })
        await t.type(W.HOW, { target: t.page.getByRole('textbox', { name: 'How you write' }), on: 'first', cps: 26 })
        await t.mark(t.page.locator('.set-card', { hasText: 'Use my calendar' }), { on: 'calendar', for: 1.5 })
        await t.click(t.page.getByRole('button', { name: 'Save', exact: true }), { on: 'Save', settle: 500 })
      },
    },
    {
      id: 'learned',
      say: 'Jatayu also learns from the replies you send. Read its notes, correct them, or make it forget.',
      film: async (t) => {
        await t.look(LEARNED, { on: 0, pad: 1, max: 2, dur: 18 })
        await t.click(t.page.getByRole('tab', { name: 'What Jatayu has learned' }), { on: 'learns', settle: 600, at: { x: 0.96, y: 0.6 } })
        await t.mark(t.page.locator('.set-card', { hasText: 'Learn from the replies I send' }), { on: 'replies', for: 1.3 })
        await t.mark(t.page.getByRole('textbox', { name: 'What Jatayu has learned' }), { on: 'notes', for: 1.7 })
        await t.mark(t.page.getByRole('button', { name: 'Forget what Jatayu learned' }), { on: 'forget', for: 1.4 })
      },
    },
    {
      id: 'recap',
      say: 'So when it comes out wrong, select it, and press Ctrl+Alt+Space. Press 4 to ask in your own words. And tell Jatayu how your mail should sound.',
      recap: [
        { text: 'Select it, press Ctrl+Alt+Space', on: 'select' },
        { text: 'Press 4 to ask in your own words', on: '4' },
        { text: 'Tell Jatayu how your mail should sound', on: 'tell' },
      ],
    },
  ],
}

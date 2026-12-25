// The Feed: too much followed and none of it read, until one good story comes
// to the top, one episode gets a question, and the rest becomes one show.

import { ASKS, NOTED, OPEN, TOLD } from '../capture/scenes/lesson-feed.mjs'

const button = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o })
/** Between two beats of one chapter: a little less than the usual pause, about
 *  what is between two sentences. The film is nearly at its length. */
const CLOSER = -0.17
/** What a close camera sees: a piece of the window in the window’s own shape. */
const shot = (x, y, w) => ({ x, y, w, h: w * 0.625 })
const store = (t, fn, arg) => t.eval(fn, arg)

/** A new picture, seen from where it is wanted from its first frame: a cut,
 *  since a dissolve would show the old picture from the new place. `src` is
 *  one taken before, to come back to. */
const cut = async (t, target, { on = 0, pad = 1, max = 2.35, src } = {}) => {
  if (src) t.push({ kind: 'still', src, fade: 1, on })
  else await t.show({ on, fade: 1 })
  t.hold(0.034) // the camera is given a frame's start, so that both land together
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad, max, on, dur: 1 })
}
/** A click whose answer is a new picture somewhere else: nothing of it is seen
 *  before the `cut` that follows. */
const leave = async (t, target, o) => {
  await t.click(target, o)
  const e = t.beat.events.at(-1)
  e.after = e.hover
}
const aside = (t) => t.page.mouse.move(640, 24)
/** Settings at one of its pages, as it opens by itself. */
const settings = async (t, page) => {
  await store(t, async (id) => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings(id), page)
  await aside(t)
  await settingsPage(t, 'Feed').waitFor()
  await t.settle(900)
  // To the middle of the list, so that one close picture holds both the page's
  // name and its tabs.
  await settingsPage(t, page === 'feed' ? 'Feed' : 'Briefs').evaluate((el) => el.scrollIntoView({ block: 'center' }))
  await t.settle(300)
}
/** Settings' own list, and the top of the page beside it. */
const SETTINGS = shot(80, 60, 740)
/** The Feed's own two lists, whole, from All down to the newsletters. */
const LISTS = shot(82, 158, 606)
/** The lower half of what the player opens into. */
const PLAYER = shot(700, 331, 580)
/** The chat, as wide as `stage` makes it. */
const CHAT = shot(721, 48, 559)
/** What is open on the right: the story, or the episode. */
const story = (y) => shot(707, y, 573)
/** A page in Settings' own list: the app's rail has a Feed too. */
const settingsPage = (t, name) => t.page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name, exact: true })
const leaveSettings = (t) => store(t, async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings())
/** A row of the Feed's sidebar. */
const nav = (t, name) => t.page.getByRole('button', { name }).first()
const queued = (t, title) => t.page.locator('ol.queue li').filter({ hasText: title }).first()
/** Something the spoken conversation reports, as the session would. */
const talk = (t, ...events) => store(t, (all) => all.forEach((e) => window.__jlTalk(e)), events)
const state = (s) => ({ type: 'state', state: s })
const agent = (event) => ({ type: 'agent', event })

export default {
  id: 'feed',
  title: 'Feed',
  promise: 'Follow everything. Read what matters.',
  about: 'Put sites, newsletters and podcasts in one list, teach it what you like, and have the rest made into one short show each morning.',
  app: 'feed',
  symbol: 'rss',
  help: ['feed'],
  open: OPEN,

  stage: async (t) => {
    t.page.setDefaultTimeout(60000)
    // A tooltip caught halfway in is an empty box over what is said next.
    await t.page.addStyleTag({ content: '.tooltip { display: none !important }' })
    await aside(t)
    // On a busy machine the lists come after the window does.
    await t.page.getByText('Seven links for Monday').first().waitFor()
    await t.page.getByText('What you read most').first().waitFor()
    await t.settle(1500)
  },

  beats: [
    {
      id: 'follow',
      chapter: 'One list for everything',
      pause: CLOSER,
      say: 'You follow too much, and read almost none of it. Put it all in one list. Press Ctrl+K, paste the address of a site, podcast or YouTube channel, and choose Follow. No address? Browse with the compass.',
      film: async (t) => {
        await t.show({ on: 0 })
        await t.look(shot(76, 44, 640), { on: 'almost', pad: 1, dur: 34 })
        await t.look(shot(328, 0, 610), { on: 'list', pad: 1, max: 2.2, dur: 24 })
        await t.press('Control+k', { keys: ['Ctrl', 'K'], on: 'Ctrl+K' })
        await t.press('', { keys: ['Ctrl', 'V'], label: 'Paste', on: 'paste', settle: 500, do: () => t.page.keyboard.insertText('https://tidewatch.example.com') })
        // Once the sign for Ctrl+V has gone: they stand in the same place.
        t.words('On a Mac: ⌘K', { on: 'podcast', for: 1.7 })
        await t.click(t.page.getByText('Follow https').first(), { on: 'channel>', settle: 1100 })
        const sheet = t.page.getByRole('dialog', { name: 'Follow something' })
        await t.look(sheet, { on: 'choose', pad: 1.04, dur: 16 })
        await t.click(sheet.getByRole('button', { name: 'Follow', exact: true }), { on: 'Follow#2', settle: 900 })
        await t.look(LISTS, { on: 'No', pad: 1, max: 2.3, dur: 20 })
        t.hide()
        await t.mark(button(t, 'Browse podcasts and feeds').first(), { on: 'compass', for: 1.6, pad: 4 })
      },
    },
    {
      id: 'letters',
      say: 'Your newsletters are here already, if Jatayu has your mail. Right-click one, open Source settings, check Keep these out of the inbox, and press Save. New issues are archived, and wait here.',
      film: async (t) => {
        await aside(t)
        t.hide({ on: 0 })
        await t.look(LISTS, { on: 0, pad: 1, max: 2.3, dur: 20 })
        await t.mark([nav(t, /^The Morning Sketch/), nav(t, /^The Short List/)], { on: 'newsletters>', for: 2, pad: 3 })
        await t.click(nav(t, /^The Short List/), { on: 'right-click', button: 'right', at: { x: 0.45, y: 0.5 }, settle: 500 })
        await t.click(t.page.getByText('Source settings…'), { on: 'Source', settle: 700 })
        const sheet = t.page.getByRole('dialog', { name: 'The Short List' })
        await t.look(sheet, { on: 'settings', pad: 1.04, dur: 22 })
        await t.click(sheet.getByRole('checkbox', { name: /Keep these out/ }), { on: 'Keep' })
        await t.click(sheet.getByRole('button', { name: 'Save', exact: true }), { on: 'Save', settle: 700 })
        t.hide()
        await t.look(LISTS, { on: 'New', pad: 1, max: 2.3, dur: 18 })
        await t.mark(nav(t, /^The Short List/), { on: 'wait', for: 1, pad: 3 })
      },
    },
    {
      id: 'teach',
      chapter: 'The best first',
      pause: CLOSER,
      say: 'Now teach it your taste. In Settings, under Feed, open Recommended, and add topics in your own words. Printmaking: more. Gadgets: avoid. Press Save, and your AI provider ranks each story from its title and opening.',
      film: async (t) => {
        await nav(t, /^Recommended/).click()
        await aside(t)
        await t.settle(1200)
        t.hide({ on: 0 })
        await cut(t, shot(76, 44, 640))
        // The order as it is before anything is taught, to come back to.
        const before = t.beat.events.findLast((e) => e.kind === 'still').src
        const heading = await t.rect(t.page.getByText('Eleven desk gadgets').first())
        const opening = await t.rect(t.page.getByText('A mug that stays warm').first())
        await t.mark(t.page.getByText('Eleven desk gadgets').first(), { on: 'teach', for: 1, pad: 5 })
        await settings(t, 'feed')
        await cut(t, SETTINGS, { on: 'Settings' })
        await t.mark(settingsPage(t, 'Feed'), { on: 'Feed', for: 1, pad: 3 })
        await t.click(t.page.getByRole('tab', { name: 'Recommended' }), { on: 'Recommended', settle: 700 })
        await t.look(shot(366, 90, 872), { on: 'and', pad: 1, dur: 20 })
        // To the middle: at the edge it is under the bar Save is on.
        await t.reveal(button(t, 'Add a topic'), { on: 'and', to: 'center', frames: 20 })
        await t.click(button(t, 'Add a topic'), { on: 'own', settle: 300 })
        t.hide()
        await t.look(shot(366, 246, 872), { on: 'words', pad: 1, dur: 18 })
        // The new row's box, clicked and not waited for: a letter that comes
        // before it has the focus is a shortcut.
        const box = t.page.getByRole('textbox', { name: 'What it is about' }).last()
        await t.type('Printmaking', { target: box, on: 'words', cps: 13 })
        await t.mark(t.page.locator('input[type=range] + *').last(), { on: 'more', for: 0.7, pad: 5 })
        await t.change(async () => {
          await button(t, 'Add a topic').click()
          await t.settle(300)
          await box.click()
          await t.page.keyboard.type('Gadgets')
          await aside(t)
        }, { on: 'more>' })
        await t.click(t.page.locator('input[type=range]').last(), { on: 'avoid', at: { x: 0.008, y: 0.5 }, settle: 300 })
        await t.click(button(t, 'Save').last(), { on: 'Save', settle: 900 })
        t.hide({ on: 'AI' })
        await cut(t, shot(76, 44, 640), { on: 'AI', src: before })
        t.push({ kind: 'mark', rect: heading, pad: 5, on: 'title', for: 0.5 })
        t.push({ kind: 'mark', rect: opening, pad: 5, on: 'opening', for: 0.7 })
        await leaveSettings(t)
        await aside(t)
        await t.settle(1500)
      },
    },
    {
      id: 'better',
      say: 'There: the right story is on top, and it says why.',
      film: async (t) => {
        await t.show({ on: 0, fade: 10 })
        await t.mark(t.page.getByText('Printing with fewer inks').first(), { on: 'right', for: 1.4, pad: 5 })
        await t.mark(t.page.getByText('Printmaking').first(), { on: 'says', for: 1.4, pad: 5 })
      },
    },
    {
      id: 'read',
      chapter: 'Read, queue or listen',
      pause: 1.55,
      say: 'This one takes eight minutes. Press Y for a summary. H puts it in Up Next for later, S keeps it for good, and P reads it to you.',
      film: async (t) => {
        await t.page.getByText('Printing with fewer inks').first().click()
        await aside(t)
        await t.settle(1300)
        t.hide({ on: 0 })
        await cut(t, story(50))
        await t.mark(t.page.getByText('8 min read'), { on: 'Eight', for: 1.4, pad: 5 })
        await t.press('y', { label: 'Summarize', on: 'Y', settle: 700 })
        await t.press('h', { label: 'Add to Up Next', on: 'H', settle: 600 })
        await t.press('s', { label: 'Save', on: 'S', settle: 500 })
        await t.look(shot(328, 0, 952), { on: 'good', pad: 1, dur: 16 })
        await t.press('p', { label: 'Listen', on: 'and', settle: 1100 })
        // Once the key's own sign has gone: they stand in the same place. The
        // pause after the beat is to read it in.
        t.hold(0.8)
        t.words('This needs a voice: Settings → Models → Voice', { for: 2.1 })
      },
    },
    {
      id: 'queue',
      say: 'Up Next is one queue for episodes and stories. Drag them into order, and press Play all. Stories are read out loud.',
      film: async (t) => {
        await store(t, async () => (await window.__jl.mod('/src/lib/player/listen.svelte.ts')).listening.stop())
        await nav(t, /^Up Next/).click()
        await aside(t)
        await t.settle(1200)
        t.hide({ on: 0 })
        await cut(t, shot(328, 44, 760))
        // After a drop the browser still lights the row that has slid in where
        // the drag began, which is not the one under the pointer.
        const slid = `ol.queue [data-entry="${await queued(t, 'Sunday bread').getAttribute('data-entry')}"]`
        await t.page.addStyleTag({ content: `${slid} { background: transparent !important } ${slid} .title { color: inherit !important }` })
        await t.mark(queued(t, 'Sunday bread').locator('.title'), { on: 'episodes', for: 0.7, pad: 5 })
        await t.mark(queued(t, 'Why the last hour').locator('.title'), { on: 'stories', for: 0.6, pad: 5 })
        await t.drag(queued(t, 'The ferry that waits'), queued(t, 'Why the last hour'), { on: 3.35, fromAt: { x: 0.4, y: 0.5 }, toAt: { x: 0.4, y: 0.12 }, frames: 24, settle: 600 })
        // Pushed as it is: `look` would first show the last of the drop fading.
        t.push({ kind: 'cam', rect: await t.rect(shot(328, 0, 952)), pad: 1, max: 2, on: 'order>', dur: 18 })
        await t.click(button(t, 'Play all'), { on: 'Play', settle: 1100 })
        t.hide()
        await t.mark(t.page.getByText('Why the last hour').first(), { on: 'stories#2', for: 1.6, pad: 3 })
      },
    },
    {
      id: 'topics',
      chapter: 'Ask a podcast a question',
      pause: CLOSER,
      say: 'To hear one part, click the episode at the top, and pick a topic.',
      film: async (t) => {
        await aside(t)
        await cut(t, shot(328, 0, 952))
        await t.click(t.page.getByRole('button', { name: /^Open the player/ }), { on: 'click', settle: 700 })
        await t.look(PLAYER, { on: 'at', pad: 1, max: 2.3, dur: 20 })
        await t.click(t.page.getByText('Reading the second step').last(), { on: 'pick', at: { x: 0.8, y: 0.7 }, settle: 700 })
      },
    },
    {
      id: 'ask',
      quotes: 'sam',
      pause: CLOSER,
      say: 'Didn’t catch that? Press Ask about this, and talk. The episode waits. “How does she know when to cross? Make a note of it.” Jatayu answers from what was said. Press End, and it plays on.',
      film: async (t) => {
        // The bird over the chat holds still: a moving one takes a minute a
        // picture here.
        await t.page.emulateMedia({ reducedMotion: 'reduce' })
        await store(t, async () => {
          await (await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')).agent.startThread()
        })
        await t.settle(500)
        await leave(t, t.page.getByRole('button', { name: 'Ask about this' }).last(), { on: 'Ask', settle: 1500 })
        t.hide()
        // The pointer was left on one of the empty chat's suggestions.
        await t.page.mouse.move(690, 640)
        await t.settle(300)
        const end = t.page.getByRole('button', { name: /^End/ })
        await cut(t, null, { on: 'Ask>' })
        await t.mark({ x: 728, y: 750, w: 544, h: 42 }, { on: 'this', for: 0.8, pad: 3 }) // Listening, and End
        // After the ring, which it would touch.
        t.words('Talking also needs a speech model: Settings → Models → Speech', { on: 'talk', for: 2.3 })
        await t.mark(t.page.getByRole('group', { name: 'Player' }), { on: 'waits', for: 1.2, pad: 2 })
        await t.change(() => talk(t, state('hearing')), { on: 'How' })
        const step = { callId: 'call-ask', name: 'create_note' }
        await t.look(CHAT, { on: 'cross', pad: 1, max: 2.35, dur: 22 })
        await t.change(() => talk(t, state('thinking'), { type: 'heard', text: ASKS }, agent({ type: 'started', messageId: 'msg-ask' })), { on: 'it' })
        await t.change(() => talk(t, agent({ type: 'toolStarted', ...step, arguments: {} })), { on: 'it>' })
        await t.change(() => talk(t, agent({ type: 'toolFinished', ...step, ok: true, summary: NOTED }), state('speaking')), { on: 'Jatayu' })
        let said = 0
        await t.stream(TOLD, (s) => talk(t, agent({ type: 'delta', text: s.slice(said, (said = s.length)) })), { on: 9.5, fps: 24 })
        await t.change(() => talk(t, agent({ type: 'finished', messageId: 'msg-ask' }), state('listening')))
        await t.look(null, { on: 'Press#2', dur: 18 })
        await t.click(end, { on: 'End', settle: 900 })
        t.hide()
        await t.mark(t.page.getByRole('group', { name: 'Player' }), { on: 'plays', for: 1.4, pad: 2 })
        t.hold(0.3)
      },
    },
    {
      id: 'transcript',
      say: 'To read it instead, press Show in Feed, then Transcript.',
      film: async (t) => {
        await store(t, async () => {
          const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
          if (agent.open) await agent.toggle()
          ;(await window.__jl.mod('/src/lib/player/player.svelte.ts')).player.expanded = true
        })
        await aside(t)
        await t.settle(700)
        await cut(t, PLAYER)
        await leave(t, button(t, 'Show in Feed'), { on: 'Show', settle: 1300 })
        await cut(t, story(100), { on: 'Show>' })
        await t.click(t.page.getByRole('tab', { name: 'Transcript' }), { on: 'Transcript', settle: 900 })
        t.hide()
        await t.look(story(262), { pad: 1, max: 2.35, dur: 16 })
        t.hold(0.7)
      },
    },
    {
      id: 'daily',
      chapter: 'Your own show every morning',
      pause: CLOSER,
      say: 'Still too much? Get one short show instead. In Settings, under Briefs, turn on Daily podcast. At six each morning, Jatayu writes it from what’s new, and records it.',
      film: async (t) => {
        await t.page.emulateMedia({ reducedMotion: 'no-preference' })
        await store(t, async () => {
          ;(await window.__jl.mod('/src/lib/player/player.svelte.ts')).player.stop()
          const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
          if (agent.open) await agent.toggle()
        })
        await nav(t, /^All/).click()
        await aside(t)
        await t.settle(1200)
        t.hide({ on: 0 })
        await cut(t, shot(76, 44, 640))
        await t.mark(t.page.getByText(/^\d+ unread$/).first(), { on: 'much', for: 1.2, pad: 5 })
        await settings(t, 'briefs')
        await cut(t, SETTINGS, { on: 'Settings' })
        await t.mark(settingsPage(t, 'Briefs'), { on: 'Briefs', for: 0.9, pad: 3 })
        await t.click(t.page.getByRole('tab', { name: 'Daily podcast' }), { on: 'turn', settle: 700 })
        await t.look(shot(352, 57, 900), { on: 'Daily', pad: 1, dur: 16 })
        await t.click(t.page.getByRole('switch', { name: 'Daily podcast' }), { on: 'podcast>', settle: 900 })
        await t.mark(t.page.locator('input[type=time]').first(), { on: 'six', for: 1.6, pad: 5 })
        t.hide()
        await aside(t)
        await t.settle(300)
        await t.reveal(t.page.getByText('Only these').first(), { on: 'writes', to: 'center' })
        await t.mark(t.page.getByText('Everything I follow').first(), { on: 'new', for: 1.6, pad: 6 })
      },
    },
    {
      id: 'morning',
      pause: CLOSER,
      say: 'Leave Jatayu running and unlocked overnight. By breakfast, your show is first in Up Next. Fifteen minutes, and you’ve heard the biggest stories.',
      film: async (t) => {
        await aside(t)
        t.hide({ on: 0 })
        await cut(t, shot(352, 57, 900))
        await t.mark(t.page.getByText(/^Ready a few minutes after/).first(), { on: 'unlocked', for: 1.4, pad: 5 })
        // A night in which nobody touched it: the window would lock itself.
        await store(t, async () => { (await window.__jl.mod('/src/lib/state.svelte.ts')).app.status.autoLockSeconds = 0 })
        await t.page.context().clock.setFixedTime(new Date('2026-12-08T07:04:00Z'))
        await leaveSettings(t)
        await store(t, async () => {
          window.__jlFeed.morning()
          await (await window.__jl.mod('/src/lib/feed/upnext.svelte.ts')).upnext.load()
          await (await window.__jl.mod('/src/lib/shell/glance.svelte.ts')).glance.refresh()
        })
        await nav(t, /^Up Next/).click()
        await aside(t)
        await t.settle(1500)
        await cut(t, shot(328, 0, 952), { on: 'By' })
        t.words('Tuesday, 7:04 in the morning', { on: 'By', for: 2.4 })
        await t.mark(t.page.getByText('2026-12-08 Daily podcast').first(), { on: 'first', for: 1.6, pad: 3 })
        await t.click(button(t, 'Play all'), { on: 'Fifteen', settle: 1100 })
        t.hold(0.6)
      },
    },
    {
      id: 'recap',
      say: 'So follow one thing with Ctrl+K. Teach it one topic. And tonight, turn on the daily podcast.',
      recap: [
        { text: 'Press Ctrl+K and paste an address', on: 'follow' },
        { text: 'Add a topic you want more of', on: 'Teach' },
        { text: 'Turn on Daily podcast tonight', on: 'tonight' },
      ],
    },
  ],
}

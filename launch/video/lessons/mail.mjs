// Mail: answer who is waiting, let Jatayu do the typing, clear the rest.

const thread = (id) => `button[data-thread="${id}"]`
const by = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o })

// Where the camera rests, each on whole columns (see `init` for their widths):
// the folders and the list; the list and what is right of it, or the list
// alone when it has the window; a conversation, at any height.
const LIST = { x: 0, y: 46, w: 728, h: 455 }
const MAIL = { x: 296, y: 48, w: 984, h: 615 }
const PANE = { x: 724, y: 48, w: 556, h: 347 }
const at = (y) => ({ ...PANE, y })
// Settings' own list with its page's tabs beside it, and then the page.
const SETTINGS = { x: 80, y: 60, w: 740, h: 462.5 }
const SCREENER = { x: 310, y: 50, w: 930, h: 581.25 }
// The list again, with the second stranger's name above a line of words.
const WAITING = { x: 0, y: 46, w: 745, h: 465.6 }
const whole = { pad: 1, max: 2.4 }

/** The rect of some words inside a target, for a ring round just those. */
const words = (t, sel, text) =>
  t.page.locator(sel).first().evaluate((el, text) => {
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    for (let n; (n = walk.nextNode()); ) {
      const i = n.data.indexOf(text)
      if (i < 0) continue
      const r = document.createRange()
      r.setStart(n, i)
      r.setEnd(n, i + text.length)
      const b = r.getBoundingClientRect()
      return { x: b.x, y: b.y, w: b.width, h: b.height }
    }
    throw new Error(`“${text}” is not there`)
  }, text)

/** What was sent has gone and what could be undone cannot be: the list and
 *  the counts say so. `answered` is a conversation just replied to: it leaves
 *  Your turn a few real seconds after Send, and the list under it moves. */
const later = async (t, answered) => {
  await t.later(20)
  if (answered) await t.page.locator(thread(answered)).filter({ hasText: 'Needs reply' }).waitFor({ state: 'hidden', timeout: 30000 })
  await t.eval(async () => {
    const { mail } = await window.__jl.mod('/src/lib/mail/mail.svelte.ts')
    await mail.refresh()
    await mail.refreshCategoryCounts()
    await (await window.__jl.mod('/src/lib/shell/glance.svelte.ts')).glance.refresh()
  })
  await t.settle(1200)
}
/** An answer to a command that writes: these words, after a moment. */
const writes = (text) => `async () => {
  await new Promise((r) => setTimeout(r, 400))
  const text = ${JSON.stringify(text)}
  return { bodyText: text, bodyHtml: text.split('\\n\\n').map((p) => '<p>' + p + '</p>').join('') }
}`

/** A new picture, seen from where it is wanted from its first frame: a cut,
 *  since a dissolve would show the old picture from the new place. */
const cut = async (t, target, { on = 0 } = {}) => {
  await t.show({ on, fade: 1 })
  t.hold(0.034) // the camera is given a frame's start, so that both land together
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, ...whole, on, dur: 1 })
}

/** Wait for a conversation to be the one that is open: the key pressed next
 *  is for it. */
const opened = (t, subject) => () => t.page.getByRole('heading', { name: subject }).first().waitFor()

export default {
  id: 'mail',
  title: 'Mail',
  promise: 'Answer who’s waiting. Clear the rest.',
  about: 'Find the mail that needs you, reply in seconds, and clear everything else.',
  app: 'mail',
  symbol: 'mail',
  help: ['mail'],
  // “Never read” is said as in “I’ve read it”. The mark after that one, which
  // nobody sees, tells it from the “read” of “to read it”.
  read: { 'read\u2060': 'red' },
  open: {
    section: 'mail',
    // The camera comes close to a conversation: a picture this large stays sharp.
    dpr: 2.75,
    // The list wide enough for its tabs to say their names.
    init: `try { localStorage.setItem('pane-w:sidebar', '216'); localStorage.setItem('pane-w:mail-list', '428') } catch {}
      // The timer for midnight is kept, so that the Screener's day on can let
      // it pass: the date on the Calendar icon goes with it.
      const later = window.setTimeout
      window.setTimeout = (f, ms, ...a) => {
        if (ms > 14 * 3600e3 && ms < 17 * 3600e3) (window.__jlMidnight ??= []).push(f)
        return later(f, ms, ...a)
      }
      // The reply Sam sends is the second of the three, where its tooltip has
      // room beside the list.
      const replies = window.__jlAnswers.suggest_replies
      window.__jlAnswers.suggest_replies = async (a, was) => {
        const r = await replies(a, was)
        if (a.id === 'th-cover') r.suggestions.unshift(r.suggestions.pop())
        return r
      }`,
    // The Screener is off until the lesson turns it on, and nobody new has
    // written. Whoever writes the day after is held there, not in the Inbox.
    append: {
      'mock-mail.ts': `
mockScreenerState.on = false;
mockScreenerState.blocked = [];
const strangers = mockScreenerState.waiting.splice(0);
for (const id of ['elena', 'kyle', 'prints']) seed.threadMailboxes.set('th-' + id, []);
// Older spam from one of them would be listed with what they wrote since.
seed.threads.splice(seed.threads.findIndex((t) => t.id === 'th-spam'), 1);
window.__jlStrangers = () => {
  ['elena', 'kyle', 'prints'].forEach((id, i) => {
    const date = new Date(Date.now() - [0.7, 14.2, 18.6][i] * 3600e3).toISOString();
    seed.threads.find((t) => t.id === 'th-' + id).lastDate = date;
    seed.messages.get('msg-' + id + '-1').date = date;
    mockScreenerState.waiting.push({ ...strangers[i], since: date });
  });
};
window.__jlLetIn = () => seed.threadMailboxes.set('th-elena', [mailboxId(GOOGLE, 'inbox')]);
`,
    },
    answers: {
      // Whoever is allowed in is in the Inbox.
      screen_sender: `async (a, was) => { const r = await was(); window.__jlLetIn(); return r }`,
      // The reply to Marcus asks what Sam said to ask, and nothing else.
      draft_with_ai: writes('Hi Marcus,\n\nYes please, I’ll take stall 14 on Saturday the 19th. The corner by the café is a good spot. What time can I set up in the morning?\n\nSam'),
      improve_writing: writes('Hi Marcus,\n\nYes please to stall 14 on the 19th. What time can I set up?\n\nSam'),
    },
  },

  beats: [
    {
      id: 'turn',
      chapter: 'See who’s waiting for you',
      say: 'Most of your mail doesn’t need you. So Jatayu puts the mail that does at the top. Your turn is the people waiting for your answer. Follow up is the people who never sent you theirs.',
      film: async (t) => {
        await t.show()
        await t.look(LIST, { on: 'top', ...whole })
        await t.mark([thread('th-cover'), thread('th-stall')], { on: 'your#2', for: 2.4 })
        await t.mark(thread('th-invoice'), { on: 'Follow', for: 2.8 })
      },
    },
    {
      id: 'tabs',
      say: 'The tabs sort the rest. Priority is where somebody needs something from you. Newsletters, promotions and notifications each wait in a tab of their own, until you feel like reading them.',
      film: async (t) => {
        const tab = (n) => t.page.getByRole('tab', { name: n })
        // Off the tabs once pressed: a tooltip would cover the list.
        const away = { x: 180, y: 640 }
        await t.click(tab(/^Priority/), { away, on: 'Priority' })
        await t.click(tab(/^Newsletters/), { away, on: 'Newsletters' })
        await t.click(tab(/^Promotions/), { away, on: 'promotions' })
        await t.click(tab(/^Notifications/), { away, on: 'notifications' })
        await t.click(tab(/^All/), { on: 'reading' })
      },
    },
    {
      id: 'summarize',
      chapter: 'Read less',
      say: 'Here’s a long conversation. Press Y, and Jatayu sums it up: what was decided, what they want, and by when. Or press P to listen over coffee. Sorting, summaries and replies send your mail to your AI provider, once you’ve pressed Allow.',
      film: async (t) => {
        await t.click(thread('th-cover'), { on: 'long', settle: 1600, away: { x: 1180, y: 140 } })
        await t.look(PANE, { on: 'conversation', ...whole })
        await t.press('y', { label: 'Summarize', on: 'Y', settle: 900 })
        await t.mark(await words(t, '.summary-panel', 'picked cover B'), { on: 'decided', for: 1 })
        await t.mark(await words(t, '.summary-panel', 'the finished file'), { on: 'want', for: 0.7 })
        await t.mark(await words(t, '.summary-panel', 'by Thursday at noon'), { on: 'when', for: 1.1 })
        // Up to the player in the top bar; said first, as the summary is a
        // short one and would be over by the time the camera was sent.
        await t.look({ x: 712, y: 0, w: 568, h: 355 }, { on: 'listen', ...whole })
        await t.press('p', { label: 'Listen', on: 'P', settle: 500 })
        // By “Sorting” all of it has been read out. The camera is pushed as it
        // is, since `look` would show that at P already, and rests where the
        // line of words under it falls between two messages.
        await t.page.getByText(/twelve\s+millimeters/).last().waitFor()
        await t.show({ on: 'Sorting' })
        t.push({ kind: 'cam', rect: await t.rect(at(106)), ...whole, on: 'Sorting', dur: 28 })
        // Which Allow that is: what the app asks when an account is connected.
        t.words('Jatayu asks: “Let Jatayu work with your mail?”', { on: 'send', for: 5 })
      },
    },
    {
      id: 'quick',
      chapter: 'Reply in seconds',
      say: 'When somebody is waiting, Jatayu writes three replies you could send. Point at one to read it. Then click it, or press its number: 1, 2 or 3. It opens as a draft for you to change, and nothing goes out until you press Send.',
      film: async (t) => {
        await t.eval(async () => {
          ;(await window.__jl.mod('/src/lib/player/listen.svelte.ts')).listening.stop()
          ;(await window.__jl.mod('/src/lib/mail/mail.svelte.ts')).mail.dismissSummary()
        })
        await t.settle(500)
        await t.look(at(444), { on: 0.1, ...whole })
        const reply = (n) => t.page.getByRole('button', { name: new RegExp(`^Reply, option ${n}`) })
        await t.mark([reply(1), reply(3)], { on: 'replies', for: 1.4 })
        await t.point(reply(2), { on: 'Point', settle: 1300 })
        await t.press('2', { label: 'Second reply', on: '2', settle: 1300 })
        await t.reveal(by(t, 'Send'), { to: 'center', frames: 24 })
        // The caret goes to the end of the line, out of sight.
        await t.page.getByText('Wednesday at 3 works for me.').last().click()
        await t.page.keyboard.press('End')
        await t.type(' Talk soon.', { on: 'you#2', cps: 15 })
        await t.mark(by(t, 'Send'), { on: 'until', for: 1.8 })
      },
    },
    {
      id: 'send',
      say: 'Changed your mind? You have five seconds to undo.',
      film: async (t) => {
        await t.click(by(t, 'Send'), { on: 0, settle: 500 })
        t.hide({ on: 'mind' })
        await t.look({ x: 540, y: 337, w: 740, h: 463 }, { on: 'mind', dur: 22, ...whole })
        await t.mark([t.page.getByText(/^Sending in/), t.page.getByRole('button', { name: /^Undo/ })], { on: 'five', for: 1.9, pad: 14 })
      },
    },
    {
      id: 'write',
      chapter: 'Say it your way',
      say: 'Want to say something else? Press Write with Jatayu, and tell it the gist in a few words. It writes the whole reply, the way you usually write.',
      film: async (t) => {
        await later(t, 'th-cover')
        await t.look(MAIL, { on: 0, ...whole })
        await t.click(thread('th-stall'), { on: 'say', settle: 1500, away: { x: 1180, y: 140 } })
        await t.look(at(381), { on: 'else', ...whole })
        await t.click(by(t, 'Write a reply with Jatayu'), { on: 'Write', settle: 700, away: { x: 900, y: 792 } })
        t.hide({ on: 'tell' })
        await t.type('yes, and ask what time I can set up', { target: t.page.getByPlaceholder(/What should it say/), on: 'tell', cps: 22 })
        await t.press('Enter', { on: 'writes', settle: 1200 })
        await t.mark(t.page.locator('.ProseMirror').last(), { on: 'whole', for: 1.9 })
      },
    },
    {
      id: 'improve',
      say: 'If it isn’t quite right, press Improve. Make it shorter, friendlier or more formal, or only fix the spelling.',
      // Long enough to read the shorter one, and send it.
      pause: 1.6,
      film: async (t) => {
        const way = (name) => t.page.getByRole('menuitem', { name })
        await t.click(by(t, 'Improve what you wrote'), { on: 'Improve', settle: 300 })
        await t.point(way('Shorter'), { on: 'shorter' })
        await t.point(way('Friendlier'), { on: 'friendlier' })
        await t.point(way('More formal'), { on: 'formal' })
        await t.point(way(/^Fix spelling/), { on: 'fix' })
        await t.click(way('Shorter'), { on: 'end', settle: 1000 })
        // Off what it wrote.
        t.hide()
        t.hold(0.7)
        await t.click(by(t, 'Send'), { settle: 500 })
      },
    },
    {
      id: 'clear',
      chapter: 'Clear the rest',
      say: 'Now the rest. E archives, H snoozes until a time you pick, and if you slip, Z takes it back.',
      film: async (t) => {
        await later(t, 'th-stall')
        await t.look(MAIL, { on: 0, ...whole })
        await t.click(thread('th-harbour'), { on: 'rest', settle: 900, then: opened(t, 'The week in five stories') })
        await t.press('e', { label: 'Archive', on: 'E', settle: 1000 })
        await t.later(12)
        await t.click(thread('th-sketch'), { on: 2.4, settle: 700, then: opened(t, 'One drawing a day: hands') })
        await t.press('h', { label: 'Snooze', on: 'H', settle: 500 })
        await t.look(t.page.getByRole('dialog'), { on: 'snoozes', pad: 1.12, max: 1.7 })
        await t.click(t.page.getByRole('button', { name: /^This evening/ }), { on: 'pick' })
        await t.look(MAIL, { on: 'and', ...whole })
        await t.press('z', {
          label: 'Undo',
          on: 'Z',
          // The tabs count the row that came back.
          do: async () => {
            await t.page.keyboard.press('z')
            await t.page.locator(thread('th-sketch')).waitFor()
            await t.eval(async () => (await window.__jl.mod('/src/lib/mail/mail.svelte.ts')).mail.refreshCategoryCounts())
          },
        })
        await t.mark(thread('th-sketch'), { on: 'takes', for: 1.2 })
      },
    },
    {
      id: 'cleanup',
      say: 'To clear a lot at once, open Quick cleanup. It lists who writes to you the most. Press Never read\u2060, pick them, press Unsubscribe, and Jatayu asks them all to stop.',
      pause: 1,
      film: async (t) => {
        await later(t)
        await t.click(by(t, 'More').first(), { on: 'open', settle: 300 })
        await t.click(t.page.getByRole('menuitem', { name: /Quick cleanup/ }), { on: 'cleanup', settle: 1100 })
        const box = t.page.getByRole('dialog')
        const boxes = box.getByRole('checkbox')
        await t.look({ x: 260, y: 172, w: 760, h: 475 }, { on: 2.8, ...whole })
        await t.mark(['Northwind Outfitters', 'Paper & Pine'].map((n) => box.getByRole('listitem').filter({ hasText: n })), { on: 'writes', for: 1.6 })
        await t.click(box.getByRole('button', { name: /^Never read/ }), { on: 'Never', settle: 400 })
        await t.click(boxes.nth(1), { on: 'pick', settle: 200 })
        await t.click(boxes.nth(2), { on: 'press#2', settle: 200 })
        await t.click(t.page.getByRole('group', { name: 'With the selected senders' }).getByRole('button', { name: /Unsubscribe/ }), { on: 9.15, settle: 600 })
        await t.click(by(t, 'Unsubscribe and archive'), { on: 'stop', settle: 1400 })
      },
    },
    {
      id: 'screener',
      chapter: 'Keep strangers out',
      say: 'And to keep strangers out: in Settings, under Mail, open Screener and turn it on. Mail from new senders waits there, until you allow or block them.',
      film: async (t) => {
        await t.page.keyboard.press('Escape')
        await later(t)
        // Settings as it opens, its list scrolled down to the apps.
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('general'))
        const page = t.page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: 'Mail', exact: true })
        await page.evaluate((el) => el.scrollIntoView({ block: 'center' }))
        await t.page.mouse.move(640, 24)
        await t.settle(900)
        t.hide({ on: 0 })
        await cut(t, null)
        await t.look(SETTINGS, { on: 'strangers', ...whole })
        await t.click(page, { on: 'Mail', settle: 700 })
        await t.click(t.page.getByRole('tab', { name: 'Screener' }), { on: 'Screener', settle: 500 })
        await t.look(SCREENER, { on: 'and#2', dur: 18, ...whole })
        await t.click(t.page.getByRole('switch', { name: 'Hold mail from new senders in the Screener' }), { on: 'on', settle: 500 })
        // Only mail that comes after it is on is held, so this is a day on. A
        // window nobody touches for a night would lock itself.
        await t.eval(async () => { (await window.__jl.mod('/src/lib/state.svelte.ts')).app.status.autoLockSeconds = 0 })
        await t.page.context().clock.setFixedTime(new Date('2026-12-08T08:20:00Z'))
        await t.page.getByRole('button', { name: 'Mail', exact: true }).first().click()
        await t.eval(async () => {
          for (const f of (window.__jlMidnight ?? []).splice(0)) f()
          window.__jlStrangers()
          await (await window.__jl.mod('/src/lib/mail/mail.svelte.ts')).mail.refresh()
          await (await window.__jl.mod('/src/lib/mail/screener.svelte.ts')).screener.refreshCount()
        })
        await t.wait(500)
        await t.page.getByRole('button', { name: /^Screener/ }).first().click()
        await t.page.mouse.move(1180, 100)
        await t.settle(900)
        t.hide({ on: 'from' })
        await cut(t, WAITING, { on: 'from' })
        t.words('The next morning', { on: 'from', for: 1.8 })
        const card = t.page.locator('.screener-card')
        await t.mark(card.first(), { on: 'waits', for: 0.9 })
        await t.click(card.first().getByRole('button', { name: 'Allow', exact: true }), {
          on: 'allow',
          settle: 500,
          away: { x: 1180, y: 100 },
          // The app goes on to the next one, with a frame round it.
          then: async () => {
            await t.wait(700)
            await t.eval(async () => {
              await (await window.__jl.mod('/src/lib/mail/mail.svelte.ts')).mail.refresh()
              document.activeElement?.blur()
            })
          },
        })
        await t.point(card.first().getByRole('button', { name: /^Block/ }), { on: 'block' })
      },
    },
    {
      id: 'recap',
      say: 'So start with Your turn. Let the quick replies do the typing. And let E, H and Z do the tidying.',
      recap: [
        { text: 'Answer Your turn first', on: 'start' },
        { text: 'Press 1, 2 or 3 to reply', on: 'let' },
        { text: 'E archives, H snoozes, Z undoes', on: 'let#2' },
      ],
    },
  ],
}

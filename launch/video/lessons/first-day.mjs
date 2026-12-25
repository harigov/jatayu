// Your first day: one small habit for the morning, the middle of the day and
// the evening, for somebody who finished setup ten minutes ago.
//
// Four surfaces: `app` is Monday morning, before there has been a brief,
// `phone` the same vault on a phone, `evening` the same Monday at half past
// nine, `morning` Tuesday's.

const thread = (id) => `button[data-thread="${id}"]`
const by = (t, name, o = {}) => t.page.getByRole('button', { name, exact: true, ...o })
const appIcon = (t, name) => t.page.getByRole('navigation', { name: 'Apps' }).getByRole('button', { name, exact: true })

/** Go to an app from code, and wait for something of it. */
const go = async (t, section, sign) => {
  await t.eval(async (s) => (await window.__jl.mod('/src/lib/state.svelte.ts')).app.goTo(s), section)
  await t.page.locator(sign).first().waitFor({ timeout: 30000 })
}
/** What the app loads the first time an app or a panel is opened, loaded
 *  before anything is photographed. */
const ready = (t, views) =>
  t.eval(async (keys) => {
    const { views } = await window.__jl.mod('/src/lib/views.svelte.ts')
    for (const k of keys) await views.ensure(k)
  }, views)

// ── The pairing code ─────────────────────────────────────────────────────
// The code Jatayu would draw for this made-up address: `qr_svg` in
// crates/jatayu-server/src/pairing.rs draws its squares the same way.
const LINK = 'jatayu://pair?host=192.168.1.24:7397&fp=9f2ac41b7de05836a1c94fe2703b58dd16e4c0b7f5a2938dce61b04f7a85d213&code=K7Q4WM2R&name=Sam%27s%20computer'
const ROWS = '1fc1631fad17f.104717e162741.1750e49c5535d.1759d02f34a5d.17580f7e4385d.105015c527441.1fd555555557f.001adbc665e00.17c3467dfaa7c.181eee0605728.0c7cc6aee18a2.0da5907e7c1cd.1946a64b4bbdb.049240b4a556c.115cda11d8aa3.010564b671980.09f44e0ada858.1b39db36a75a9.04e7f853faee2.06232aa2493f1.16e4c63956967.081ddb82e18a1.09f0d0fcb45f2.07162ec61c11d.17566655f2952.0110f9460d51e.01f166fdfbbfa.04857198f8355.10c0f4f1cbbc1.02ae9fd7267dc.1fc76932c222b.0b8ffb12ffbdc.14d88875da023.09a7c600a5732.1ade72fcf8a49.109313aae3613.10f8a68dba94e.1717356ac9b5d.08ebea1717ea8.0e1515bcc3857.1c66b67d5a3f9.001771c6a5d15.1fce74d769152.105f09477ad1f.175f7a7e419f0.175dd01dac53f.17568a5671961.1043e88c49aad.1fdfea63d2007'
const SQUARES = ROWS.split('.').map((row, y) => [...BigInt('0x' + row).toString(2).padStart(49, '0')].map((b, x) => (b === '1' ? `<rect x="${x + 4}" y="${y + 4}" width="1" height="1"/>` : '')).join('')).join('')
const QR = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 57 57" shape-rendering="crispEdges"><rect width="57" height="57" fill="#fff"/><g fill="#000">${SQUARES}</g></svg>`

const SHARING = {
  share_status: `async () => (window.__share ??= { sharing: false, address: null, addresses: ['192.168.1.24'], port: 7397, allowRemoteUnlock: true, devices: [], invitation: null, listeners: 0 })`,
  share_start: `async () => (window.__share = { ...window.__share, sharing: true, address: '192.168.1.24:7397' })`,
  new_pairing_code: `async () => (window.__share = { ...window.__share, invitation: { url: ${JSON.stringify(LINK)}, code: 'K7Q4WM2R', host: '192.168.1.24:7397', fingerprint: '', qrSvg: ${JSON.stringify(QR)} } })`,
  find_servers: 'async () => []',
}

// The bird over the chat is drawn in 3D, which a browser with no graphics card
// takes many seconds a picture over. Settings → Assistant can leave it out.
const NO_BIRD = { agent_settings: 'async (a, was) => ({ ...(await was()), companion: null })' }

// Monday’s brief over its own day line, which has the cover in it from half
// past nine: what is clear until one is of meetings.
const HEADLINE = `
;(() => {
  const written = mockBrief;
  const say = (s) => s.replace('this morning is clear until one', 'there are no meetings until one');
  mockBrief = (...a) => { const b = written(...a); return { ...b, headline: say(b.headline), spoken: say(b.spoken) } };
})();`

// Setup is done and the morning brief is on, at the half past seven setup
// offers, but none has been written yet.
const NO_BRIEF_YET = `
for (let i = runs.length - 1; i >= 0; i--) if (runs[i].brief) runs.splice(i, 1);
routines.find((r) => r.id === 'ro-brief').trigger = { type: 'schedule', at: '07:30', days: [] };`

// A brief asked for takes a minute or two: it is on its way until the lesson
// says `window.__jlBriefReady()`.
const MAKING = {
  run_routine: `async (args, was) => {
    const wait = { id: 'run-wait', routineId: args.id, routineName: 'Morning brief', startedAt: new Date().toISOString(), finishedAt: null, outcome: 'running', reason: '', summary: '', seen: true, steps: 0, brief: null }
    window.__jlBriefReady = async () => { window.__jlMade = { ...(await was()), seen: true } }
    return wait
  }`,
  get_run: `async (args, was) => (args.id === 'run-wait' ? (window.__jlMade ?? { id: 'run-wait', routineId: 'ro-brief', outcome: 'running', brief: null }) : was())`,
}

// What was due on Monday is done by the evening, Marcus's answer with it.
const DONE = `
for (const id of ['task-title', 'task-spine', 'task-stall-answer']) Object.assign(tasks.find((t) => t.id === id), { status: 'done', completedAt: '2026-12-07T18:00:00.000Z' });`

// Says when what was typed in the bar has been logged: the new habit is on
// Home a moment before it has anything in it.
const LOGGED = {
  log_reading: `async (args, was) => {
    const made = await was()
    window.__jlLogged = true
    return made
  }`,
}

// By the evening everything under Needs you has had its answer.
const ANSWERED = {
  list_proposals: 'async () => []',
  list_memories: 'async (a, was) => (await was()).filter((m) => m.origin !== "inferred")',
}

/** How long the Mail video is: what `compile mail` says, in minutes and
 *  seconds. */
const MAIL_LENGTH = '2:05'

/** The card a page of Help has for its video (ui/src/components/help/
 *  VideoCard.svelte, HelpBody.svelte), which the copy being filmed is one
 *  change too old to have. Mail’s, with its own words and length. */
const videoCard = (t) =>
  t.eval((length) => {
    const panel = document.querySelector('[role="complementary"][aria-label="Help"]')
    const symbol = [...document.querySelectorAll('nav[aria-label="Apps"] button')].find((b) => b.textContent.trim() === 'Mail').querySelector('svg').cloneNode(true)
    symbol.setAttribute('width', '26')
    symbol.setAttribute('height', '26')
    symbol.removeAttribute('style')
    const box = document.createElement('div')
    box.innerHTML = `<button type="button" id="jl-video" style="--tint: var(--app-mail); display: flex; align-items: center; gap: var(--sp-3); width: 100%; margin: 0 0 var(--sp-4); padding: var(--sp-2); border: 1px solid var(--border); border-radius: var(--radius-lg); background: var(--card); text-align: left">
      <span style="position: relative; display: grid; flex: none; width: 80px; aspect-ratio: 16 / 9; border-radius: var(--radius-sm); background: color-mix(in oklab, var(--tint) 16%, var(--card)); color: var(--tint); place-items: center">
        <i></i>
        <span style="position: absolute; right: var(--sp-1); bottom: var(--sp-1); display: grid; width: 18px; height: 18px; border-radius: 50%; background: var(--tint); color: var(--card); place-items: center"><svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><path d="M8 5.5v13l10.5-6.5z"/></svg></span>
      </span>
      <span style="flex: 1; min-width: 0; line-height: var(--leading-snug)">
        <span style="display: block; font-weight: 600">Mail</span>
        <span style="display: block; color: var(--fg-muted); font-size: var(--text-sm)">Answer who’s waiting. Clear the rest.</span>
      </span>
      <span style="flex: none; padding-right: var(--sp-1); color: var(--fg-subtle); font-size: var(--text-sm); font-variant-numeric: tabular-nums">${length}</span>
    </button>`
    box.querySelector('i').replaceWith(symbol)
    box.querySelector('button').style.marginBottom = 'var(--sp-2)'
    const note = document.createElement('p')
    note.textContent = 'Plays from our website.'
    note.style.cssText = 'margin: 0 0 var(--sp-4); color: var(--fg-muted); font-size: var(--text-sm)'
    box.append(note)
    panel.querySelector('h1').after(box)
  }, MAIL_LENGTH)

/** The end of the week and the chat beside it, with whole columns: the top,
 *  where the answer comes, and the foot, with what the chat can see and the
 *  box to ask in. */
const ANSWER = { x: 681, y: 56, w: 599, h: 374 }
const ASK = { x: 573, y: 355, w: 707, h: 441 }

/** What the lesson adds and books, in another surface’s own copy of the
 *  vault. */
const sameVault = (t) =>
  t.eval(async () => {
    const { todo } = await window.__jl.mod('/src/lib/todo/todo.svelte.ts')
    const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
    const task = await todo.add('Send Tom the map @friday ~1h')
    await calendar.start()
    // Without the task in hand the hour is called “Task”.
    await calendar.refresh()
    await calendar.book({ subject: { type: 'task', id: task.id }, day: '2026-12-11', startMinutes: 600, minutes: 60, select: false })
    // And the hour accepted under Needs you, so both say 3h booked.
    await calendar.book({ subject: { type: 'task', id: 'task-export' }, day: '2026-12-09', startMinutes: 960, minutes: 45, select: false })
    await calendar.refresh()
  })

export default {
  id: 'first-day',
  title: 'Your first day',
  promise: 'A few small habits, morning to night.',
  about: 'What to do on your first day: get a brief, add a task, ask a question, connect your phone, and write one line at night.',
  app: 'overview',
  symbol: 'compass',
  help: ['getting-started', 'welcome', 'home'],
  read: { '8/10': 'eight out of ten' },
  open: { section: 'overview', wait: 5000, answers: { ...NO_BIRD, ...SHARING, ...MAKING }, append: { 'mock-brief.ts': HEADLINE, 'mock-db.ts': NO_BRIEF_YET } },

  stage: async (t) => {
    await t.page.getByRole('button', { name: 'Make one now' }).waitFor()
    await ready(t, ['mail', 'calendar', 'settings', 'help'])
    // The rail opens on a new chat, as it does for somebody new.
    await t.eval(async () => {
      const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
      await agent.ensureLoaded()
      await agent.startThread()
    })
    await t.use('phone', { kind: 'phone', section: 'calendar', mobile: true })
    await t.page.getByText('Lunch with Tom').first().waitFor()
    await sameVault(t)
    // Friday by itself: the hour that was set aside, and nothing written where
    // the caption goes.
    await t.eval(async () => {
      const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
      calendar.goto('2026-12-11')
      await calendar.setView('day')
      await calendar.refresh()
    })
    await t.page.getByText('Print test').first().waitFor()
    await t.use('evening', {
      section: 'journal',
      now: '2026-12-07T21:30:00Z',
      answers: { ...NO_BIRD, ...ANSWERED, ...LOGGED },
      append: {
        'mock-brief.ts': HEADLINE,
        // Nothing written yet today, in a journal that starts on a blank page
        // as a new one does, and the habits first on Home.
        'mock-db.ts': `${DONE}
for (let i = entries.length - 1; i >= 0; i--) if (entries[i].journalId === 'j-daily' && entries[i].localDate === day(0)) entries.splice(i, 1);
delete journals.find((j) => j.id === 'j-daily').templates;`,
        'mock-boards.ts': `pages.overview.cards.sort((a, b) => (b.type === 'habitsToday') - (a.type === 'habitsToday'));`,
      },
    })
    await t.page.getByText('All entries').first().waitFor()
    await ready(t, ['overview'])
    await t.use('morning', { section: 'overview', now: '2026-12-08T08:05:00Z', answers: { ...NO_BIRD, ...ANSWERED }, append: { 'mock-db.ts': DONE } })
    await t.page.getByText('Morning brief').first().waitFor()
    await t.use('app')
    await t.settle(600)
  },

  beats: [
    {
      id: 'home',
      chapter: 'Start the day',
      say: 'Start on Home, your day on one page. For a brief today, press Make one now. In a minute or two, you know what matters, who’s waiting, and when you’re free. Read it, or press Listen.',
      film: async (t) => {
        const make = by(t, 'Make one now')
        await t.show()
        await t.look({ x: 96, y: 375, w: 580, h: 362 }, { on: 'brief', pad: 1, max: 2.25 })
        await t.click(make, { on: 'Make', settle: 500, away: { x: 700, y: 72 } })
        await t.eval(() => window.__jlBriefReady())
        await by(t, 'Read').waitFor({ timeout: 15000 })
        await t.settle(700)
        t.hide({ on: 'In' })
        await t.show({ on: 'two', fade: 6 })
        await t.look({ x: 96, y: 292, w: 800, h: 500 }, { on: 'two', pad: 1, max: 1.6 })
        await t.mark([by(t, 'Read'), by(t, 'Listen')], { on: 'Read', for: 2 })
      },
    },
    {
      id: 'needs',
      say: 'What Jatayu suggests waits under Needs you. The check says yes. The cross says no, not now, or never again. Nothing happens until you answer.',
      film: async (t) => {
        // As far as the cross’s menu reaches.
        await t.look({ x: 90, y: 80, w: 770, h: 481 }, { on: 0, pad: 1, max: 1.7 })
        // The second suggestion: an hour on Wednesday to export the cover.
        const wait = t.page.locator('section[aria-label="Needs you"]')
        await t.click(wait.getByRole('button', { name: 'Accept suggestion' }).nth(1), { on: 'check' })
        await t.click(wait.getByRole('button', { name: 'Dismiss suggestion' }).first(), { on: 'cross', settle: 400 })
        await t.click(t.page.getByRole('menuitem', { name: 'Not now' }), { on: 'now', settle: 900, away: { x: 700, y: 72 } })
        await t.look(null, { on: 'until' })
      },
    },
    {
      id: 'mail',
      say: 'If Jatayu sorts your mail, the people waiting for you are at the top. Answer them first.',
      film: async (t) => {
        await t.click(appIcon(t, 'Mail'), { on: 'sorts', settle: 1200, away: { x: 1000, y: 60 } })
        t.hide({ on: 'people' })
        await t.look({ x: 88, y: 48, w: 620, h: 387 }, { on: 'people', pad: 1, max: 2.1 })
        await t.mark([thread('th-cover'), thread('th-stall')], { on: 'top', for: 2.4 })
      },
    },
    {
      id: 'bar',
      chapter: 'Catch it while you think of it',
      say: 'When something comes to mind, press Ctrl+K and type it. An at sign gives it a day, a tilde says how long. Then choose Add a task.',
      film: async (t) => {
        await t.look(null, { on: 0 })
        await t.press('Control+k', { keys: ['Ctrl', 'K'], on: 'Ctrl+K' })
        await t.look({ x: 440, y: 0, w: 480, h: 300 }, { on: 'type', pad: 1, max: 2.6 })
        t.words('On a Mac, press ⌘ in place of Ctrl', { on: 'it', for: 2.5 })
        await t.type('Send Tom the map', { on: 'type', cps: 20 })
        await t.type(' @friday', { on: 'sign', cps: 12 })
        await t.type(' ~1h', { on: 'tilde', cps: 8 })
        await t.click(t.page.getByRole('option', { name: /^Add a task/ }), { on: 'Add', settle: 700 })
        await t.look(null, { on: 'end', dur: 18 })
      },
    },
    {
      id: 'ask',
      chapter: 'Ask about what you see',
      say: 'And when will you do it? Open Calendar, press A, and ask. Jatayu sees what’s on your screen, finds a free hour on Friday, and sets it aside.',
      film: async (t) => {
        const task = t.page.getByText('Send Tom the map').first()
        await t.click(appIcon(t, 'Calendar'), {
          // As “Open” begins, so the week is up by “Calendar”.
          on: 1.35,
          then: async () => {
            await t.page.getByText('Dentist').first().waitFor()
            await t.eval(async () => {
              const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
              const { sidebar } = await window.__jl.mod('/src/lib/shell/sidebar.svelte.ts')
              calendar.setRailFolded(true)
              if (!sidebar.folded('calendar')) sidebar.toggle('calendar')
              await calendar.refresh()
            })
            await task.waitFor()
            await t.page.mouse.move(700, 60)
          },
          settle: 1500,
        })
        t.hide({ on: 'Calendar' })
        // The new task under Friday, and the clear hours below it.
        await t.look({ x: 625, y: 48, w: 655, h: 409 }, { on: 'Calendar', pad: 1, max: 2, dur: 18 })
        await t.mark(task, { on: 'Calendar>', for: 0.5 })
        await t.press('a', { label: 'Ask Jatayu', on: 'A', settle: 1200 })
        await t.look(ASK, { pad: 1, max: 2.2, dur: 20 })
        await t.type('Find an hour for Tom’s map', { target: t.page.getByPlaceholder(/Ask or tell/), on: 'ask>', cps: 34 })
        await t.mark(t.page.locator('button.seen'), { on: 'your', for: 1 })
        await t.expectTurn({ title: 'An hour for Tom’s map' })
        await t.change(async () => {
          await t.page.keyboard.press('Enter')
          await t.page.waitForFunction(() => window.__jlTurns?.now)
        }, { on: 'screen>' })
        await t.look(ANSWER, { on: 'screen>', pad: 1, max: 2.2, dur: 22 })
        await t.turn([{ tool: 'create_time_block', args: { date: '2026-12-11', start_time: '10:00', end_time: '11:00' }, summary: 'created time block Send Tom the map on 2026-12-11', took: 0.4 }], { on: 'finds', end: false })
        await t.change(async () => {
          await t.eval(async () => {
            const { calendar } = await window.__jl.mod('/src/lib/calendar/calendar.svelte.ts')
            const task = calendar.openTasks.find((x) => x.title === 'Send Tom the map')
            await calendar.book({ subject: { type: 'task', id: task.id }, day: '2026-12-11', startMinutes: 600, minutes: 60, select: false })
          })
        }, { on: 'Friday' })
        await t.turn(['Friday is clear from 9:45 until 2. I set aside **10 to 11** for the map, after the dentist.'], { fps: 16 })
      },
    },
    {
      id: 'private',
      say: 'To answer, Jatayu sends your AI provider the question, what’s on screen, and whatever it knows or looks up. Click this line to leave the screen out. Your mail, tasks and notes are kept in an encrypted vault on your computer.',
      film: async (t) => {
        const seen = t.page.locator('button.seen')
        await t.mark(t.page.getByText('Find an hour for Tom’s map').last(), { on: 'question', for: 1 })
        // What is on screen is all of it; then the line that says so.
        await t.look(null, { on: 'screen' })
        await t.look(ASK, { on: 'up', pad: 1, max: 2.2, dur: 26 })
        await t.click(seen, { on: 'line', settle: 400, at: { x: 0.94, y: 0.8 } })
        t.hide({ on: 'your#2' })
        await t.look(null, { on: 'your#2', dur: 22 })
        await t.mark([appIcon(t, 'Notes'), appIcon(t, 'Mail')], { on: 'tasks', for: 2.4 })
      },
    },
    {
      id: 'help',
      chapter: 'Find help',
      say: 'Stuck? The question mark at the top right explains the page you’re on. Many have a short video, like this one.',
      film: async (t) => {
        await t.eval(async () => {
          const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
          if (agent.open) await agent.toggle()
        })
        await go(t, 'mail', thread('th-cover'))
        await t.settle(600)
        await t.show({ on: 0 })
        await t.look({ x: 708, y: 11, w: 572, h: 357 }, { on: 0, pad: 1, max: 2.3 })
        await t.click(by(t, 'Help').first(), {
          on: 'question',
          then: async () => {
            await t.page.getByPlaceholder('Search help').waitFor()
            await videoCard(t)
          },
          settle: 500,
        })
        await t.mark('#jl-video', { on: 'short', for: 2 })
      },
    },
    {
      id: 'phone',
      chapter: 'Open it on your phone',
      // Until the line about Tailscale has been read.
      pause: 1,
      say: 'Your phone can open the same vault. In Settings, open Devices, turn on the first switch, and press Add a phone or computer. Scan the code with the Jatayu app. At home, it works while your computer is on.',
      film: async (t) => {
        await t.eval(async () => {
          ;(await window.__jl.mod('/src/lib/help/help.svelte.ts')).help.close()
          ;(await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.openSettings('devices')
        })
        await t.page.getByText('Let other computers use this vault').waitFor()
        const tab = t.page.locator('nav, aside, [role=tablist]').getByText('Devices', { exact: true }).last()
        await tab.evaluate((el) => el.scrollIntoView({ block: 'center' }))
        t.hide()
        await t.settle(700)
        await t.look(null, { on: 0, dur: 14 })
        await t.show({ on: 0 })
        await t.mark(by(t, 'Settings').first(), { on: 'Settings', for: 0.9 })
        await t.mark(tab, { on: 'Devices', for: 1.2 })
        await t.look({ x: 338, y: 50, w: 920, h: 575 }, { on: 'turn', pad: 1, max: 1.6 })
        await t.click(t.page.getByRole('switch', { name: /Let other computers/ }), { on: 'switch' })
        await t.click(t.page.getByRole('button', { name: /Add a phone or computer/ }), { on: 'Add', settle: 500, away: { x: 1000, y: 560 } })
        t.hide()
        // All of the sentence beside the code, and the gap under the switches
        // where the caption goes.
        await t.look({ x: 364, y: 60, w: 880, h: 550 }, { on: 'scan', pad: 1, max: 2.4 })
        t.words('On the phone: Connect to my computer, scan, then your password', { on: 'Scan', for: 3 })
        await t.mark(t.page.locator('.invite svg').first(), { on: 'code', for: 1.6 })
        await t.use('phone')
        await t.settle(500)
        await t.show({ on: 'it' })
        t.words('Away from home: Tailscale on both, before you connect', { on: 'works', for: 3 })
      },
    },
    {
      id: 'evening',
      chapter: 'End the day',
      say: 'In the evening, open Journal, press T, and write one line.',
      film: async (t) => {
        await t.use('evening')
        await t.settle(300)
        t.hide()
        await t.show()
        await t.mark(appIcon(t, 'Journal'), { on: 'Journal', for: 0.9 })
        await t.press('t', { label: 'Today’s entry', on: 'T', settle: 1200 })
        const page = t.page.locator('.ProseMirror').first()
        await t.look({ x: 695, y: 51, w: 585, h: 366 }, { on: 'and', pad: 1, max: 2.2 })
        await t.type('Lunch with Tom, and the rain stopped.', { target: page, on: 'one', cps: 36 })
        await t.hold(0.5)
      },
    },
    {
      id: 'habit',
      pause: 0.9,
      say: 'The same bar logs how you feel. On Home, press Ctrl+K, type mood 8/10, then Enter.',
      film: async (t) => {
        await go(t, 'overview', 'text=Today’s habits')
        await t.settle(700)
        await t.look(null, { on: 0, dur: 14 })
        await t.show({ on: 'On' })
        await t.press('Control+k', { keys: ['Ctrl', 'K'], on: 'Ctrl+K' })
        await t.look({ x: 290, y: 0, w: 740, h: 462 }, { on: 'type', pad: 1, max: 2 })
        await t.type('Mood', { on: 'mood', cps: 14 })
        await t.type(' 8/10', { on: '8/10', cps: 9 })
        const mood = t.page.locator('.habit').filter({ hasText: 'Mood' })
        await t.press('Enter', {
          on: 'Enter',
          do: async () => {
            await t.page.keyboard.press('Enter')
            await t.page.waitForFunction(() => window.__jlLogged)
            // Home reads again what was logged, and the ring takes its color.
            await t.page.locator('.habit.on').filter({ hasText: 'Mood' }).waitFor()
          },
        })
        // The ring alone: the number beside the name is the streak, not the 8.
        await t.mark(mood.locator('.ring'), { on: 'end', for: 1.2, pad: 8 })
      },
    },
    {
      id: 'tonight',
      pause: 1.1,
      say: 'Tonight, leave Jatayu running and unlocked. Closing the window doesn’t quit it, and your brief is ready in the morning.',
      film: async (t) => {
        await t.look({ x: 775, y: 0, w: 505, h: 316 }, { on: 'leave', pad: 1, max: 2.6 })
        // Gone again before the morning comes up under it.
        t.words('Computer asleep at 7:30? The brief is written when it wakes, until 11:30', { on: 'running', for: 3 })
        await t.point(by(t, 'Close').first(), { on: 'Closing' })
        await t.use('morning')
        await t.show({ on: 'brief' })
        await t.look({ x: 96, y: 96, w: 800, h: 500 }, { on: 'ready', pad: 1, max: 1.6 })
      },
    },
    {
      id: 'recap',
      say: 'So today, add one task, ask one question, and connect your phone. Tomorrow starts with your brief.',
      recap: [
        { text: 'Press Ctrl+K and add one task', on: 'add' },
        { text: 'Press A and ask one question', on: 'ask' },
        { text: 'Connect your phone', on: 'connect' },
      ],
    },
  ],
}

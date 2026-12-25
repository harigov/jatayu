// Health: a tired morning, and everything it takes to be able to ask why.

import { NEW_REPORT, PHOTOS, staging } from '../capture/scenes/lesson-health.mjs'

const AWAY = { x: 640, y: 24 }
const by = (t, name) => t.page.getByRole('button', { name, exact: true }).first()
/** The camera is there at once, for a screen that is new all over. After a
 *  click it takes the end of the click's own word, so that the two come together. */
const cut = async (t, target, on, o = {}) =>
  t.push({ kind: 'cam', rect: target ? await t.rect(target) : null, pad: 1, max: o.max ?? 2, on, dur: 2 })
const store = (t, fn, arg) => t.eval(async ([fn, arg]) => {
  const { health } = await window.__jl.mod('/src/lib/health/health.svelte.ts')
  return new Function('health', 'arg', `return (${fn})(health, arg)`)(health, arg)
}, [String(fn), arg])
const view = async (t, name) => {
  await store(t, (health, name) => health.setView(name), name)
  await t.settle(900)
}
const chat = (t, fn) => t.eval(async (fn) => {
  const { agent } = await window.__jl.mod('/src/lib/assistant/agent.svelte.ts')
  return new Function('agent', `return (${fn})(agent)`)(agent)
}, String(fn))
const clock = async (t, hm) => {
  await t.page.context().clock.setFixedTime(new Date(`2026-12-11T${hm}:00Z`))
  await t.wait(1300)
  // What the top bar counts down to is read once a minute.
  await t.eval(async () => (await window.__jl.mod('/src/lib/shell/glance.svelte.ts')).glance.refresh())
}
const top = (t, sel = null) => t.eval((sel) => {
  const box = document.querySelector('.today.scroll')
  const el = sel && document.querySelector(sel)
  box.scrollTop = el ? box.scrollTop + el.getBoundingClientRect().top - box.getBoundingClientRect().top - 8 : 0
}, sel)
/** Press a thing that asks for a file, and give it one. */
const give = async (t, target, file, o = {}) => {
  const asked = t.page.waitForEvent('filechooser')
  await t.click(target, { ...o, away: AWAY, then: async () => {
    await (await asked).setFiles(file)
    await o.then?.()
  } })
}
/** A PDF held over Records, and let go. */
const drag = (t, type) => t.eval(([type, name]) => {
  const d = new DataTransfer()
  d.items.add(new File([new Uint8Array(182_000)], name, { type: 'application/pdf' }))
  document.querySelector('.records > .body').dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: d }))
}, [type, NEW_REPORT])
/** What `log_meal` keeps: a meal, by the day and the time it was eaten. */
const meal = (t, at, slot, items) => store(t, async (health, [at, slot, items]) => {
  const now = new Date().toISOString()
  await health.saveMeal({
    id: `meal-${slot}-lesson`, at, offsetMin: 0, slot, name: '', photo: null, note: '', createdAt: now, updatedAt: now,
    items: items.map(([name, amount, unit, grams, kcal, proteinG, carbsG, fatG, extra]) => ({ foodId: null, name, amount, unit, grams, estimated: true, nutrients: { kcal, proteinG, carbsG, fatG, extra: extra ?? {} } })),
  })
}, [at, slot, items])

/** A step of the answer that takes no picture of its own. */
const step = async (t, name, summary) => {
  await t.page.waitForFunction(() => window.__jlTurns?.now, null, { timeout: 8000 })
  await t.eval(([name, summary]) => {
    const { onEvent } = window.__jlTurns.now
    onEvent({ type: 'toolStarted', callId: name, name, arguments: {} })
    onEvent({ type: 'toolFinished', callId: name, name, ok: true, summary })
  }, [name, summary])
  await t.wait(200)
}

/** The page behind the answer, scrolled so that no figure is cut in half. */
const sleepTo = async (t, y) => {
  await t.eval((y) => { document.querySelector('.sleep.scroll').scrollTop = y }, y)
  await t.settle(400)
}

/** Where the camera goes, in CSS pixels. */
const SOURCES = { x: 350, y: 74, w: 906, h: 566 }
const BODY = { x: 350, y: 222, w: 922, h: 576 }
/** From Sam's phone down to the export's button, once the page is scrolled. */
const IMPORT = { x: 328, y: 100, w: 952, h: 595 }

/** Between two beats: as long as the voice leaves between two sentences, and
 *  no longer, or the lesson would be over its length. */
const BREATH = -0.13
/** What scrolls in Settings → Health. */
const settingsPane = (t) => t.page.locator('.pane.scroll').filter({ has: t.page.getByRole('button', { name: /export\.zip/ }) })

export default {
  id: 'health',
  title: 'Health',
  promise: 'Find out why you’re tired.',
  about: 'Put sleep, workouts, food and photos on one page, log a meal by saying it, and ask what’s behind a tired week.',
  app: 'health',
  symbol: 'heart-pulse',
  help: ['health'],
  open: { section: 'health', ...staging },

  stage: async (t) => {
    await t.page.emulateMedia({ reducedMotion: 'reduce' })
    // The clock goes from breakfast to lunch, and nobody's away meanwhile.
    await t.eval(async () => { (await window.__jl.mod('/src/lib/state.svelte.ts')).app.status.autoLockSeconds = 0 })
    await chat(t, async (agent) => {
      await agent.startThread()
      if (agent.open) await agent.toggle()
    })
    await t.page.mouse.move(AWAY.x, AWAY.y)
    await t.wait(800)
  },

  beats: [
    {
      id: 'page',
      pause: BREATH,
      chapter: 'See how you are',
      say: 'You wake up tired, and can’t say why. Health puts sleep, workouts and food on one page. Readiness compares today with your last thirty days. It’s a rough guide, not a medical device.',
      film: async (t) => {
        await t.show()
        // Up to what was eaten, and no half of a mood beside it.
        await t.look({ x: 349, y: 104, w: 584, h: 365 }, { on: 'sleep', pad: 1, max: 2.2 })
        await t.click(t.page.locator('.lenses').first().getByText('Readiness', { exact: true }), { on: 'Readiness', settle: 1500, away: AWAY })
        t.hide()
        await t.look({ x: 352, y: 386, w: 620, h: 387 }, { on: 'compares', pad: 1, max: 2.1, dur: 24 })
        await t.mark({ x: 386, y: 546, w: 224, h: 98 }, { on: 'last', for: 2 })
      },
    },
    {
      id: 'sources',
      say: 'It only knows what it’s sent. In Jatayu on your phone, open Settings, then Health, and press Connect.',
      film: async (t) => {
        // The whole phone sentence is about the phone, so nothing moves here
        // until it is over. The caption is on the dark below the figures.
        await t.look({ x: 0, y: 152, w: 980, h: 612.5 }, { on: 0.4, pad: 1, max: 2.1, dur: 24 })
        t.words('In Jatayu on your phone: Settings → Health → Connect', { on: 'In', for: 4.8 })
        // Half a second after “Connect”: the pointer sets off as the word ends.
        await t.click(by(t, 'Health settings'), { on: 7.75, settle: 1500, away: AWAY, fade: 2 })
        t.hide()
        await cut(t, SOURCES, 7.75)
      },
    },
    {
      id: 'older',
      pause: BREATH,
      say: 'An iPhone’s older data comes in here, and so can some glucose sensors.',
      film: async (t) => {
        // Not `mark`, which takes a picture first when a pixel has changed: the
        // ring has to be gone before the page moves.
        t.push({ kind: 'mark', rect: await t.rect({ x: 380, y: 243, w: 350, h: 62 }), pad: 6, on: -0.2, for: 0.8 })
        // Down to the export, with Sam's phone still in sight.
        t.push({ kind: 'cam', rect: await t.rect(IMPORT), pad: 1, max: 2, on: 'older', dur: 22 })
        await t.scroll(settingsPane(t), 126, { on: 'older', frames: 20 })
        await t.mark(by(t, 'Choose export.zip…'), { on: 'comes', for: 1.7 })
      },
    },
    {
      id: 'prefer',
      pause: BREATH,
      say: 'If two devices count the same steps, the higher one here wins. Move your watch up.',
      film: async (t) => {
        t.push({ kind: 'cam', rect: await t.rect(SOURCES), pad: 1, max: 2, on: 0.1, dur: 22 })
        await t.scroll(settingsPane(t), -126, { on: 0.1, frames: 20 })
        await t.mark({ x: 372, y: 517, w: 378, h: 18 }, { on: 'same', for: 1.1 })
        await t.mark({ x: 374, y: 550, w: 860, h: 42 }, { on: 'here', for: 1.1, pad: 0 })
        await t.click(by(t, 'Move Sam’s watch up'), { on: 'move', settle: 500, away: AWAY })
        t.hide({ on: 'up' })
      },
    },
    {
      id: 'body',
      pause: BREATH,
      chapter: 'Train what’s rested',
      say: 'What can you train today? In Training, red is tired, and amber is recovering. Click your arm: it’s fresh.',
      film: async (t) => {
        await t.eval(async () => (await window.__jl.mod('/src/lib/ui/panels.svelte.ts')).panels.closeSettings())
        await top(t)
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.settle(900)
        await t.show({ on: 0, fade: 2 })
        await cut(t, null, 0)
        await t.click(by(t, 'Training'), { on: 'In', settle: 1500, away: AWAY })
        t.hide()
        await t.look(BODY, { on: 'Training', pad: 1, dur: 14 })
        await t.mark({ x: 397, y: 442, w: 230, h: 19 }, { on: 'red', for: 1.1 })
        await t.mark({ x: 397, y: 467, w: 230, h: 19 }, { on: 'amber', for: 1.3 })
        await t.look({ x: 690, y: 228, w: 541, h: 338 }, { on: 'Click', pad: 1, max: 2.4, dur: 20 })
        await t.click({ x: 738, y: 368, w: 8, h: 8 }, { on: 'arm', settle: 1000, away: AWAY })
        t.hide()
        await t.mark({ x: 984, y: 254, w: 224, h: 64 }, { on: 'it’s', for: 1.4 })
      },
    },
    {
      id: 'workout',
      pause: BREATH,
      say: 'Press Start workout, and pick a saved one. You see what you lifted last time. Check off a set, and the rest timer starts. Finish shows your bests, and can save the workout for next time.',
      film: async (t) => {
        await t.look({ x: 337, y: 86, w: 640, h: 400 }, { on: 0, pad: 1, dur: 14 })
        await t.click(by(t, 'Start workout'), { on: 'Start', settle: 700 })
        await cut(t, { x: 240, y: 160, w: 800, h: 500 }, 'Start')
        await t.click(t.page.locator('button.chip, button').filter({ hasText: /^\s*Arms and back\s*$/ }).last(), { on: 'saved', settle: 700, away: AWAY })
        t.hide()
        await cut(t, { x: 240, y: 80, w: 800, h: 500 }, 'saved')
        await t.mark({ x: 281, y: 165, w: 257, h: 16 }, { on: 'what', for: 0.8 })
        // A little more than last time, which is the best that Finish shows.
        const weight = t.page.getByLabel('Weight for One-Arm Dumbbell Row, set 1')
        await t.click(weight, { on: 'last>', settle: 200, at: { x: 0.78, y: 0.6 }, then: () => weight.selectText() })
        await t.frames(2, (i) => t.page.keyboard.type('14'[i]), { on: 'time>', fps: 8, sound: 'type' })
        await t.click(t.page.getByLabel('Mark One-Arm Dumbbell Row set 1 done'), { on: 'set', settle: 500, away: AWAY })
        t.hide()
        await t.later(4)
        await t.mark({ x: 281, y: 116, w: 718, h: 45 }, { on: 'and#2', for: 0.8 })
        // The rest of it, twenty-five minutes later.
        for (const [i, row] of ['One-Arm Dumbbell Row', 'Pushups', 'Side Lateral Raise'].entries()) {
          for (let n = i ? 1 : 2; n <= 3; n++) {
            await clock(t, `08:${String(20 + i * 8 + n * 2).padStart(2, '0')}`)
            await t.page.getByLabel(`Mark ${row} set ${n} done`).click()
          }
        }
        await clock(t, '08:43')
        await t.show({ on: 'starts', fade: 2 })
        await cut(t, { x: 240, y: 292, w: 800, h: 500 }, 'starts')
        await t.click(by(t, 'Finish'), { on: 'Finish', settle: 900, away: AWAY })
        t.hide()
        // Closer than the button behind it, which still says “Resume workout”.
        await cut(t, { x: 353, y: 150, w: 573, h: 358 }, 'Finish>', { max: 2.3 })
        await t.mark({ x: 373, y: 349, w: 440, h: 52 }, { on: 'shows', for: 1 })
        await t.look({ x: 353, y: 296, w: 573, h: 358 }, { on: 'and#3', pad: 1, max: 2.3, dur: 20 })
        await t.mark(by(t, 'Save for next time'), { on: 'workout#2', for: 1.4 })
      },
    },
    {
      id: 'say',
      pause: BREATH,
      chapter: 'Say what you ate',
      say: 'Food is where most people give up. Press A, and type or say it like you’d tell a friend. Jatayu logs it without asking, even yesterday’s coffee.',
      film: async (t) => {
        await t.page.keyboard.press('Escape')
        await clock(t, '08:52')
        await view(t, 'today')
        await top(t)
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.settle(1200)
        await t.show({ on: 0, fade: 2 })
        await cut(t, { x: 345, y: 100, w: 920, h: 575 }, 0)
        await t.mark({ x: 806, y: 190, w: 134, h: 88 }, { on: 'where', for: 1.6 })
        await t.press('a', { label: 'Ask Jatayu', on: 'A', settle: 1200, do: async () => {
          await t.page.keyboard.press('a')
          await t.page.locator('.seen').waitFor({ timeout: 30000 })
          await t.wait(2500)
        } })
        await cut(t, null, 'A')
        // Once the key's cap has gone from over the box.
        await t.look({ x: 685, y: 428.1, w: 595, h: 371.9 }, { on: 'or', pad: 1, max: 2.2, dur: 16 })
        await t.expectTurn({ title: 'Breakfast, and a coffee' })
        await t.type('Log two eggs and toast, and a coffee at 4 yesterday', { target: t.page.getByPlaceholder(/Ask or tell/), on: 'it', cps: 36, every: 3 })
        t.push({ kind: 'cam', rect: await t.rect({ x: 340, y: 48, w: 940, h: 588 }), pad: 1, max: 2, dur: 16 })
        await t.page.keyboard.press('Enter')
        await t.settle(300)
        await t.show({ fade: 3 })
        await t.turn([{ tool: 'log_meal', args: { slot: 'breakfast' }, summary: 'logged meal breakfast at 08:52', took: 0 }], { on: 'logs', end: false })
        await meal(t, '2026-12-11T08:52:00Z', 'breakfast', [['Eggs', 2, 'eggs', 100, 156, 13, 1, 11], ['Toast', 1, 'slice', 40, 106, 4, 20, 1]])
        await t.settle(700)
        await t.show()
        await t.turn([{ tool: 'log_meal', args: { slot: 'snack' }, summary: 'logged meal snack at 16:00', took: 0 }], { on: 'asking', end: false })
        await meal(t, '2026-12-10T16:00:00Z', 'snack', [['Coffee', 1, 'cup', 200, 2, 0, 0, 0, { caffeine_mg: 80 }]])
        await t.turn(['Logged both: **two eggs and toast** this morning, and **a coffee** yesterday at 4.\n\nThe amounts are my estimates. Open a meal in Nutrition to correct them.'], { on: 'even', words: 7, fps: 10 })
      },
    },
    {
      id: 'photo',
      pause: BREATH,
      say: 'In Nutrition, press C to start from a photo. The amounts are guesses, marked Estimated, until you check them.',
      film: async (t) => {
        await chat(t, (agent) => agent.open && agent.toggle())
        await clock(t, '13:10')
        await t.eval(() => window.__hl.afternoon())
        await view(t, 'nutrition')
        await t.settle(700)
        await t.show({ on: 0, fade: 2 })
        await cut(t, { x: 340, y: 48, w: 940, h: 588 }, 0)
        await t.press('c', { label: 'Log a meal', on: 'C', settle: 700 })
        await cut(t, { x: 350, y: 210, w: 580, h: 362.5 }, 'C', { max: 2.3 })
        await give(t, by(t, 'From a photo'), PHOTOS.lunch, { on: 'photo', settle: 1500, then: () => t.page.getByText('mark as checked').first().waitFor() })
        t.hide()
        await cut(t, { x: 340, y: 236, w: 600, h: 375 })
        const first = t.page.getByRole('button', { name: /mark as checked/ }).first()
        await t.mark(first, { on: 'marked', for: 1 })
        await t.click(first, { on: 'check', settle: 500, fade: 2 })
        t.hide({ on: 'them' })
      },
    },
    {
      id: 'checkin',
      pause: BREATH,
      chapter: 'See what changes',
      say: 'Some changes are too slow to see. Once a month, press Add photos. They’re encrypted. They go to your AI provider only when you press Read my photos.',
      film: async (t) => {
        await by(t, 'Save').click()
        await t.settle(900)
        await view(t, 'today')
        await top(t, '.body-card')
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.settle(1200)
        await t.show({ on: 0, fade: 2 })
        await cut(t, { x: 345, y: 96, w: 920, h: 575 }, 0)
        await t.look({ x: 690, y: 96, w: 575, h: 359 }, { on: 'Once', pad: 1, max: 2.3, dur: 26 })
        await t.click(by(t, 'Add photos'), { on: 'Add', settle: 700 })
        await cut(t, { x: 320, y: 134, w: 640, h: 400 }, 'Add')
        await give(t, t.page.getByLabel('Add Front photo'), PHOTOS.front, { settle: 500 })
        await give(t, t.page.getByLabel('Add Side photo'), PHOTOS.side, { settle: 500 })
        await t.look({ x: 320, y: 282, w: 640, h: 400 }, { on: 'only', pad: 1, dur: 18 })
        await t.click(by(t, 'Read my photos'), { on: 'Read', settle: 1500, away: AWAY, then: () => t.page.locator('#hc-fat').waitFor() })
        t.hide()
        await cut(t, { x: 320, y: 209, w: 640, h: 400 }, 'Read')
      },
    },
    {
      id: 'growth',
      pause: BREATH,
      say: 'Jatayu makes an estimate. Correct it, and save. Growth compares the months, in numbers and pictures.',
      film: async (t) => {
        await t.mark(t.page.locator('.fat .estimated'), { on: 'makes', for: 0.9 })
        await t.page.locator('#hc-fat').fill('')
        await t.type('23', { target: '#hc-fat', on: 'Correct', every: 1, cps: 8 })
        await t.click(t.page.getByRole('dialog').getByRole('button', { name: 'Save', exact: true }), { on: 'save', settle: 2200, away: AWAY, then: () => t.page.getByRole('button', { name: 'Compare photos' }).waitFor() })
        t.hide()
        await cut(t, { x: 345, y: 96, w: 920, h: 575 }, 'save>')
        await t.mark({ x: 384, y: 246, w: 232, h: 40 }, { on: 'compares', for: 1.1 })
        await t.click(by(t, 'Compare photos'), { on: 'numbers>', settle: 1200, away: AWAY })
        t.hide()
        await cut(t, { x: 330, y: 141, w: 800, h: 500 }, 'numbers>')
      },
    },
    {
      id: 'lab',
      pause: BREATH,
      say: 'Got a lab report? Drop it on Records, press Add, then Read results. Check each number against the page, and save. Each test gets its own chart.',
      film: async (t) => {
        await t.page.keyboard.press('Escape')
        await view(t, 'records')
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.settle(500)
        await t.show({ on: 0, fade: 2 })
        await cut(t, { x: 332, y: 48, w: 948, h: 592.5 }, 0)
        // Chrome's first pictures of a dashed line this long have pieces of it
        // all over the page, so they are thrown away until the part of the page
        // with nothing on it is empty: a plain color makes a very small file.
        const empty = () => t.page.screenshot({ clip: { x: 620, y: 130, width: 560, height: 580 } })
        const plain = (await empty()).length
        await drag(t, 'dragover')
        await t.settle(900)
        for (let n = 0; (await empty()).length > plain * 1.1; n++) {
          if (n === 20) throw new Error('the line round Records is still in pieces')
          await t.wait(300)
        }
        await t.show({ on: 'Drop' })
        await drag(t, 'drop')
        await t.settle(700)
        await t.show({ on: 'Records' })
        await t.click(t.page.locator('form.add').getByRole('button', { name: 'Add', exact: true }), { on: 'Add', settle: 2500, away: AWAY, fade: 2 })
        await t.point(by(t, 'Read results'), { settle: 700 })
        await t.click(by(t, 'Read results'), { on: 'results', settle: 1800, away: AWAY, fade: 2, then: () => t.page.getByText('Results to check').waitFor() })
        t.hide()
        // The first result and its line on the page, large enough to compare.
        await cut(t, { x: 362, y: 294, w: 656, h: 410 }, 'results')
        await t.mark(t.page.getByRole('region', { name: 'Results to check' }).locator('input').nth(1), { on: 'each', for: 0.86, pad: 2 })
        await t.mark({ x: 524, y: 376, w: 82, h: 16 }, { on: 'number', for: 0.63 })
        await t.look({ x: 336, y: 212, w: 930, h: 581 }, { on: 'page', pad: 1, dur: 12 })
        await t.reveal(by(t, 'Save results'), { on: 'page', to: 'center', frames: 10 })
        await t.click(by(t, 'Save results'), { on: 'save', settle: 900, away: AWAY })
        t.hide({ on: 'save>' })
        await t.later(8)
        await by(t, 'Records').click()
        await t.settle(500)
        // Where the charts are: Records, Lab results, and a press on a test.
        await t.page.getByText(/^\s*Lab results/).first().click()
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await t.settle(900)
        await t.show({ on: 'Each#2', fade: 2 })
        await cut(t, { x: 332, y: 48, w: 948, h: 592.5 }, 'Each#2')
        await t.click(t.page.getByText('VO2 max').first(), { on: 'its', settle: 1200, away: AWAY, fade: 2 })
        t.hide()
        await cut(t, { x: 344, y: 148, w: 920, h: 575 }, 'its')
      },
    },
    {
      id: 'ask',
      pause: BREATH,
      chapter: 'Ask why',
      say: 'Now, that tired morning. “Why am I so tired this week?” Four short nights, each after a late coffee, like yesterday’s. What Jatayu reads goes to your AI provider. It finds the pattern, but doesn’t diagnose.',
      film: async (t) => {
        await t.later(20)
        await chat(t, (agent) => agent.startThread())
        await view(t, 'sleep')
        await t.page.mouse.move(AWAY.x, AWAY.y)
        await chat(t, (agent) => agent.open || agent.toggle())
        await t.wait(1500)
        await sleepTo(t, 14)
        await t.show({ on: 0, fade: 2 })
        await cut(t, null, 0)
        // From here to the edge are four whole nights and the word “Awake”.
        await t.look({ x: 581.3, y: 363.3, w: 698.7, h: 436.7 }, { on: 0.6, pad: 1, dur: 20 })
        await t.expectTurn({ title: 'Why am I so tired this week?' })
        await t.type('Why am I so tired this week?', { target: t.page.getByPlaceholder(/Ask or tell/), on: 'Why', cps: 20, every: 2 })
        await t.page.keyboard.press('Enter')
        await t.settle(300)
        // The steps' own names read badly (“Sleeped report”), so they come and go
        // unseen and the camera stays below them for the answer, beside the week.
        await step(t, 'sleep_report', '7 nights')
        await step(t, 'health_insights', '1 result')
        await sleepTo(t, 181)
        await t.show({ on: 'Four', fade: 3 })
        await cut(t, { x: 358.4, y: 224, w: 921.6, h: 576 }, 'Four')
        await t.mark({ x: 608, y: 270, w: 240, h: 151 }, { on: 'short', for: 2.4 })
        await t.turn(['You’ve had **four short nights**, about 5 h 20 min each. You usually get over 7 hours.\n\nEach came after **a coffee past 2 pm**. After the 9 days you had one, your sleep score tended to be 24% lower than after the other 51.\n\nThat’s a pattern, not a cause, and I can’t diagnose. Want to try next week without it?'], { on: 'short', words: 3, fps: 10 })
        // The four nights and the whole answer.
        await t.look({ x: 581.3, y: 220, w: 698.7, h: 436.7 }, { on: 'like', pad: 1, dur: 20 })
        await t.mark(t.page.getByText(/Each came after/).last(), { on: 'finds', for: 1.1 })
        await t.mark(t.page.getByText(/not a cause/).last(), { on: 'doesn’t', for: 1.8 })
      },
    },
    {
      id: 'recap',
      say: 'Today, connect your phone, and say what you ate. Next time you wake up tired, ask why.',
      recap: [
        { text: 'Connect your phone', on: 'connect' },
        { text: 'Press A and say what you ate', on: 'say' },
        { text: 'Ask why you’re tired', on: 'ask' },
      ],
    },
  ],
}

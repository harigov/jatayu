// The health scene: Wednesday 9 December. The last set of Workout A on the
// phone, the end page and Finish, then Health's Body card on the computer
// before and after that workout.
//
//   node capture/scenes/health-workout.mjs [phone] [desk]   (both if none)
//
// `desk` uses the workout the `phone` part logged (workout.json).

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { SHOTS, settle } from '../lib.mjs'
import { closeMobile, openPhone, statusBar } from './mobile-stage.mjs'
import { closeRoll, openStaged } from './rollcall-stage.mjs'

const OUT = join(SHOTS, 'health')
const LOGGED = join(OUT, 'workout.json')
const parts = process.argv.slice(2)
const want = (p) => !parts.length || parts.includes(p)
mkdirSync(OUT, { recursive: true })

const LIBRARY = {
  Squat: 'Barbell_Squat',
  'Bench press': 'Barbell_Bench_Press_-_Medium_Grip',
  'Barbell row': 'Bent_Over_Barbell_Row',
}

const sessionsDo = (page, fn, arg) =>
  page.evaluate(async ([fn, arg]) => {
    const { sessions } = await window.__jl.mod('/src/lib/sessions/sessions.svelte.ts')
    return new Function('sessions', 'arg', `return (${fn})(sessions, arg)`)(sessions, arg)
  }, [fn.toString(), arg])

async function phone() {
  // The panel is all but opaque: the page behind would show through as faint noise.
  const css = `[data-phone] .panel { background: rgb(45, 48, 84) !important; }
    .tooltip, .toast { display: none !important; }`
  const o = await openPhone({ day: '2026-12-09T06:58:00Z', ticking: true, stage: { sessions: true }, section: 'todo', css })
  const p = o.page
  // Squat goes last, so that the workout ends on it.
  await p.evaluate(async () => {
    const db = await window.__jl.mod('/src/lib/mock/mock-db.ts')
    const t = db.tasks.find((t) => t.id === 't-sess-workout')
    const [squat, bench, row] = t.session.items
    t.session.items = [bench, row, squat]
    t.dueTime = '06:55:00'
  })
  // Where the phone is left once the session closes: the sessions in Tasks.
  await p.evaluate(async () => {
    const { openSessionsPage } = await window.__jl.mod('/src/lib/sessions/go.ts')
    await openSessionsPage()
  })
  await sessionsDo(p, (s) => s.start({ type: 'task', id: 't-sess-workout' }))
  await settle(p, 1500)
  for (let i = 0; i < 60; i++) {
    const at = await sessionsDo(p, (s) => {
      const x = s.front
      return { kind: x.steps.find((t) => t.id === x.current)?.kind, left: x.steps.filter((t) => t.state === 'waiting' && t.kind !== 'rest').length }
    })
    if (at.kind === 'set' && at.left <= 1) break
    await p.clock.fastForward(at.kind === 'rest' ? '02:40' : '00:40')
    await sessionsDo(p, (s) => s.done())
    await p.waitForTimeout(150)
  }
  await statusBar(p, new Date('2026-12-09T07:40:00Z'))
  await settle(p, 1200)
  const marks = {}
  const still = async (name) => {
    await p.screenshot({ path: join(OUT, `${name}.png`), caret: 'hide' })
  }
  const mark = async (name, locator) => {
    const r = await locator.boundingBox()
    marks[name] = { x: r.x + r.width / 2, y: r.y + r.height / 2 }
  }
  // A held press, as a finger leaves it on the glass for a moment.
  const press = async (locator, name) => {
    const r = await locator.boundingBox()
    await p.mouse.move(r.x + r.width / 2, r.y + r.height / 2)
    await p.mouse.down()
    await p.waitForTimeout(250)
    await still(name)
    await p.mouse.up()
    await p.mouse.move(0, 0)
  }
  const done = p.getByRole('button', { name: 'Done', exact: true })
  await mark('done', done)
  await still('last')
  await press(done, 'last-down')
  await settle(p, 1200)
  await still('end')
  const seven = p.getByRole('radio', { name: '7', exact: true }).or(p.getByRole('button', { name: '7', exact: true })).first()
  await mark('effort', seven)
  await seven.click()
  await p.mouse.move(0, 0)
  await settle(p, 800)
  await still('end-7')
  const finish = p.getByRole('button', { name: 'Finish', exact: true })
  await mark('finish', finish)
  const id = await sessionsDo(p, (s) => s.front.id)
  await press(finish, 'finish-down')
  await settle(p, 2000)
  await still('after')
  const logged = await p.evaluate(async (id) => {
    const { mockHealth } = await window.__jl.mod('/src/lib/mock/mock-health.ts')
    return mockHealth('get_workout', { id: `wk-${id}` })
  }, id)
  // The mock's task names its exercises but not their ids in the library, so
  // no muscle would know of them; the app logs both.
  for (const e of logged.workout.exercises) e.exercise = LIBRARY[e.name]
  writeFileSync(LOGGED, JSON.stringify(logged.workout, null, 2))
  writeFileSync(join(OUT, 'phone.json'), JSON.stringify(marks, null, 2))
  if (o.errors.length) console.log(o.errors)
  await o.close()
}

/**
 * Health's Body card on the computer. Sam lifts twice a week: the mock's own
 * strength sessions give way to Workout A on Monday evening and the two weeks
 * before it; `today` adds the one just logged.
 */
async function openBody(today) {
  const o = await openStaged({ day: '2026-12-09T07:40:00Z', stage: { sessions: true }, viewport: { width: 1244, height: 1300 } })
  const p = o.page
  await p.evaluate(async ([today, library]) => {
    const { mockHealth } = await window.__jl.mod('/src/lib/mock/mock-health.ts')
    const held = mockHealth('list_workouts', { from: '2026-09-01', to: '2026-12-09' })
    for (const w of held.workouts ?? held) if (w.activity === 'strength_training') mockHealth('delete_workout', { id: w.id })
    const lift = [['Squat', 80], ['Bench press', 60], ['Barbell row', 50]]
    const past = [['2026-12-07', 0], ['2026-12-02', 2.5], ['2026-11-30', 2.5], ['2026-11-25', 5]]
    for (const [day, less] of past) {
      let at = Date.parse(`${day}T19:00:00Z`)
      const exercises = lift.map(([name, kg]) => ({
        exercise: library[name], name, note: '',
        sets: Array.from({ length: 5 }, () => ({ reps: 5, weightKg: kg - less, seconds: null, metres: null, rpe: null, kind: 'working', doneAt: new Date((at += 180_000)).toISOString() })),
      }))
      const end = new Date(at).toISOString()
      mockHealth('save_workout', { workout: { id: `wk-film-${day}`, activity: 'strength_training', name: 'Workout A', start: `${day}T19:00:00Z`, end, offsetMin: 0, effort: 7, source: '', externalId: '', note: '', exercises, key: '', hidden: false, createdAt: end, updatedAt: end } })
    }
    if (today) mockHealth('save_workout', { workout: today })
  }, [today, LIBRARY])
  await p.getByRole('button', { name: 'Health', exact: true }).or(p.getByRole('link', { name: 'Health', exact: true })).first().click()
  await p.mouse.move(0, 0)
  const card = p.locator('.body-card')
  await card.waitFor()
  await card.evaluate((e) => {
    e.style.scrollMarginTop = '80px'
    e.scrollIntoView({ block: 'start' })
  })
  await p.locator('.body-card canvas').waitFor()
  await settle(p, 3500)
  // A little of the page above the card's title, and down to just under the
  // feet: the view buttons are left out, so the body can be shown larger.
  const box = await card.boundingBox()
  const controls = await p.getByRole('button', { name: 'Front', exact: true }).boundingBox()
  const pad = 20
  const above = 16
  const clip = { x: Math.round(box.x) - pad, y: Math.round(box.y) - above, width: Math.round(box.width) + 2 * pad, height: Math.round(controls.y - box.y) + above - 6 }
  if (clip.y < 0) throw new Error(`no room above the card (${box.y})`)
  console.log('card', box, o.errors)
  return { o, p, clip }
}

const todays = () => JSON.parse(readFileSync(LOGGED, 'utf8'))

async function desk() {
  for (const [name, today] of [['before', null], ['lit', todays()]]) {
    const { o, p, clip } = await openBody(today)
    await p.screenshot({ path: join(OUT, `body-${name}.png`), clip })
    writeFileSync(join(OUT, 'body.json'), JSON.stringify({ width: clip.width * 2, height: clip.height * 2 }))
    await o.close()
  }
}

if (want('phone')) await phone()
if (want('desk')) await desk()
await closeMobile()
await closeRoll()

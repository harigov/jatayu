// Practice on a phone: the page, a topic, a session asked, answered and
// stuck, a card turned over, a set at each of its stages, a deck looked at and
// brought in, the open case and the talk still to be had, a marked result, a
// round of questions and its result, the sheets, and the page with nothing on
// it.
// See ../scenarios.mjs.
//
// Where somebody was, and the session under way, live in the store and so
// outlive a scenario: every one starts by going back to the first page
// (`fresh`). Pages are reached through the store, which is what the rows and
// buttons call, so that a restyle of a row does not lose a screen; answering
// changes what the mock holds, and each scenario is a fresh page, so that
// lasts no longer than the scenario.

import { back } from '../helpers.mjs'

const desktop = () => globalThis.PHONE_CHECK_DESKTOP === true

/** Run something against the store, then let what it opened draw. */
const store =
  (run, arg) =>
  async ({ page, settle }) => {
    await page.evaluate(
      async ([source, value]) => {
        const { practice } = await import('/src/lib/practice/practice.svelte.ts')
        await new Function(`return (${source})`)()(practice, value)
      },
      [run.toString(), arg],
    )
    await settle(600)
  }

const fresh = store((practice) => {
  practice.closeSheet()
  practice.session = null
  practice.goHome()
})

const steps =
  (...fns) =>
  async (ctx) => {
    for (const fn of fns) await fn(ctx)
  }

const topic = (name) =>
  store((practice, wanted) => {
    practice.openTopic(practice.topics.find((t) => t.name === wanted).id)
  }, name)

const item = (id) => store((practice, wanted) => practice.openItem(wanted), id)

const session = store(async (practice) => {
  const rust = practice.topics.find((t) => t.name === 'Rust async')
  await practice.startSession(rust.id)
})

/** The first card answered and checked: the strong answer and the grades. */
const answered = steps(
  session,
  store(async (practice) => {
    practice.session.answering.said = 'The guard lives inside the future, so it stays held.'
    await practice.checkCard()
  }),
)

const turning = store(async (practice) => {
  const spanish = practice.topics.find((t) => t.name === 'Spanish')
  await practice.startSession(spanish.id)
})

const sheet = (which) =>
  store((practice, wanted) => {
    practice.sheet = wanted
  }, which)

const importing = sheet({ kind: 'import', topicId: null, fileId: null })

/** Paste a list, as somebody would from a page of vocabulary. */
const paste = async ({ page, settle }) => {
  const box = page.locator('.practice-form textarea').first()
  await box.fill('hola\thello\nadiós\tgoodbye\ngracias\tthank you\n')
  await settle(1200)
}

const toEnd = async ({ page, settle }) => {
  await page.evaluate(() => {
    for (const el of document.querySelectorAll('*')) {
      const s = getComputedStyle(el)
      if (/(auto|scroll)/.test(s.overflowY) && el.scrollHeight > el.clientHeight + 5) {
        el.scrollTop = el.scrollHeight
      }
    }
  })
  await settle()
}

export default {
  practice: [
    { name: 'home' },
    { name: 'home-bottom', run: toEnd },

    // A topic, and what is in no topic.
    { name: 'topic', run: topic('Rust async') },
    { name: 'topic-bottom', run: steps(topic('Rust async'), toEnd) },
    { name: 'topic-cases', run: topic('Decisions') },
    { name: 'unsorted', run: store((practice) => practice.openTopic(null)) },
    {
      name: 'topic-back',
      run: async (ctx) => {
        if (desktop()) return
        await topic('Rust async')(ctx)
        await back(ctx.page)
        await ctx.settle()
      },
    },

    // A session.
    { name: 'session', run: session },
    { name: 'session-answered', run: answered },
    { name: 'session-answered-bottom', run: steps(answered, toEnd) },
    {
      name: 'session-unchecked',
      run: steps(
        session,
        store(async (practice) => {
          practice.session.answering.said = 'This check will fail.'
          await practice.checkCard()
        }),
      ),
    },
    {
      name: 'session-stuck',
      run: steps(
        session,
        store(async (practice) => {
          practice.showCardAnswer()
          practice.session.answering.grade = 'missed'
          await practice.settleCard()
        }),
      ),
    },

    // A deck's cards are turned over, twenty at a time.
    { name: 'topic-paced', run: topic('Spanish') },
    { name: 'topic-paced-bottom', run: steps(topic('Spanish'), toEnd) },
    { name: 'session-turn', run: turning },
    {
      name: 'session-turned',
      run: steps(
        turning,
        store((practice) => practice.showCardAnswer()),
      ),
    },
    {
      name: 'session-turned-undo',
      run: steps(
        turning,
        store(async (practice) => {
          practice.showCardAnswer()
          await practice.gradeCard('gotIt')
        }),
      ),
    },

    // A set of cards: its plan, being written, to be looked at, and added.
    { name: 'set-plan', run: item('practice-set-poker') },
    { name: 'set-plan-bottom', run: steps(item('practice-set-poker'), toEnd) },
    { name: 'set-writing', run: item('practice-set-indexes') },
    { name: 'set-ready', run: item('practice-set-first-aid') },
    { name: 'set-ready-bottom', run: steps(item('practice-set-first-aid'), toEnd) },
    { name: 'set-added', run: item('practice-set-modes') },
    { name: 'new-set', run: sheet({ kind: 'set', topicId: null, about: '' }) },

    // Bringing a deck in.
    { name: 'import', run: importing },
    { name: 'import-list', run: steps(importing, paste) },
    { name: 'import-list-bottom', run: steps(importing, paste, toEnd) },
    {
      name: 'pace',
      run: store((practice) => {
        const { topic } = practice.home.topics.find((t) => t.topic.name === 'Spanish')
        practice.sheet = { kind: 'pace', topic }
      }),
    },
    { name: 'new-case', run: sheet({ kind: 'case', mode: 'decide', topicId: null }) },
    { name: 'new-topic', run: sheet({ kind: 'topic', topic: null }) },

    // The open case, and the conversation still to be had.
    { name: 'case', run: item('practice-case-offer') },
    { name: 'case-bottom', run: steps(item('practice-case-offer'), toEnd) },
    { name: 'talk', run: item('practice-case-deadline') },

    // A marked case.
    { name: 'result', run: item('practice-case-contract') },
    { name: 'result-bottom', run: steps(item('practice-case-contract'), toEnd) },

    // A round: finished, being written, and being answered.
    { name: 'round-result', run: item('practice-gaps-music') },
    { name: 'round-writing', run: item('practice-gaps-streams') },
    {
      name: 'round',
      run: steps(
        topic('Rust async'),
        store(async (practice) => {
          await practice.findGaps(practice.place.id, 'Pinning and cancellation')
          await new Promise((done) => setTimeout(done, 1500))
          await practice.reload()
        }),
      ),
    },

    // The sheets.
    { name: 'new-card', run: store((practice) => practice.create()) },
    { name: 'card', run: store((practice) => practice.editCard('practice-rust-lazy')) },

    // Nothing at all yet.
    {
      name: 'empty',
      run: store((practice) => {
        practice.home = {
          session: { cards: 0, minutes: 0, due: 0, full: false },
          open: [],
          topics: [],
          unsorted: { cards: 0, waiting: 0, stuck: 0 },
        }
      }),
    },
  ].map((s) => ({
    ...s,
    run: async (ctx) => {
      await fresh(ctx)
      await s.run?.(ctx)
    },
  })),
}

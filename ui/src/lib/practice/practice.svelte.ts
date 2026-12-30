// State for Practice.
//
// Shaped like `money.svelte.ts`, whose lifecycle this follows. Everything goes
// through `api`; in a browser the mock (`mock-practice.ts`) stands in for the
// vault. The public names here are what `components/practice/PracticeView.svelte` and
// `components/practice/*` are written against.
//
// Rules that shape it:
//
//   1. Nothing here decides anything about practising. What a session asks,
//      when a card comes back, what has been earned of a case and whether a
//      round is over are the service's answers, drawn as they come.
//   2. A model may take half a minute, or not answer. What somebody typed is
//      kept until its answer has come, and is still in the box when it has
//      not (`drafts`), or when they have been to another page meanwhile
//      (`gap`).
//   3. A session lives here and not in its page, so that leaving the app for
//      a moment in the middle of a card comes back to the same card with the
//      same words in the box.
//   4. Everything goes at the lock, the drafts included.

import { api } from '../api'
import { plural } from '../format'
import { notify } from '../ui/notify.svelte'
import type { Showing } from '../shell/onscreen'
import { caseOf, cardOf, gapsOf, kept, nextGap, setOf, type PracticePlace } from './practice'
import { dropUpload, sendFile } from '../store/upload'
import { app, errorMessage, handle, isLocked, quietly } from '../state.svelte'
import { latest } from '../store/latest'
import { Freshness } from '../store/freshness'
import { Writes } from '../store/writes'
import { todayIso } from '../time'
import type {
  FileId,
  PracticeCardState,
  PracticeCaseMode,
  PracticeAdded,
  PracticeCard,
  PracticeCheck,
  PracticeDeckChoice,
  PracticeDeckPreview,
  PracticeDeckProgress,
  PracticeDeckSource,
  PracticeGrade,
  PracticeHome,
  PracticeImportMakes,
  PracticeItem,
  PracticeItemId,
  PracticeMarkShown,
  PracticePace,
  PracticeQuestion,
  PracticeRecheck,
  PracticeRow,
  PracticeSessionCard,
  PracticeSetFrom,
  PracticeSetPart,
  PracticeSource,
  PracticeTopic,
  PracticeTopicId,
  PracticeTurn,
} from '../types'
import { VaultError } from '../types'
import { handedOver } from '../shell/handed-over'

/** How often a deck that is being added is asked about, in milliseconds. */
const ADDING_EVERY = 400
/** And when nothing answered. */
const ASKING_AGAIN = 2000

/** What Practice tints the window with: the theme's own Practice hue. */
const PRACTICE_ACCENT = 'var(--app-practice)'

/**
 * One answer being given: to a card in a session, or to a question of a round.
 * The two are answered the same way and differ only in where the grade goes.
 */
export interface Answering {
  said: string
  /** `asked`: writing. `checking`: waiting for a model. `told`: the strong
   *  answer is on the screen and the grade is the person's to settle. */
  stage: 'asked' | 'checking' | 'told'
  check: PracticeCheck | null
  grade: PracticeGrade | null
  /** Why there is no check, in a sentence. The answer is shown anyway. */
  problem: string | null
  /** What was asked about it since. */
  turns: PracticeTurn[]
  /** The next question about it, until that has its answer. */
  asked: string
  /** That question is waiting for its answer. */
  asking: boolean
  /** The grade is being kept. */
  saving: boolean
}

function fresh(): Answering {
  return {
    said: '',
    stage: 'asked',
    check: null,
    grade: null,
    problem: null,
    turns: [],
    asked: '',
    asking: false,
    saving: false,
  }
}

/** What an answer to a round's next question is kept under: the round and the
 *  question's place in it. Null for anything with nothing left to ask. */
function gapKey(item: PracticeItem | null): string | null {
  const gaps = gapsOf(item)
  const next = gaps && nextGap(gaps)
  return item && next ? `${item.id}/${next.part}/${next.question}` : null
}

/** How well a card was known, and whether it was being asked. */
type Before = Pick<PracticeCard, 'memory' | 'misses' | 'state'>

/** A session: a few cards, one at a time. */
export interface PracticeSession {
  topicId: PracticeTopicId | null
  cards: PracticeSessionCard[]
  /** The card being asked. Past the last one, it is over. */
  at: number
  /** How each went, in the order they were asked. */
  grades: PracticeGrade[]
  answering: Answering
  /** The card that has just been missed for the fourth time in a row, until
   *  it has been decided what to do with it. */
  stuck: PracticeItem | null
  /** The answer before this one, which can be taken back, and what its card
   *  was before it. */
  last: { at: number; answering: Answering; was: Before } | null
  /** How many are left of the day, once this one is over. */
  left: number
}

/** A deck on its way in. It goes on when its sheet has been closed. */
export interface DeckAdding {
  name: string
  progress: PracticeDeckProgress
}

/** A destructive act waiting to hear yes or no: drawn by `App.svelte`, as
 *  Money's is. */
export interface PracticeAsk {
  title: string
  detail: string
  options: { label: string; danger?: boolean; run: () => void }[]
  cancel: () => void
}

/** Which sheet is open over the page. */
export type PracticeSheet =
  /** A card to write, or one to change. */
  | { kind: 'card'; item: PracticeItem | null; topicId: PracticeTopicId | null }
  | { kind: 'topic'; topic: PracticeTopic | null }
  | { kind: 'case'; mode: PracticeCaseMode; topicId: PracticeTopicId | null }
  | { kind: 'gaps'; topicId: PracticeTopicId | null }
  /** What to learn. `about`: said already, for another set like one. */
  | { kind: 'set'; topicId: PracticeTopicId | null; about: string }
  | { kind: 'pace'; topic: PracticeTopic }
  | { kind: 'import'; topicId: PracticeTopicId | null; fileId: FileId | null }

class PracticeState {
  // -- where somebody is ----------------------------------------------------
  place = $state.raw<PracticePlace>({ at: 'home' })
  /** The topic an item or a session was opened from, which back returns to. */
  #under = $state.raw<PracticePlace | null>(null)
  sheet = $state.raw<PracticeSheet | null>(null)

  // -- what the vault holds -------------------------------------------------
  home = $state.raw<PracticeHome | null>(null)
  /** What is in the open topic. `null` until it has been read. */
  rows = $state.raw<PracticeRow[] | null>(null)
  /** The open case, round or card. `null` until it has been read. */
  item = $state.raw<PracticeItem | null>(null)
  /** The open item could not be read: it has been deleted, or never was. */
  gone = $state(false)

  // -- practising -----------------------------------------------------------
  session = $state<PracticeSession | null>(null)
  /** The answers being given to rounds, by question: see `gapKey`. */
  #gaps = $state<Record<string, Answering>>({})
  /** What is typed and not sent, by item: see rule 2. */
  drafts = $state<Record<string, string>>({})
  /** What was said in a case and is waiting for its answer, by case. It
   *  outlives the page, so that leaving a case and coming back finds it still
   *  waiting. */
  #sending = $state<Record<PracticeItemId, string>>({})
  /** The deck being brought in. */
  adding = $state.raw<DeckAdding | null>(null)
  /** What went wrong with the last thing done on this page, in a sentence. */
  problem = $state<string | null>(null)

  // -- the rest -------------------------------------------------------------
  loading = $state(false)
  loaded = $state(false)
  question = $state.raw<PracticeAsk | null>(null)

  /** A change arrived while Practice was off screen. See `markStale`. */
  #fresh = new Freshness()
  get stale() {
    return this.#fresh.stale
  }
  set stale(value: boolean) {
    this.#fresh.stale = value
  }
  #homeGen = latest()
  #rowsGen = latest()
  #itemGen = latest()
  /** Retired by the lock, so that no answer lands after it. */
  #sessionGen = latest()
  #addingGen = latest()
  #writes = new Writes()

  constructor() {
    // Registered once, here: see `money.svelte.ts`.
    app.onLock(() => this.reset())
    app.onFlush(() => this.flush())
  }

  // ── what the rest of the window asks ─────────────────────────────────

  get accent(): string {
    return PRACTICE_ACCENT
  }

  /** Where in the app, and never what is in it: a case keeps its answers from
   *  the person until it has been marked, and a card its own until asked. */
  get showing(): Showing {
    switch (this.place.at) {
      case 'home':
        return { view: 'the page of topics and what is under way' }
      case 'topic':
        return { view: "a topic's page" }
      case 'session':
        return { view: 'a card, being answered from memory' }
      case 'item':
        if (setOf(this.item)) return { view: 'a set of cards being made' }
        return { view: caseOf(this.item) ? 'a case' : 'a round of questions' }
    }
  }

  get topics(): PracticeTopic[] {
    return this.home?.topics.map((t) => t.topic) ?? []
  }

  topicName(id: PracticeTopicId | null | undefined): string {
    return this.topics.find((t) => t.id === id)?.name ?? ''
  }

  /** How many pages are over the first one, which is how many times back goes
   *  back. */
  get depth(): number {
    if (this.place.at === 'home') return 0
    return this.#under ? 2 : 1
  }

  /** The answer being given to the open round's next question. */
  get gap(): Answering | null {
    const key = gapKey(this.item)
    return key ? (this.#gaps[key] ?? null) : null
  }

  // ── lifecycle ────────────────────────────────────────────────────────

  /** Load what the first screen needs. Called whenever the app is shown;
   *  draws what it has when that was read a moment ago. */
  async start(): Promise<void> {
    if (!app.supportsPractice) return
    const now = Date.now()
    if (this.loaded && this.#fresh.current()) return
    this.stale = false
    await this.reload()
    if (app.screen === 'main') {
      this.loaded = true
      this.#fresh.landed(now)
    }
  }

  /** What the live router calls while Practice is off screen. */
  markStale(): void {
    this.#fresh.markStale()
  }

  /** Forget everything: the vault locked or changed. */
  reset(): void {
    this.#homeGen.next()
    this.#rowsGen.next()
    this.#itemGen.next()
    this.#sessionGen.next()
    this.#addingGen.next()
    this.adding = null
    this.question?.cancel()
    this.question = null
    this.sheet = null
    this.place = { at: 'home' }
    this.#under = null
    this.home = null
    this.rows = null
    this.item = null
    this.gone = false
    this.session = null
    this.#gaps = {}
    this.drafts = {}
    this.#sending = {}
    this.problem = null
    this.loading = false
    this.loaded = false
    this.#fresh.reset()
  }

  /** Read again what is on the screen. */
  async reload(): Promise<void> {
    if (!app.supportsPractice || app.screen !== 'main') return
    await Promise.all([this.#loadHome(), this.#loadRows(), this.#loadItem()])
  }

  flush(): Promise<void> {
    return this.#writes.flush()
  }

  async #loadHome(): Promise<void> {
    const token = this.#homeGen.next()
    this.loading = this.home === null
    try {
      const home = await api.practiceHome(todayIso())
      if (this.#homeGen.isCurrent(token)) this.home = home
    } catch (e) {
      if (this.#homeGen.isCurrent(token)) await handle(e)
    } finally {
      if (this.#homeGen.isCurrent(token)) this.loading = false
    }
  }

  async #loadRows(): Promise<void> {
    const token = this.#rowsGen.next()
    if (this.place.at !== 'topic') return
    const { id } = this.place
    try {
      const rows = await api.listPracticeItems(id)
      if (this.#rowsGen.isCurrent(token)) this.rows = rows
    } catch (e) {
      if (this.#rowsGen.isCurrent(token)) await handle(e)
    }
  }

  async #loadItem(): Promise<void> {
    const token = this.#itemGen.next()
    if (this.place.at !== 'item') return
    const { id } = this.place
    try {
      const item = await api.practiceItem(id)
      if (!this.#itemGen.isCurrent(token)) return
      this.#show(item)
      this.gone = false
      if (item.unseen) void this.#seen(id)
    } catch (e) {
      if (!this.#itemGen.isCurrent(token)) return
      if (e instanceof VaultError && e.code === 'not_found') this.gone = true
      // With nothing on the page yet, the page says so; what is there stays.
      else if (this.item) await handle(e)
      else await this.#failed(e)
    }
  }

  /** Draw an item. A round's next question has somewhere to be answered before
   *  it is drawn, and what was typed for one answered since, here or on
   *  another device, goes with it. */
  #show(item: PracticeItem): void {
    const now = gapKey(item)
    for (const key of Object.keys(this.#gaps)) {
      if (key !== now && key.startsWith(`${item.id}/`)) delete this.#gaps[key]
    }
    if (now) this.#gaps[now] ??= fresh()
    this.item = item
  }

  /** What was finished while nobody was looking has been looked at. */
  async #seen(id: PracticeItemId): Promise<void> {
    try {
      await api.seenPracticeItem(id)
    } catch (e) {
      await quietly(e)
    }
  }

  // ── going places ─────────────────────────────────────────────────────

  #go(place: PracticePlace, under: PracticePlace | null): void {
    this.#itemGen.next()
    this.#rowsGen.next()
    this.place = place
    this.#under = under
    this.item = null
    this.rows = null
    this.gone = false
    this.problem = null
  }

  /** What a page opened from here goes back to: the topic, when there is one
   *  open, or under what is open. */
  #from(): PracticePlace | null {
    return this.place.at === 'topic' ? this.place : this.#under
  }

  goHome(): void {
    this.#go({ at: 'home' }, null)
    void this.#loadHome()
  }

  back(): void {
    const under = this.#under
    if (under?.at === 'topic') this.openTopic(under.id)
    else this.goHome()
  }

  /** `null`: what is in no topic. */
  openTopic(id: PracticeTopicId | null): void {
    this.#go({ at: 'topic', id }, null)
    void this.#loadRows()
    void this.#loadHome()
  }

  /** A case or a round has a page; a card is changed in a sheet. */
  openRow(row: PracticeRow): void {
    if (row.kind === 'card') void this.editCard(row.id)
    else if (row.kind !== 'import') this.openItem(row.id)
  }

  openItem(id: PracticeItemId): void {
    this.#go({ at: 'item', id }, this.#from())
    void this.#loadItem()
  }

  /** Show an item a notice or a link named, whatever kind it is. */
  async reveal(id: PracticeItemId): Promise<void> {
    if (handedOver('practice', id)) return
    if (!(await app.goTo('practice'))) return
    try {
      const item = await api.practiceItem(id)
      const topic = item.topicId ?? null
      if (item.body.type === 'card') return this.openTopic(topic)
      // Back goes to its own topic, and not to whichever was open before.
      this.#go({ at: 'item', id }, topic === null ? null : { at: 'topic', id: topic })
      await this.#loadItem()
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else this.goHome()
    }
  }

  /** The app bar's "+", and the page's own. */
  create(): void {
    const topicId = this.place.at === 'topic' ? this.place.id : null
    this.sheet = { kind: 'card', item: null, topicId }
  }

  closeSheet(): void {
    this.sheet = null
  }

  async editCard(id: PracticeItemId): Promise<void> {
    try {
      const item = await api.practiceItem(id)
      this.sheet = { kind: 'card', item, topicId: item.topicId ?? null }
    } catch (e) {
      await handle(e)
    }
  }

  // ── topics ───────────────────────────────────────────────────────────

  /** Save a topic as it was edited, or a new one. Answers what was saved, or
   *  null when it could not be. */
  async saveTopic(topic: PracticeTopic): Promise<PracticeTopic | null> {
    return this.#act(async () => {
      const saved = await this.#writes.track(api.savePracticeTopic(topic))
      await this.#loadHome()
      return saved
    })
  }

  async newTopic(from?: {
    name: string
    aim: string
    skills: string[]
  }): Promise<PracticeTopic | null> {
    return this.#act(async () => ({ ...(await api.newPracticeTopic()), ...from }))
  }

  /** Asks first, since what is in it goes with it. */
  deleteTopic(topic: PracticeTopic): void {
    const counts = this.home?.topics.find((t) => t.topic.id === topic.id)?.counts
    const cards = counts && counts.cards > 0 ? `, with its ${plural(counts.cards, 'card')}` : ''
    this.#ask(
      `Delete “${topic.name}”?`,
      `The topic${cards} and its cases move to Recently deleted. You can restore them together.`,
      'Delete',
      async () => {
        await this.#writes.track(api.deletePracticeTopic(topic.id))
        const cards = this.session?.cards.filter((c) => c.item.topicId === topic.id) ?? []
        this.#dropFromSession(cards.map((c) => c.item.id))
        this.goHome()
      },
    )
  }

  // ── cards ────────────────────────────────────────────────────────────

  /**
   * Keep something as a card, from wherever it was read. Never asks anything:
   * it goes in no topic, and the notice offers the card itself for whoever
   * wants to put it somewhere.
   */
  async keep(text: string, source: PracticeSource | null): Promise<boolean> {
    if (!text.trim()) return false
    try {
      const item = await this.#writes.track(api.keepPracticeCard({ ...kept(text), source }))
      notify.success('Kept in Practice', {
        action: { label: 'Edit', run: () => void this.#editKept(item.id) },
      })
      if (app.section === 'practice') void this.reload()
      else this.markStale()
      return true
    } catch (e) {
      if (isLocked(e)) await handle(e)
      else notify.error('Couldn’t save that', { body: errorMessage(e) })
      return false
    }
  }

  async #editKept(id: PracticeItemId): Promise<void> {
    if (handedOver('practice', `edit:${id}`)) return
    if (await app.goTo('practice')) await this.editCard(id)
  }

  /** Write a card in the app itself. */
  async writeCard(
    statement: string,
    topicId: PracticeTopicId | null,
    question: PracticeQuestion | null,
  ): Promise<boolean> {
    return this.#changed(() => api.keepPracticeCard({ statement, topicId, question }))
  }

  async saveCard(card: {
    id: PracticeItemId
    statement: string
    topicId: PracticeTopicId | null
    /** Null when none of them was changed, so that any written since stay. */
    questions: PracticeQuestion[] | null
    restart?: boolean
  }): Promise<boolean> {
    return this.#changed(async () => {
      const item = await api.savePracticeCard(card)
      this.#replaceInSession(item)
      // Begun afresh, it has no answer to take back.
      if (card.restart) this.#forgetLast([card.id])
    })
  }

  async splitCard(id: PracticeItemId, statements: string[]): Promise<boolean> {
    const done = await this.#changed(() => api.splitPracticeCard(id, statements))
    if (done) this.#dropFromSession([id])
    return done
  }

  async setCardState(ids: PracticeItemId[], state: PracticeCardState): Promise<boolean> {
    const done = await this.#changed(() => api.setPracticeCardState(ids, state))
    if (done && state !== 'learning') this.#dropFromSession(ids)
    return done
  }

  async moveItems(ids: PracticeItemId[], topicId: PracticeTopicId | null): Promise<boolean> {
    return this.#changed(() => api.movePracticeItems(ids, topicId))
  }

  /** Take what came in with a set or a deck out of a topic. Asks first only
   *  because of how much it is. */
  removeBatch(
    batch: string,
    from: { topicId: PracticeTopicId | null; name: string; cards: number },
  ): void {
    const { topicId, name, cards } = from
    this.#ask(
      `Remove “${name}”?`,
      `Its ${plural(cards, 'card')} move to Recently deleted. You can restore them together.`,
      'Remove',
      async () => {
        await this.#writes.track(api.removePracticeBatch(batch, { topicId }))
        await this.reload()
      },
    )
  }

  /** To the Trash, which is where it is put back from, so nothing is asked. */
  async deleteItems(ids: PracticeItemId[]): Promise<boolean> {
    const open = this.place.at === 'item' && ids.includes(this.place.id)
    const done = await this.#changed(() => api.deletePracticeItems(ids))
    if (done) this.#dropFromSession(ids)
    if (done && open) this.back()
    return done
  }

  async retry(id: PracticeItemId): Promise<boolean> {
    return this.#changed(() => api.retryPracticeItem(id))
  }

  /** Keep cards a case or a round offered, by their places in its list. */
  async takeOffers(id: PracticeItemId, offers: number[]): Promise<boolean> {
    return this.#onItem(id, () => api.takePracticeOffers(id, offers))
  }

  // ── a session ────────────────────────────────────────────────────────

  /** Begin one, or go back to the one under way. */
  async startSession(topicId: PracticeTopicId | null = null): Promise<void> {
    const under = this.#from()
    if (this.session && this.session.topicId === topicId && this.sessionCard) {
      this.#go({ at: 'session' }, under)
      return
    }
    const token = this.#sessionGen.next()
    const cards = await this.#act(() => api.practiceSession(todayIso(), topicId))
    if (!cards || !this.#sessionGen.isCurrent(token)) return
    this.session = {
      topicId,
      cards,
      at: 0,
      grades: [],
      answering: fresh(),
      stuck: null,
      last: null,
      left: 0,
    }
    this.#go({ at: 'session' }, under)
  }

  /** The card being asked. Null when the session is over. */
  get sessionCard(): PracticeSessionCard | null {
    return this.session?.cards[this.session.at] ?? null
  }

  /** Compare what was written with the strong answer. */
  async checkCard(): Promise<void> {
    const card = this.sessionCard
    if (!this.session || !card) return
    const { answering } = this.session
    await this.#check(answering, () =>
      api.checkPracticeAnswer(card.item.id, answering.said, { shown: card.question.ask.text }),
    )
  }

  /** Look at the answer without a model. */
  showCardAnswer(): void {
    if (this.session) this.session.answering.stage = 'told'
  }

  /** Keep the settled grade and go on, unless the card is now stuck. */
  async settleCard(): Promise<void> {
    const session = this.session
    const card = this.sessionCard
    if (!session || !card) return
    const { answering } = session
    const { grade } = answering
    const before = cardOf(card.item)
    if (!grade || !before || answering.saving) return
    const { memory, misses, state } = $state.snapshot(before)
    answering.saving = true
    const item = await this.#act(() =>
      this.#writes.track(
        api.answerPracticeCard({
          id: card.item.id,
          rung: card.question.rung,
          grade,
          said: answering.said,
          today: todayIso(),
        }),
      ),
    )
    answering.saving = false
    if (!item || this.session !== session) return
    session.grades.push(grade)
    session.last = {
      at: session.at,
      answering: $state.snapshot(answering),
      was: { memory, misses, state },
    }
    if (cardOf(item)?.state === 'stuck') session.stuck = item
    else this.nextCard()
  }

  /** Grade a card that was turned over, which goes on by itself. */
  async gradeCard(grade: PracticeGrade): Promise<void> {
    const answering = this.session?.answering
    if (!answering || answering.stage !== 'told' || answering.saving) return
    answering.grade = grade
    await this.settleCard()
  }

  /** Take the last answer back, and be at its card again with the answer
   *  showing. */
  async undoAnswer(): Promise<void> {
    const session = this.session
    const last = session?.last
    const card = last && session.cards[last.at]
    if (!session || !last || !card || session.answering.saving) return
    const { was } = last
    session.answering.saving = true
    const item = await this.#act(() =>
      this.#writes.track(
        api.undoPracticeAnswer({
          id: card.item.id,
          memory: was.memory ?? null,
          misses: was.misses,
          state: was.state,
        }),
      ),
    )
    if (this.session !== session) return
    session.answering.saving = false
    if (!item) return
    card.item = item
    session.grades.pop()
    session.stuck = null
    session.last = null
    session.left = 0
    session.answering = { ...last.answering, stage: 'told', grade: null, saving: false }
    session.at = last.at
  }

  /** Have the Deep model look at a card that seems wrong. */
  async recheck(id: PracticeItemId): Promise<PracticeRecheck | null> {
    return this.#act(() => api.recheckPracticeCard(id))
  }

  /** On to the next card. Also what leaves a stuck one. */
  nextCard(): void {
    const session = this.session
    if (!session) return
    session.stuck = null
    session.answering = fresh()
    session.at++
    this.problem = null
    if (this.sessionCard) return
    void this.#loadHome()
    void this.#countLeft(session)
  }

  /** Cards that are gone, or not to be asked any more, are not asked later in
   *  the session either, and the one on the screen is left. */
  #dropFromSession(ids: PracticeItemId[]): void {
    const session = this.session
    if (!session) return
    const current = this.sessionCard?.item.id
    session.cards = session.cards.filter((c, i) => i <= session.at || !ids.includes(c.item.id))
    // What has gone cannot be answered again.
    this.#forgetLast(ids)
    if (current && ids.includes(current)) this.nextCard()
  }

  /** Leave nothing to take back when the last answer was to one of `ids`. */
  #forgetLast(ids: PracticeItemId[]): void {
    const session = this.session
    const last = session?.last && session.cards[session.last.at]
    if (session && last && ids.includes(last.item.id)) session.last = null
  }

  /** How much of the day is left after this session. */
  async #countLeft(session: PracticeSession): Promise<void> {
    try {
      const home = await api.practiceHome(todayIso())
      if (this.session !== session) return
      const topic = home.topics.find((t) => t.topic.id === session.topicId)
      session.left = (topic?.today ?? home.session).left
    } catch (e) {
      await quietly(e)
    }
  }

  endSession(): void {
    this.session = null
    this.back()
  }

  /** Ask what has been typed about the card just answered. Nothing of it is
   *  kept once the card has been left. */
  async askAboutCard(): Promise<boolean> {
    const session = this.session
    const card = this.sessionCard
    if (!session || !card) return false
    const { answering } = session
    const text = answering.asked.trim()
    if (answering.asking || !text) return false
    answering.asking = true
    this.problem = null
    try {
      const reply = await api.askAboutPracticeCard({
        id: card.item.id,
        shown: card.question.ask.text,
        said: answering.said,
        turns: $state.snapshot(answering.turns),
        text,
      })
      const at = new Date().toISOString()
      answering.turns.push({ who: 'me', text, at }, { who: 'them', text: reply, at })
      answering.asked = ''
      return true
    } catch (e) {
      await this.#failed(e)
      return false
    } finally {
      answering.asking = false
    }
  }

  #replaceInSession(item: PracticeItem): void {
    const card = this.session?.cards.find((c) => c.item.id === item.id)
    if (!card) return
    const { rung, ask } = card.question
    const own = cardOf(card.item)?.questions.some((q) => q.ask.text === ask.text)
    card.item = item
    // The question on the screen is the one that was edited, when it was one
    // of the card's. What stood in for them stays: it is being answered.
    const question = own && cardOf(item)?.questions.find((q) => q.rung === rung)
    if (question) card.question = question
  }

  // ── a round of questions ─────────────────────────────────────────────

  async findGaps(topicId: PracticeTopicId | null, about: string): Promise<boolean> {
    return this.#begin(() => api.findPracticeGaps(topicId, about))
  }

  async checkGap(): Promise<void> {
    const item = this.item
    const answering = this.gap
    const next = gapsOf(item) && nextGap(gapsOf(item)!)
    if (!item || !next || !answering) return
    const { part, question } = next
    await this.#check(answering, () =>
      api.checkPracticeAnswer(item.id, answering.said, { part, question }),
    )
  }

  showGapAnswer(): void {
    if (this.gap) this.gap.stage = 'told'
  }

  async settleGap(): Promise<void> {
    const item = this.item
    const next = gapsOf(item) && nextGap(gapsOf(item)!)
    const answering = this.gap
    const grade = answering?.grade
    if (!item || !next || !answering || !grade || answering.saving) return
    answering.saving = true
    await this.#onItem(item.id, () =>
      api.answerPracticeGap({
        id: item.id,
        part: next.part,
        question: next.question,
        said: answering.said,
        grade,
      }),
    )
    answering.saving = false
  }

  /** Stop here and see what it showed. */
  async finishGaps(id: PracticeItemId): Promise<boolean> {
    return this.#onItem(id, () => api.finishPracticeGaps(id))
  }

  // ── cases ────────────────────────────────────────────────────────────

  /** Ask for one. It is written in the background, and its page says so. */
  async newCase(
    mode: PracticeCaseMode,
    topicId: PracticeTopicId | null,
    about: string,
  ): Promise<boolean> {
    return this.#begin(() => api.newPracticeCase(mode, topicId, about))
  }

  async tryAgain(id: PracticeItemId): Promise<boolean> {
    return this.#begin(() => api.tryPracticeCaseAgain(id))
  }

  /** What was said in the open case and has no answer yet. */
  get sending(): string | null {
    return this.place.at === 'item' ? (this.#sending[this.place.id] ?? null) : null
  }

  /** Say something in the open case. What was typed stays until it has been
   *  answered. */
  async say(id: PracticeItemId, text: string): Promise<boolean> {
    return this.#speak(text, () => api.sayInPracticeCase(id, text.trim()), id)
  }

  /** Give the answer, or end the conversation. It is marked in the
   *  background. */
  async finishCase(id: PracticeItemId, answer: string): Promise<boolean> {
    return this.#onItem(id, () => api.finishPracticeCase(id, answer.trim()))
  }

  async markYourself(id: PracticeItemId): Promise<boolean> {
    return this.#onItem(id, () => api.markPracticeCaseYourself(id))
  }

  async setMark(
    id: PracticeItemId,
    mark: number,
    change: { struck?: boolean; shown?: PracticeMarkShown },
  ): Promise<boolean> {
    return this.#onItem(id, () => api.setPracticeMark(id, mark, change))
  }

  /** A question about a case that has been marked. */
  async askAboutCase(id: PracticeItemId, text: string): Promise<boolean> {
    return this.#speak(text, () => api.askAboutPracticeCase(id, text.trim()), id)
  }

  // ── sets of cards ────────────────────────────────────────────────────

  /** Ask for a set. It is planned in the background, and its page says so. */
  async newSet(set: {
    about: string
    known: string
    wanted: number | null
    from: PracticeSetFrom
    straightOn: boolean
    topicId: PracticeTopicId | null
  }): Promise<boolean> {
    return this.#begin(() => api.newPracticeSet(set))
  }

  async savePlan(id: PracticeItemId, title: string, parts: PracticeSetPart[]): Promise<boolean> {
    return this.#onItem(id, () => api.savePracticePlan(id, title, parts))
  }

  async replanSet(id: PracticeItemId, wish: string): Promise<boolean> {
    return this.#onItem(id, () => api.replanPracticeSet(id, wish))
  }

  async writeSet(id: PracticeItemId): Promise<boolean> {
    return this.#onItem(id, () => api.writePracticeSet(id))
  }

  /** Change a card of a set that has not been added, leave it out, or put it
   *  back. */
  async saveSetCard(
    id: PracticeItemId,
    at: { part: number; line: number },
    change: { statement?: string; questions?: PracticeQuestion[]; leftOut?: boolean },
  ): Promise<boolean> {
    return this.#onItem(id, () =>
      api.savePracticeSetCard({
        id,
        ...at,
        statement: change.statement ?? null,
        questions: change.questions ?? null,
        leftOut: change.leftOut ?? null,
      }),
    )
  }

  /** Add a set's cards, and go to the topic they are in. */
  async addSet(
    id: PracticeItemId,
    topicId: PracticeTopicId | null,
    pace: PracticePace | null,
  ): Promise<boolean> {
    const added = await this.#act(() => this.#writes.track(api.addPracticeSet(id, topicId, pace)))
    if (!added) return false
    this.openTopic(added.topicId)
    this.#sayAdded(added, () => this.openItem(id))
    return true
  }

  #sayAdded(added: PracticeAdded, undone: () => void): void {
    const said = [
      added.added > 0 && `Added ${plural(added.added, 'card')}`,
      added.changed > 0 && `${added.added > 0 ? 'u' : 'U'}pdated ${added.changed}`,
    ]
    notify.success(said.filter(Boolean).join(', ') || 'Nothing new to add', {
      action:
        added.added > 0
          ? {
              // The ones that were here keep their new words.
              label: added.changed > 0 ? 'Remove the new ones' : 'Undo',
              run: () =>
                void this.#act(async () => {
                  await this.#writes.track(api.removePracticeBatch(added.batch, { undo: true }))
                  undone()
                  await this.reload()
                }),
            }
          : undefined,
    })
  }

  // ── bringing things in ───────────────────────────────────────────────

  /** Send a file somebody chose, to be read there. Null when it could not
   *  be. Its handle is the caller's to drop. */
  async sendDeck(
    file: File,
    progress: (done: number, total: number) => void,
  ): Promise<string | null> {
    return this.#act(() => sendFile(file, progress))
  }

  dropDeck(source: PracticeDeckSource | null): void {
    if (source && 'handle' in source) dropUpload(source.handle)
  }

  /** What is in a deck, before any of it is kept. */
  async previewDeck(
    source: PracticeDeckSource,
    choice: PracticeDeckChoice,
    topicId: PracticeTopicId | null,
  ): Promise<PracticeDeckPreview | null> {
    return this.#act(() => api.previewPracticeDeck(source, choice, topicId))
  }

  /** Bring a deck in. The sheet can be closed: this goes on, says when it is
   *  done, and `adding` is how far it has got. The file it came in is dropped
   *  at the end. */
  async addDeck(deck: {
    source: PracticeDeckSource
    choice: PracticeDeckChoice
    name: string
    topicId: PracticeTopicId | null
    pace: PracticePace | null
    flip: boolean
  }): Promise<boolean> {
    if (this.adding) return false
    const token = this.#addingGen.next()
    const progress: PracticeDeckProgress = {
      stage: 'media',
      done: 0,
      of: 0,
      added: null,
      failure: null,
    }
    this.adding = { name: deck.name, progress }
    const added = await this.#act(async () => {
      const job = await api.addPracticeDeck(deck)
      for (;;) {
        const progress = await this.#deckProgress(job)
        if (!this.#addingGen.isCurrent(token)) return null
        if (!progress) {
          await new Promise((done) => setTimeout(done, ASKING_AGAIN))
          continue
        }
        this.adding = { name: deck.name, progress }
        if (progress.stage === 'done') return progress.added
        if (progress.stage === 'failed') throw new Error(progress.failure ?? '')
        await new Promise((done) => setTimeout(done, ADDING_EVERY))
      }
    })
    if (!this.#addingGen.isCurrent(token)) return false
    this.adding = null
    if (!added) {
      // Said where it can be seen, when the sheet it was asked in has gone.
      if (this.sheet?.kind !== 'import' && this.problem) {
        notify.error('Couldn’t add those cards', { body: this.problem })
      }
      return false
    }
    this.dropDeck(deck.source)
    // Whoever closed the sheet is in the middle of something else by now.
    const waiting = this.sheet?.kind === 'import'
    if (waiting) this.sheet = null
    if (waiting && app.section === 'practice') this.openTopic(added.topicId)
    else void this.reload()
    this.#sayAdded(added, () => {
      if (this.place.at === 'topic' && this.place.id === added.topicId) this.goHome()
    })
    return true
  }

  /** How far a deck has got. Null when nothing answered, which says nothing
   *  about the deck: it goes on where the vault is, and is asked about again. */
  async #deckProgress(job: string): Promise<PracticeDeckProgress | null> {
    try {
      return await api.practiceDeckProgress(job)
    } catch (e) {
      const unreached = e instanceof VaultError && ['network', 'unreachable'].includes(e.code)
      if (unreached) return null
      throw e
    }
  }

  async importChapter(chapter: {
    fileId: FileId
    section: number | null
    label: string
    make: PracticeImportMakes
    topicId: PracticeTopicId | null
  }): Promise<boolean> {
    return this.#changed(() => api.importPracticeChapter(chapter))
  }

  async importText(text: string, topicId: PracticeTopicId | null): Promise<boolean> {
    return this.#changed(async () => {
      const { cards, cases } = await api.importPracticeText(text, topicId)
      const said = [cards && plural(cards, 'card'), cases && plural(cases, 'case')]
      notify.success(`Imported ${said.filter(Boolean).join(' and ')}`)
    })
  }

  // ── what the above are made of ───────────────────────────────────────

  /** Do something, and say under it what went wrong. Null when it did. */
  async #act<T>(run: () => Promise<T>): Promise<T | null> {
    this.problem = null
    try {
      return await run()
    } catch (e) {
      await this.#failed(e)
      return null
    }
  }

  async #failed(e: unknown): Promise<void> {
    if (isLocked(e)) await handle(e)
    else this.problem = errorMessage(e)
  }

  /** A write that changes the lists. */
  async #changed(run: () => Promise<unknown>): Promise<boolean> {
    const done = await this.#act(async () => {
      await this.#writes.track(run())
      return true
    })
    if (!done) return false
    await this.reload()
    return true
  }

  /** A write that answers with the item as it now is. */
  async #onItem(id: PracticeItemId, run: () => Promise<PracticeItem>): Promise<boolean> {
    const item = await this.#act(() => this.#writes.track(run()))
    if (!item) return false
    this.#land(id, item)
    return true
  }

  /** Draw what a write answered with, over any read begun before it. */
  #land(id: PracticeItemId, item: PracticeItem): void {
    if (this.place.at !== 'item' || this.place.id !== id) return
    this.#itemGen.next()
    this.#show(item)
  }

  /** Something new that has a page of its own: go to it. */
  async #begin(run: () => Promise<PracticeItem>): Promise<boolean> {
    const item = await this.#act(() => this.#writes.track(run()))
    if (!item) return false
    this.sheet = null
    this.openItem(item.id)
    return true
  }

  async #speak(
    text: string,
    run: () => Promise<PracticeItem>,
    id: PracticeItemId,
  ): Promise<boolean> {
    if (this.#sending[id] !== undefined || !text.trim()) return false
    this.#sending[id] = text.trim()
    const done = await this.#onItem(id, run)
    delete this.#sending[id]
    return done
  }

  async #check(answering: Answering, run: () => Promise<PracticeCheck>): Promise<void> {
    if (answering.stage !== 'asked' || !answering.said.trim()) return
    answering.stage = 'checking'
    answering.problem = null
    try {
      const check = await run()
      answering.check = check
      answering.grade = check.grade
    } catch (e) {
      if (isLocked(e)) return void (await handle(e))
      // No model, or none in time: the answer is there to compare with.
      answering.problem = errorMessage(e)
    }
    answering.stage = 'told'
  }

  #ask(title: string, detail: string, label: string, run: () => Promise<void>): void {
    this.question = {
      title,
      detail,
      options: [
        {
          label,
          danger: true,
          run: () => {
            this.question = null
            void this.#act(run)
          },
        },
      ],
      cancel: () => (this.question = null),
    }
  }
}

export const practice = new PracticeState()

// The first run: which screen a new person is on, what they finished or
// passed over, and what is kept of it (apps switched off, the interview's
// answers). See docs/plans/onboarding.md.
//
// The record itself lives on `app.setup`, because the shell decides the
// screen from it and `canShow` reads the switched-off apps; this store is
// everything else. Every write goes through `save_setup_progress`, whole, and
// replaces `app.setup` with what the vault kept.
//
// CONTRACT (fixed public names; the wizard's components code against them):
// STEPS, StepId, StepProps, onboarding.{step, steps, busy, error, load,
// complete, skip, back, goTo, finish, skipAll, rerun, pending, dismiss,
// setAppOff, isAppOff, saveAnswers, answers, invited, household, devices}.

import { tick } from 'svelte'
import { api, hasShell, isMock, mobileShell } from '../api'
import { agent } from '../assistant/agent.svelte'
import { app } from '../state.svelte'
import { errorMessage } from '../errors'
import { languageName } from '../locale'
import type { InterviewAnswers, SetupProgress } from '../types'

/** The screens after the vault exists, in order. */
export type StepId = 'you' | 'apps' | 'accounts' | 'ai' | 'computer' | 'morning' | 'goals' | 'done'

/**
 * Each screen, with what Home's list calls it when it was passed over, and how
 * long it takes there.
 *
 * The ids are kept in the vault, so an old one keeps its meaning: a setup left
 * half done by an earlier version goes on at the first screen it has not seen.
 * Apps comes before the rest because it decides which of them there are, and
 * mail before AI, so that messages arrive while the rest is answered.
 */
export const STEPS: { id: StepId; todo: string; about: string; minutes: number }[] = [
  {
    id: 'you',
    todo: 'Tell Jatayu your name',
    about: 'And your town, for the weather.',
    minutes: 1,
  },
  { id: 'apps', todo: 'Choose your apps', about: 'Only the ones you pick are shown.', minutes: 1 },
  { id: 'accounts', todo: 'Add your mail and calendar', about: '', minutes: 3 },
  {
    id: 'ai',
    todo: 'Connect an AI provider',
    about: 'So Jatayu can answer, sort and write.',
    minutes: 3,
  },
  {
    id: 'computer',
    todo: 'Let Jatayu use this computer',
    about: 'Open apps, see the screen, use the mouse and keyboard.',
    minutes: 1,
  },
  { id: 'morning', todo: 'Set up your morning brief', about: 'Your day on one page.', minutes: 1 },
  {
    id: 'goals',
    todo: 'Say what matters to you',
    about: 'Jatayu plans your days around it.',
    minutes: 1,
  },
  { id: 'done', todo: '', about: '', minutes: 0 },
]

/** In `done` once somebody has been through these screens: who the first
 *  week's suggestions on Home are for (`more.ts`). */
export const FIRST_RUN = 'first-run'

/** In `done` once setup was asked for again: its screens then start from what
 *  is set, not from what suits somebody new. */
const AGAIN = 'again'

/**
 * What every screen is handed. It draws its own `Stage`, does its own saving,
 * and calls `done` once what it set is kept or `skip` to pass over it.
 */
export interface StepProps {
  done: () => void | Promise<void>
  skip: () => void | Promise<void>
  /** To the screen before, or nothing on the first. */
  onback: (() => void) | null
  /** Which screen this is, of how many. */
  at: number
  of: number
}

/** An empty set of answers: every question unanswered, but for the language
 *  to reply in, which the computer's own setting already says. */
export function emptyAnswers(): InterviewAnswers {
  return {
    callMe: '',
    city: '',
    tone: [],
    push: '',
    dislikes: '',
    language: languageName(),
    interests: [],
    interestsMore: '',
    wake: '',
    sleep: '',
    workDays: [],
    workStart: '',
    workEnd: '',
    scheduleMore: '',
    family: [],
    familyMore: '',
    priorities: '',
    hobbies: [],
    hobbiesMore: '',
    soulMore: '',
  }
}

/**
 * The record, filled in. A vault with none was made before the wizard and set
 * up by hand long ago, so it reads as finished and its card as put away: the
 * first thing written for it -- an app switched off in Settings -- must not
 * bring the wizard up at the next start. "Run setup again" says otherwise in
 * so many words.
 */
function withDefaults(p: SetupProgress | null): SetupProgress {
  return {
    done: [],
    skipped: [],
    finished: p == null,
    dismissed: p == null,
    audience: 'justMe',
    devices: false,
    appsOff: [],
    ...(p ?? {}),
  }
}

class Onboarding {
  /** The step showing. */
  step = $state<StepId>('you')
  /** A write in flight. */
  busy = $state(false)
  /** The step `rerun` asked for, which `load` opens instead of working one out. */
  #asked: StepId | null = null
  error = $state<string | null>(null)

  /** The record, never null inside the wizard. */
  get progress(): SetupProgress {
    return withDefaults(app.setup)
  }

  /** Setup was asked for again, on a vault that is already lived in. */
  get again(): boolean {
    return this.progress.done.includes(AGAIN)
  }

  /** Joined somebody else's server: AI defaults to the server's models. */
  get invited(): boolean {
    return app.onSharedServer
  }

  /** Chose "me and others" on the first screen. */
  get household(): boolean {
    return this.progress.audience === 'household'
  }

  /** Chose to use this Jatayu from other devices. */
  get devices(): boolean {
    return this.progress.devices
  }

  /** The interview's last answers, or empty ones. */
  get answers(): InterviewAnswers {
    return { ...emptyAnswers(), ...(this.progress.answers ?? {}) }
  }

  /** The screens this person is shown, in order. */
  get steps(): StepId[] {
    return this.shown.map((s) => s.id)
  }

  /** `STEPS` as this person is shown them: Accounts while Mail or the Calendar
   *  is one of their apps, or on a phone, whose contacts are offered there;
   *  the computer's and the brief once there is an assistant, and what
   *  matters while there is somewhere to keep a goal. */
  get shown(): typeof STEPS {
    const mail = this.wantsMail
    const calendar = this.wantsCalendar
    const contacts = this.offersContacts
    return STEPS.filter((s) => {
      if (s.id === 'accounts') return mail || calendar || contacts
      if (s.id === 'computer') return this.offersComputer
      if (s.id === 'morning') return agent.ready
      if (s.id === 'goals') return app.canShow('todo')
      return true
    }).map((s) => {
      if (s.id !== 'accounts' || (mail && calendar)) return s
      if (mail) return { ...s, todo: 'Add your mail' }
      if (calendar) return { ...s, todo: 'Add your calendar' }
      return { ...s, todo: 'Add your contacts', about: 'The people on this phone.', minutes: 1 }
    })
  }

  /** The desktop app on a vault of its own, with an assistant that could use
   *  the computer. */
  get offersComputer(): boolean {
    const desktop = (hasShell && !mobileShell) || isMock
    return (
      desktop && app.can('runPrograms') && app.boot?.local !== false && !app.remote && agent.ready
    )
  }

  /** The phone app has the phone's contacts to offer, on a vault that has a
   *  Library to put them in. */
  get offersContacts(): boolean {
    return mobileShell && app.supportsLibrary
  }

  /** Mail is one of their apps, on a vault that has mail. */
  get wantsMail(): boolean {
    return app.supportsMail && !this.isAppOff('mail')
  }

  /** The Calendar is one of their apps, on a vault that has calendars. */
  get wantsCalendar(): boolean {
    return app.supportsCalendar && !this.isAppOff('calendar')
  }

  /** Skipped and never since done: what the "Finish setting up" card offers. */
  get pending(): StepId[] {
    const p = this.progress
    return this.steps.filter((s) => s !== 'done' && p.skipped.includes(s) && !p.done.includes(s))
  }

  /** Open the wizard where it was left: the first step neither done nor
   *  skipped. Which steps there are depends on whether the assistant is on, so
   *  that is read first: a setup closed on the brief comes back to it. */
  async load() {
    await agent.loadSettings()
    if (this.#asked) {
      this.step = this.#asked
      this.#asked = null
      return
    }
    const p = this.progress
    this.step =
      this.steps.find((s) => s !== 'done' && !p.done.includes(s) && !p.skipped.includes(s)) ??
      'done'
  }

  /** The last write asked for, which the next one waits behind. */
  #saving: Promise<unknown> = Promise.resolve()

  /**
   * Write `patch` into the record, whole. Writes go one at a time, and a patch
   * given as a function is worked out from the record the write before left:
   * two apps ticked off in quick succession each read the record before either
   * was saved, and the second save put the first app back on.
   */
  save(
    patch: Partial<SetupProgress> | ((p: SetupProgress) => Partial<SetupProgress>),
  ): Promise<void> {
    const write = async () => {
      this.busy = true
      this.error = null
      try {
        const p = this.progress
        app.setup = await api.saveSetupProgress({
          ...p,
          ...(typeof patch === 'function' ? patch(p) : patch),
        })
      } catch (e) {
        this.error = errorMessage(e)
        throw e
      } finally {
        this.busy = false
      }
    }
    const written = this.#saving.then(write, write)
    this.#saving = written.catch(() => {})
    return written
  }

  private next(from: StepId) {
    const at = this.steps.indexOf(from)
    this.step = this.steps[Math.min(at + 1, this.steps.length - 1)] ?? 'done'
  }

  /** `step` is done: keep that, and move on. */
  async complete(step: StepId) {
    await this.save((p) => ({
      done: p.done.includes(step) ? p.done : [...p.done, step],
      skipped: p.skipped.filter((s) => s !== step),
    }))
    this.next(step)
  }

  /** `step` is passed over: keep that for the card, and move on. */
  async skip(step: StepId) {
    await this.save((p) => ({
      skipped: p.skipped.includes(step) ? p.skipped : [...p.skipped, step],
    }))
    this.next(step)
  }

  back() {
    const at = this.steps.indexOf(this.step)
    if (at > 0) this.step = this.steps[at - 1] ?? this.step
  }

  goTo(step: StepId) {
    this.step = step
  }

  /** It is over: go to Home, or to `then`, the thing chosen to start with. */
  async finish(then?: () => unknown) {
    await this.save((p) => ({ finished: true, done: [...new Set([...p.done, FIRST_RUN])] }))
    await this.land()
    await then?.()
  }

  /** Out of the wizard, onto Home -- or the journal, which is never off. */
  private async land() {
    // Chosen before the window is drawn, so it opens on it and nothing that
    // starts with the window can put another app there first.
    app.setSection(app.canShow('overview') ? 'overview' : 'journal')
    app.screen = 'main'
    await tick()
  }

  /** "Skip setup": everything not done yet is skipped, and the wizard closes. */
  async skipAll() {
    await this.save((p) => {
      const rest = this.steps.filter((s) => s !== 'done' && !p.done.includes(s))
      return { finished: true, skipped: [...new Set([...p.skipped, ...rest])] }
    })
    await this.land()
  }

  /** Settings → General → "Set up again", or a row of Home's list: open it at `step`. */
  async rerun(step: StepId = 'you') {
    await this.save((p) => ({
      finished: false,
      dismissed: false,
      done: this.again ? p.done : [...p.done, AGAIN],
    }))
    this.step = step
    this.#asked = step
    app.screen = 'onboarding'
  }

  /** A row of Home's list has been dealt with: it does not come back. */
  async tookUp(id: string) {
    await this.save((p) => ({ done: p.done.includes(id) ? p.done : [...p.done, id] }))
  }

  /** Put Home's list away. */
  async dismiss() {
    await this.save({ dismissed: true })
  }

  isAppOff(section: string): boolean {
    return section !== 'journal' && this.progress.appsOff.includes(section)
  }

  async setAppOff(section: string, off: boolean) {
    if (section === 'journal') return
    await this.save((p) => {
      const rest = p.appsOff.filter((s) => s !== section)
      return { appsOff: off ? [...rest, section] : rest }
    })
    // The app showing was just switched off: leave it for one that is on.
    if (off && app.section === section) {
      if (!(await app.goTo('overview'))) await app.goTo('journal')
    }
  }

  /** Keep the interview's answers, so a re-run starts from them. */
  async saveAnswers(answers: InterviewAnswers) {
    await this.save({ answers })
  }
}

export const onboarding = new Onboarding()

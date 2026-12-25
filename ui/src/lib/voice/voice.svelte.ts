// Talking to the assistant out loud: the session the bar above the composer
// draws, and the one place that listens to it.
//
// A session lives in the desktop shell -- it has the microphone and the
// speakers -- and tells this window what it is doing over a channel
// (`voiceStart`, `VoiceEvent`); in a browser on web access, the page holds
// the microphone and speakers itself (`web-voice.ts`). Everything said and answered goes into the
// open conversation like anything typed, so this store does not keep a thread
// of its own: it forwards what it hears to `agent.svelte.ts`, which draws the
// turns, and keeps only what the bar needs -- whether there is a session, what
// it is doing, whether it is muted, and why it failed.
//
// A session is one thread's. Opening another thread, or locking the vault,
// ends it, because the words that follow would land in the wrong place.
//
// It shares the speakers with the player, so a session pauses what is
// playing -- a podcast, a film, a story read aloud -- and, once it ends,
// picks it up again where it was if Settings → Feed says to
// (`player.pauseForVoice`, `player.resumeAfterVoice`). The player is where
// one is begun from, too: `askAboutPlaying`.
//
// See `docs/plans/voice.md` and `docs/plans/podcasts.md`.

import { agent } from '../assistant/agent.svelte'
import { api, hasShell, isMock, isWeb, onPhoneCallVoice, onVoiceMuted, voiceStart } from '../api'
import { appLock } from '../phone/applock.svelte'
import { browserCanTalk } from './web-voice'
import { microphoneAllowed, MIC_REFUSED } from './mic'
import { toWire } from '../shell/onscreen'
import { player } from '../player/player.svelte'
import { inTheHand, phone } from '../phone/phone.svelte'
import { onScreenNow } from '../shell/screen.svelte'
import { app, errorMessage, isLocked, quietly } from '../state.svelte'
import { dictation } from './dictation.svelte'
import {
  FROZEN_FOR_MS,
  carryOnExpired,
  endedWhileHidden,
  shouldCarryOn,
  type Remembered,
  type Situation,
} from './voice-resume'
import type { ConversationId, OnScreen, VoiceEvent, VoiceState } from '../types'

/** How long a Stop waits for the session to say it has ended before the bar
 *  goes anyway. The shell answers Stop after the session is wound up, so this
 *  is only for one that never says. */
const ENDED_GRACE_MS = 3000

/** What is on screen now, as the service is told it. */
function screenNow(): OnScreen {
  const { app: section, showing } = onScreenNow()
  return toWire(section, showing)
}

class VoiceSession {
  /** A session is running or starting. */
  active = $state(false)
  /** What it is doing; `null` when there is no session. */
  state = $state<VoiceState | null>(null)
  muted = $state(false)
  /** Why it could not start or why it ended, for the composer to show. */
  error = $state<string | null>(null)
  /** The session is being started again by itself, after the page was hidden
   *  and the conversation was cut off: the bar says so rather than the error. */
  carryingOn = $state(false)

  /** The thread the session is in. */
  #conversation: ConversationId | null = null
  /**
   * Which session events are being listened to. Bumped whenever one ends, so
   * a straggler from the session before -- or an event that lands after the
   * bar has already gone -- changes nothing.
   */
  #run = 0
  /** The run that is a session the phone shell started (`adopt`), whose
   *  events arrive as `phone-call-voice` rather than on a channel of ours. */
  #adopted: number | null = null
  /** Whether `phone-call-voice` is listened to yet: once, the first adoption. */
  #hearingCalls = false
  /** Stop has been asked for, and the session has not said it is over. */
  #stopping = false
  #grace: ReturnType<typeof setTimeout> | null = null

  /** A conversation that ended because the page was hidden, to carry on when
   *  it is seen again (`voice-resume.ts`). */
  #remembered: Remembered | null = null
  /** How many times the page has been hidden, so carrying on is tried once
   *  for each and never loops. */
  #hiding = 0
  #triedHiding: number | null = null
  /** When the page last became visible, or `null` while it is hidden. */
  #visibleSince: number | null =
    typeof document === 'undefined' || document.visibilityState === 'visible' ? Date.now() : null

  constructor() {
    // Gone with the key: a session reads the vault aloud.
    app.onLock(() => this.#lock())
    // A conversation going on counts as the person being there, on a phone,
    // so the screen lock does not end it -- and neither does the first tick
    // after the page woke up, while one is still to be carried on. Only that
    // tick: one cut off in a pocket is not somebody there.
    app.keepAwakeWhile(
      () =>
        this.active ||
        (this.#remembered !== null &&
          this.#visibleSince !== null &&
          Date.now() - this.#visibleSince < FROZEN_FOR_MS),
    )
    if (typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', () => this.#visibility())
    }
    // Behind the app lock's cover nothing is carried on: nobody has shown yet
    // that they may hear it. Once the cover is down, it is.
    appLock.onUncovered(() => this.#carryOn())
    // Muted or unmuted on the phone's Dynamic Island or Live Update: the
    // session already has it, so only the button here follows.
    onVoiceMuted((muted) => {
      if (this.active) this.muted = muted
    })
    // A reactive scope with no component to own it, as `tray.svelte.ts`'s.
    // Watches the open thread, which is also checked when an event arrives.
    $effect.root(() => {
      $effect(() => {
        this.#followThread()
      })
    })
  }

  /** This window can talk at all: the app, on a vault of its own or on
   *  another computer's -- a phone always is -- whose assistant then hears
   *  this machine's microphone (`jatayu_server::voice`). A browser on web
   *  access holds the microphone itself (`web-voice.ts`), where it can: a
   *  secure page with the audio pieces voice mode needs. */
  get available(): boolean {
    return isMock || hasShell || (isWeb && browserCanTalk())
  }

  /** What the bar says, in a few words. Empty when there is no session. */
  get label(): string {
    switch (this.state) {
      case 'starting':
        return this.carryingOn ? 'Carrying on…' : 'Starting…'
      case 'listening':
        return this.muted ? 'Microphone off' : 'Listening'
      case 'hearing':
        return 'Listening'
      case 'understanding':
        return 'Working it out…'
      case 'thinking':
        return 'Thinking…'
      case 'speaking':
        return 'Speaking'
      case 'asking':
        return 'Say yes or no'
      case 'waitingForClick':
        // A phone is touched, not clicked.
        return phone.on ? 'Waiting for your tap' : 'Waiting for your click'
      case 'interrupted':
        // A call, or another app, has the microphone: back when it is.
        return 'Paused while the microphone is in use'
      case null:
        return ''
    }
  }

  async start(): Promise<void> {
    if (this.active) return
    this.error = null
    if (!this.available) {
      this.error = isWeb
        ? 'This browser can’t use the microphone here.'
        : 'Voice chat needs the Jatayu app.'
      return
    }
    if (!(await microphoneAllowed())) {
      this.error = MIC_REFUSED
      return
    }
    const conversation = agent.conversationId
    if (!conversation) {
      this.error = 'No chat is open. Try again in a moment.'
      return
    }
    // A typed turn is mid-flight: its reply is streaming into the thread, and
    // a spoken one beside it would interleave with it.
    if (agent.busy) {
      this.error = 'Wait for Jatayu to finish answering first.'
      return
    }

    this.#conversation = conversation
    const run = ++this.#run
    this.active = true
    agent.talking = true
    this.state = 'starting'
    this.muted = false
    // Whatever was to be carried on, this is it.
    this.#remembered = null
    // The speakers are the session's now. Before the screen is described to
    // it, so what was playing is said to be paused.
    player.pauseForVoice()
    try {
      await voiceStart(conversation, screenNow(), (event) => this.#hear(run, event))
    } catch (e) {
      // It may already have ended, and said why, on the channel.
      if (run === this.#run) this.#reset(isLocked(e) ? null : errorMessage(e))
      await quietly(e)
    }
  }

  /**
   * Show a session the phone shell started by itself -- a call answered on
   * the phone's own ringing, possibly with the screen locked -- as running in
   * `conversation`. The shell holds the session; this only draws the bar, so
   * Stop and Mute reach it like any other, and nothing is started here.
   * Whether it was taken: not while another session is running, nor with no
   * conversation to show it in.
   */
  adopt(conversation: ConversationId | null): boolean {
    if (this.active || !conversation) return false
    this.error = null
    this.#conversation = conversation
    this.#run += 1
    this.#adopted = this.#run
    if (!this.#hearingCalls) {
      this.#hearingCalls = true
      onPhoneCallVoice((event) => {
        if (this.#adopted !== null && this.#adopted === this.#run) this.#hear(this.#run, event)
      })
    }
    this.active = true
    agent.talking = true
    this.state = 'listening'
    this.muted = false
    this.#remembered = null
    player.pauseForVoice()
    return true
  }

  /**
   * The call that was being shown ended on the phone: put the bar away. Only
   * a session that was adopted: one the person started here is theirs.
   */
  release(): void {
    if (!this.active || this.#adopted === null || this.#adopted !== this.#run) return
    this.#reset(null)
  }

  /**
   * Ask about what is playing, from the player: the assistant is opened
   * beside the app -- the player's panel stands over the rail's place, so it
   * is put away -- and a conversation begins in an everyday chat. `start`
   * pauses what is playing and tells the session where it was.
   *
   * A failure is not reported here: an assistant that is not set up shows
   * the rail's own screen for it, and a session that would not start leaves
   * `error`, drawn above the composer.
   */
  async askAboutPlaying(): Promise<void> {
    if (this.active || !agent.supported) return
    player.expanded = false
    // The Assistant app draws the thread over the whole window, with no rail.
    if (!agent.open && app.section !== 'assistant') await agent.toggle()
    if (!agent.conversationId) await agent.load()
    if (!agent.ready) return
    if (!(await agent.openRegular())) {
      this.error = 'Wait for Jatayu to finish answering first.'
      return
    }
    await this.start()
  }

  async stop(): Promise<void> {
    if (!this.active || this.#stopping) return
    this.#stopping = true
    const run = this.#run
    try {
      await api.voiceStop()
    } catch (e) {
      if (run === this.#run) this.#reset(isLocked(e) ? null : errorMessage(e))
      await quietly(e)
      return
    }
    if (run !== this.#run) return
    // The session answers Stop with `ended`, which is what puts everything
    // back. Should it not, the bar does not stay up over a session that is
    // over.
    if (this.#grace) clearTimeout(this.#grace)
    this.#grace = setTimeout(() => {
      if (run === this.#run) this.#reset(null)
    }, ENDED_GRACE_MS)
  }

  async toggleMute(): Promise<void> {
    if (!this.active) return
    const muted = !this.muted
    // At once, so the button answers the click; put back if it did not take.
    this.muted = muted
    try {
      await api.voiceSetMuted(muted)
    } catch (e) {
      this.muted = !muted
      this.error = errorMessage(e)
      await quietly(e)
    }
  }

  /**
   * Tell a conversation the talk key or the wake word began what this window
   * shows, as voice mode here is told whenever somebody starts to speak: "get
   * that article and write a snippet of it here" can then mean the one open
   * in the Feed. The shell's session takes it as the window's own would
   * (`voice_set_screen` reaches whichever session there is).
   */
  shareScreen(): void {
    void api.voiceSetScreen(screenNow()).catch(quietly)
  }

  /** One thing the session reported. */
  #hear(run: number, event: VoiceEvent) {
    if (run !== this.#run || !this.active) return
    // Checked here as well as by the effect: a spoken turn must never be
    // drawn into a thread it was not said in. `ended` always gets through.
    if (event.type !== 'ended' && this.#followThread()) return
    switch (event.type) {
      case 'state':
        this.state = event.state
        // What they are looking at when they start to speak is what they will
        // be talking about.
        if (event.state === 'hearing') void api.voiceSetScreen(screenNow()).catch(quietly)
        break
      case 'heard':
        this.error = null
        agent.beginSpoken(event.text)
        break
      case 'agent':
        agent.applySpoken(event.event)
        break
      case 'replyCut':
        agent.cutSpoken(event.messageId, event.text)
        break
      case 'trouble':
        // The session carries on, so the bar stays.
        this.error = event.message
        break
      // Only a conversation from the talk key or the wake word can type, so
      // only one of those ever dictates.
      case 'dictation':
      case 'typed':
        break
      case 'ended': {
        // Cut off while the page was hidden: not the person's doing, so the
        // conversation is remembered and picked up once it is seen again.
        const carry = this.#remember(event.error)
        this.#reset(carry ? null : event.error, carry ? null : true)
        if (carry) queueMicrotask(() => this.#carryOn())
        // The thread has a title now, and has moved to the top of the list.
        void agent.refreshThreads()
        break
      }
    }
  }

  /** What the page is like now, for the rules in `voice-resume.ts`. */
  #situation(): Situation {
    return {
      remembered: this.#remembered,
      now: Date.now(),
      visible: typeof document === 'undefined' || document.visibilityState === 'visible',
      openConversation: agent.conversationId,
      busy: this.active || dictation.active,
      locked: app.screen !== 'main',
      triedHiding: this.#triedHiding,
    }
  }

  /**
   * A session has ended with `error`: keep the conversation if it ended
   * because the page was hidden, and the person did not stop it. Whether it
   * was kept.
   */
  #remember(error: string | null): boolean {
    this.#remembered = null
    const conversation = this.#conversation
    if (!conversation || this.#stopping || app.screen !== 'main') return false
    // A computer's page is not suspended: what ended there has ended, and a
    // microphone that came on by itself on returning to a tab would be a
    // surprise.
    if (!inTheHand()) return false
    const hidden = typeof document !== 'undefined' && document.visibilityState === 'hidden'
    const now = Date.now()
    if (!endedWhileHidden({ error, hidden, visibleSince: this.#visibleSince, now })) return false
    this.#remembered = {
      conversation,
      at: now,
      muted: this.muted,
      hiding: this.#hiding,
      error: error ?? '',
    }
    return true
  }

  #visibility() {
    if (document.visibilityState === 'hidden') {
      this.#hiding += 1
      this.#visibleSince = null
      return
    }
    this.#visibleSince = Date.now()
    this.#carryOn()
  }

  /**
   * Start the remembered conversation again, if it is time: the page is
   * visible, within fifteen minutes, in the conversation still open with
   * nothing else using the microphone, the vault unlocked, and not tried yet
   * in this hiding. When it cannot be, what it ended with is shown after all;
   * when starting fails, `start` shows why.
   */
  #carryOn() {
    const remembered = this.#remembered
    if (!remembered) return
    const now = this.#situation()
    // Hidden still: when it is seen again.
    if (!now.visible || appLock.covered) return
    if (!shouldCarryOn(now)) {
      this.#remembered = null
      if (
        !now.locked &&
        (carryOnExpired(now) || now.busy || this.#triedHiding === remembered.hiding)
      ) {
        this.error = remembered.error
      }
      // Not carried on after all: what it had paused is picked up now.
      if (!this.active) player.resumeAfterVoice(!now.locked && !dictation.active)
      return
    }
    this.#triedHiding = remembered.hiding
    this.#remembered = null
    void this.#startAgain(remembered)
  }

  async #startAgain(remembered: Remembered) {
    this.carryingOn = true
    try {
      await this.start()
    } finally {
      this.carryingOn = false
    }
    // It would not start: what the one before had paused is picked up.
    if (!this.active) player.resumeAfterVoice()
    if (this.active && remembered.muted) await this.toggleMute()
  }

  /**
   * Stop if the thread on screen is no longer the one being talked in.
   * Whether it did.
   */
  #followThread(): boolean {
    if (!this.active || agent.conversationId === this.#conversation) return false
    void this.stop()
    return true
  }

  /** Back to nothing, keeping `error` for the composer to show. `pickUp` is
   *  false for a lock, which leaves nothing to carry on. */
  #reset(error: string | null, pickUp: boolean | null = true) {
    this.#run += 1
    this.#adopted = null
    this.#stopping = false
    if (this.#grace) clearTimeout(this.#grace)
    this.#grace = null
    this.active = false
    agent.talking = false
    this.state = null
    this.muted = false
    this.error = error
    this.#conversation = null
    this.carryingOn = false
    agent.endSpoken()
    // The speakers are free again.
    if (pickUp !== null) player.resumeAfterVoice(pickUp)
  }

  #lock() {
    this.#remembered = null
    if (this.active) void api.voiceStop().catch(() => {})
    this.#reset(null, false)
  }
}

export const voice = new VoiceSession()

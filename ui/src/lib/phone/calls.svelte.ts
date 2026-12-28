// A call ringing the person's phone, as this window shows it: the full-screen
// Answer / Decline card (`IncomingCall.svelte`), and what answering does.
//
// The server half is `jatayu_service::push::calls`. A call reaches a window
// two ways:
//
// - **The app is open**: a `ring` event (`onRing`) says a call is ringing,
//   and again when it has stopped -- answered elsewhere, declined, or given
//   up on after its forty-five seconds.
// - **A notification was tapped**: the service worker opens the app on
//   `/?call=<id>&token=<token>` (or tells the open app to). The token holds
//   the call a little longer while this page signs in (`/web/ring`), and the
//   card is shown once it has. The phone app's notification carries no token
//   -- Apple sees the push -- so once signed in the page asks the computer to
//   hold the call itself (`hold_call`), then shows the card.
//
// A tapped notification can also be about anything else it names: a chat, a
// notice (Activity, at that notice), a page of Settings, or an app
// and the record in it (`open-record.ts`). Every one opens something: an
// address that says nothing known shows the recent notifications. One that
// also carries `from` says why it opened, once it has (`arrived.svelte.ts`).
//
// Answering is always a tap on the card, never automatic: a browser only lets
// a page start sound from somebody's tap, and voice mode is sound. The tap
// asks `answer_call`, opens the assistant in the call's conversation, and
// starts voice mode there; the computer then has the assistant say why it
// called.
//
// On the phone app a call can also be answered on the phone's own ringing
// (CallKit on an iPhone, the full-screen call notification on Android), with
// the screen locked. The shell then asks the computer to answer and starts
// voice mode itself, and tells this page with `phone-call`: `answered` opens
// the assistant in the call's conversation with voice mode shown as already
// running, `ended` puts it away. Nothing is asked or started from here.

import { tick, untrack } from 'svelte'
import { agent } from '../assistant/agent.svelte'
import { assistant } from '../assistant/assistant.svelte'
import { api, isWeb, mobileShell, onPhoneCall, onRing } from '../api'
import { APP_ORDER } from '../apps'
import { hasOpening, openedBy, RECENT, withoutOpening, type Opened } from '../shell/open-address'
import { openRecord } from '../shell/open-record'
import { openSessions } from '../sessions/go'
import { arrived } from '../notices/arrived.svelte'
import { noticePart } from '../notices/notices'
import { panels } from '../ui/panels.svelte'
import { details } from './phone.svelte'
import { app, errorMessage, handle, quietly } from '../state.svelte'
import type { ConversationId, PhoneCall, Ring } from '../types'
import { notify } from '../ui/notify.svelte'
import { voice } from '../voice/voice.svelte'
import { warmBrowserVoiceAudio } from '../voice/web-voice'

/** How long Answer waits for a voice session that was running to end. */
const STOP_WAIT_MS = 3_500

/** How long a tapped chat waits for a reply still being written elsewhere. */
const BUSY_WAIT_MS = 8_000

/** A call this page was opened on, from its notification. */
interface Call {
  call: string
  /** Absent for the phone app's: its page holds the call itself. */
  token: string | null
}

class Calls {
  /** The call ringing now, if one is. */
  ringing = $state<Ring | null>(null)
  /** Answer was tapped, and voice mode is on its way. */
  answering = $state(false)
  /** Why the last answer did not go through, for the card. */
  error = $state<string | null>(null)

  #opened: Call | null = null
  /** What else a tapped notification was about, to open once signed in. */
  #target: Opened | null = null
  /** Calls answered or declined here: never shown again, whatever a late
   *  answer to `ringing_calls` says. */
  #decided = new Set<string>()
  /** Which catch-up is the latest; an older one's answer is dropped. */
  #asked = 0
  /** A call the phone answered natively, to show once signed in. */
  #answeredOnPhone: { call: string; conversation: ConversationId | null } | null = null
  /** The call whose voice session this page is showing as running. */
  #adopted: string | null = null
  /** Calls the phone has said ended. */
  #ended = new Set<string>()

  constructor() {
    onRing((ring) => this.#heard(ring))
    if (mobileShell) {
      onPhoneCall((event) => this.#phoneCall(event))
      // One answered or ended before this page listened.
      void api
        .phoneTakeCall()
        .then((event) => {
          if (event) this.#phoneCall(event)
        })
        .catch(quietly)
    }
    app.onLock(() => {
      this.ringing = null
      this.answering = false
      this.error = null
      this.#answeredOnPhone = null
      this.#adopted = null
    })
    // Signed in, or back from the lock screen: whatever rang meanwhile, and
    // the call this page was opened on.
    $effect.root(() => {
      $effect(() => {
        if (app.screen === 'main') untrack(() => void this.#catchUp())
      })
    })
  }

  /**
   * An address a notification opened, or asked the open app to open
   * (`public/sw.js`, or the phone app's own notification): a call to pick
   * up, or a chat, a notice, a page of Settings or a record to show. Only an
   * address of this page's own is followed; one that says nothing known
   * shows the recent notifications, so that a tap never does nothing. The
   * page's own address is tidied afterwards, so a reload does not do it again.
   */
  openAddress(address: string) {
    const opened = openedBy(address, location.origin) ?? openedBy(RECENT, location.origin)
    if (opened?.call) this.openedOn(opened.call.id, opened.call.token)
    else if (opened) {
      this.#target = opened
      this.#openWhenSignedIn()
    }
  }

  /** A call to pick up, from its notification. */
  openedOn(call: string, token: string | null) {
    this.#opened = { call, token }
    // Held for the sign-in, before anything else -- the ring would
    // otherwise run out while a password is typed. The phone app has no
    // token and no sign-in to wait out: it asks once it is in.
    if (token) {
      void fetch('/web/ring', {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json', 'X-Jatayu-Web': '1' },
        body: JSON.stringify({ call, token, action: 'opening' }),
      }).catch(() => {})
    }
    this.#openWhenSignedIn()
  }

  #openWhenSignedIn() {
    if (app.screen === 'main') void this.#catchUp()
  }

  #heard(ring: Ring) {
    if (this.#decided.has(ring.id)) return
    if (ring.ringing) {
      this.ringing = ring
      this.error = null
    } else if (this.ringing?.id === ring.id && !this.answering) {
      this.ringing = null
      closeNotification(ring.id)
    }
  }

  /** The phone's own ringing answered or ended a call. */
  #phoneCall(event: PhoneCall) {
    this.#decided.add(event.call)
    if (this.ringing?.id === event.call) {
      this.ringing = null
      this.answering = false
      closeNotification(event.call)
    }
    if (event.action === 'answered') {
      this.#answeredOnPhone = { call: event.call, conversation: event.conversation }
      this.#openWhenSignedIn()
    } else {
      this.#ended.add(event.call)
      if (this.#answeredOnPhone?.call === event.call) this.#answeredOnPhone = null
      if (this.#adopted === event.call) {
        this.#adopted = null
        voice.release()
      }
    }
  }

  /** Show a call the phone answered: its conversation, with voice already running. */
  async #showAnsweredOnPhone() {
    const answered = this.#answeredOnPhone
    this.#answeredOnPhone = null
    if (!answered) return
    if (answered.conversation) await openConversation(answered.conversation)
    else {
      if (!agent.open && app.section !== 'assistant') await agent.toggle()
      if (!agent.conversationId) await agent.load()
      // The phone's session runs in an everyday chat, so its bar is not put
      // over a pinned one that is still being answered.
      if (!(await agent.openRegular())) {
        this.error = 'Wait for Jatayu to finish answering first.'
        return
      }
    }
    // Ended while the conversation was opening.
    if (this.#ended.has(answered.call)) return
    if (voice.adopt(agent.conversationId)) this.#adopted = answered.call
  }

  async #catchUp() {
    void this.#showAnsweredOnPhone()
    const target = this.#target
    this.#target = null
    // Held here until the vault is open, `from` with it: the explanation is
    // made of what is in the vault, and follows what it explains.
    if (target) {
      void openTarget(target).then(() =>
        target.from ? arrived.explain(target.from, target) : undefined,
      )
    }
    const asked = ++this.#asked
    try {
      if (this.#opened && !this.#opened.token) await this.#hold(this.#opened.call)
      const ringing = (await api.ringingCalls()).filter((r) => !this.#decided.has(r.id))
      // Answered, declined or asked again meanwhile: this answer is old.
      if (asked !== this.#asked || this.answering) return
      const opened = this.#opened
      this.#opened = null
      const wanted = opened ? ringing.find((r) => r.id === opened.call) : undefined
      const ring = wanted ?? ringing[0]
      if (ring) this.ringing = ring
      else if (opened && !this.#decided.has(opened.call)) {
        this.error = opened.token ? 'You missed the call.' : 'That call has ended.'
      }
    } catch (e) {
      await quietly(e)
    }
  }

  /** Ask the computer to keep a call ringing for this signed-in app. A call
   *  that is over says so by not being among the ringing ones after. */
  async #hold(call: string) {
    try {
      await api.holdCall(call)
    } catch (e) {
      await quietly(e)
    }
  }

  /** Pick up: from a tap on Answer. */
  async answer() {
    const ring = this.ringing
    if (!ring || this.answering) return
    // Inside the tap, before anything is awaited: a browser starts audio
    // only from one, and voice mode opens a few round trips from now.
    if (isWeb) warmBrowserVoiceAudio()
    this.#decided.add(ring.id)
    this.#asked += 1
    this.answering = true
    this.error = null
    try {
      const { conversation } = await api.answerCall(ring.id)
      closeNotification(ring.id)
      // Already talking in the call's own thread: the computer told that
      // session what the call is about, and it is picked up.
      if (voice.active && conversation && agent.conversationId === conversation) {
        this.ringing = null
        return
      }
      // Already talking in another thread: that conversation ends first, so
      // the call's own can open in its place.
      if (voice.active) {
        await voice.stop()
        const until = Date.now() + STOP_WAIT_MS
        while (voice.active && Date.now() < until) await new Promise((r) => setTimeout(r, 100))
      }
      // The assistant on screen, in the call's conversation.
      if (conversation) await openConversation(conversation)
      else {
        if (!agent.open && app.section !== 'assistant') await agent.toggle()
        if (!agent.conversationId) await agent.load()
        if (!(await agent.openRegular())) {
          this.error = 'Wait for Jatayu to finish answering first.'
          this.ringing = null
          return
        }
      }
      this.ringing = null
      await voice.start()
      if (voice.error) this.error = voice.error
    } catch (e) {
      this.error = errorMessage(e)
      this.ringing = null
      await quietly(e)
    } finally {
      this.answering = false
    }
  }

  /** Not now: the computer writes it instead, and does not ring again. */
  async decline() {
    const ring = this.ringing
    if (!ring) return
    this.#decided.add(ring.id)
    this.#asked += 1
    this.ringing = null
    closeNotification(ring.id)
    try {
      await api.declineCall(ring.id)
    } catch (e) {
      await quietly(e)
    }
  }

  /** Put the card's message away. */
  dismiss() {
    this.error = null
  }
}

/** Show what a tapped notification was about. */
async function openTarget(opened: Opened) {
  const { conversation, notice, settings, app: named, item } = opened
  // Both would sit over whatever is opened underneath them.
  panels.closeSettings()
  panels.closePalette()
  if (conversation) return openConversation(conversation)
  if (notice) return panels.openSettings('activity', noticePart(notice))
  if (opened.sessions) return openSessions()
  if (settings) return panels.openSettings(settings.tab, settings.part)
  const section = APP_ORDER.find((s) => s === named)
  if (section) return openRecord(section, item ?? null)
  panels.openSettings('activity', 'recent')
}

/**
 * Show the assistant on `conversation`, as a tapped notification asks. It is
 * read again even when it is the one open: what the notification was about is
 * newer than what is on screen.
 */
async function openConversation(conversation: ConversationId) {
  try {
    panels.closeSettings()
    panels.closePalette()
    if (!app.canShow('assistant')) {
      notify.info('Jatayu is turned off here.')
      panels.openSettings('activity', 'recent')
      return
    }
    if (app.section === 'assistant') {
      assistant.pane = null
      // A phone shows the chat over the list only when told to.
      details.open('assistant')
    } else if (!agent.open) await agent.toggle()
    if (!agent.conversationId) await agent.load()
    const until = Date.now() + BUSY_WAIT_MS
    while (agent.busy && Date.now() < until) await new Promise((r) => setTimeout(r, 100))
    if (agent.busy) {
      // The one on screen is the one being written into: it is up to date.
      if (agent.conversationId !== conversation) {
        notify.info('A reply is still being written. Try that chat again when it’s done.')
      }
    } else if (!(await agent.openThread(conversation))) return
    await showLatest()
  } catch (e) {
    await handle(e)
  }
}

/** Scroll the chat to its newest message: one that was already open keeps the
 *  place it was read to. */
async function showLatest() {
  await tick()
  if (typeof document === 'undefined') return
  for (const log of document.querySelectorAll<HTMLElement>('.log.scroll')) {
    log.scrollTop = log.scrollHeight
  }
}

/** Take the call's notification down: the phone's list in the phone app, the service worker's elsewhere. */
function closeNotification(call: string) {
  if (mobileShell) {
    void api.clearNotifications([`call-${call}`]).catch(() => {})
    return
  }
  if (typeof navigator === 'undefined' || !('serviceWorker' in navigator)) return
  void navigator.serviceWorker
    .getRegistration()
    .then((r) => r?.getNotifications({ tag: `call-${call}` }))
    .then((shown) => shown?.forEach((n) => n.close()))
    .catch(() => {})
}

export const calls = new Calls()

/**
 * Start what a phone's web app needs once, as the page loads: the service
 * worker, the address a notification opened, and the worker's word when a
 * notification is tapped while the app is already open. Nothing outside the
 * web app.
 */
export function startCallsAndNotifications(register: () => unknown) {
  if (typeof window === 'undefined') return
  void register()
  if (hasOpening(location.search)) {
    calls.openAddress(location.href)
    history.replaceState(history.state, '', location.pathname + withoutOpening(location.search))
  }
  navigator.serviceWorker?.addEventListener('message', (event: MessageEvent) => {
    const data = event.data as { type?: unknown; address?: unknown } | null
    if (data?.type === 'jatayu:open' && typeof data.address === 'string') {
      calls.openAddress(data.address)
    }
  })
  // A listener added this way does not start the worker's messages by
  // itself everywhere; this does, and one sent before now is delivered.
  navigator.serviceWorker?.startMessages()
}

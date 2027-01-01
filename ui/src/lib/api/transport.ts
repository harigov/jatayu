// Which backend answers, and how a command or an event reaches it: the shell,
// web access or the mock. The rest of `api.ts` is built on what is here.

import { inShell, isIOS, userAgentAndroid } from '../platform'
import {
  VaultError,
  type AgentEvent,
  type Attachment,
  type CaptureStatus,
  type ChangeEvent,
  type ConversationId,
  type DictationEvent,
  type FileId,
  type ListenEvent,
  type ListenSource,
  type OnScreen,
  type PhoneCall,
  type RecordingId,
  type Ring,
  type ShellNotification,
  type Sitting,
  type PhoneRecording,
  type StreamState,
  type VoiceEvent,
} from '../types'
import type { Section } from '../apps'
import {
  CHANGE_KINDS,
  COMMAND_NAMES,
  SERVICE_COMMANDS,
  type ChangeKind,
  type Commands,
} from '../generated/commands'
import {
  onWebChange,
  onWebLockState,
  onWebNotification,
  onWebRing,
  onWebStream,
  webDictationStart,
  webInvoke,
  webMultiUser,
  webRecover,
  webSendMessage,
  webVoiceStart,
} from '../web'
import type { MockListenControls } from '../mock/mock-listen'
import type { MockDictationControls } from '../mock/mock-dictation'

// Decided at BUILD time, not run time.
//
// `import.meta.env.DEV` is substituted with a literal by Vite, so a
// production bundle evaluates this to `false` and the mock module below is
// statically eliminated -- it is not merely unused, it is not shipped.
//
// The runtime check is deliberately *inside* the dev guard. A release build
// that cannot reach Tauri must fail loudly, not quietly serve a fake journal
// with sample entries in it: for a journal app, that failure mode is
// indistinguishable from having lost everything.
/** Inside the desktop app's webview, with its shell to talk to. */
const SHELL = inShell
export const MOCK = import.meta.env.DEV && !SHELL
/**
 * A built interface in an ordinary browser: served by the machine holding
 * the vault, over web access (`docs/plans/web-access.md`), and talking to it
 * through `web.ts`.
 */
export const WEB = !SHELL && !MOCK
/**
 * The phone shell (`crates/jatayu-app/src/mobile.rs`): Tauri's Android or
 * iOS build. Always a remote client in one full-screen window, so it answers
 * only the shell commands in `PHONE_SHELL_COMMANDS` below and has none of
 * the desktop's furniture -- no tray, no OS-wide keys, no windows of one
 * app. In a development build `?mobile` makes the
 * mock behave as it does, so a phone's interface can be worked on in a
 * browser (`scripts/phone/check.mjs` opens every app that way).
 */
const MOBILE_SHELL =
  (SHELL && (userAgentAndroid || isIOS())) ||
  (MOCK && new URLSearchParams(location.search).has('mobile'))

/**
 * `args` is a bag of named arguments for every command but one. `put_blob`
 * passes a bare `Uint8Array`, which Tauri sends as a raw body rather than as
 * JSON -- see `putBlob` for why that distinction is worth the wider type.
 */
type InvokeArgs = Record<string, unknown> | Uint8Array

type Invoke = <T>(cmd: string, args?: InvokeArgs, requestId?: string) => Promise<T>

export let invoke: Invoke = async () => {
  throw new VaultError(
    'unavailable',
    'Jatayu couldn’t open where your data is kept. Nothing was changed. Restart Jatayu.',
  )
}

/**
 * Register the handler for the shell's save-before-close request.
 *
 * The window cancels its own close, asks here, and waits for
 * `api.readyToClose`. Outside Tauri there is no such handshake, so this is a
 * no-op and the mock interface closes the way a browser tab does.
 */
export let onSaveAndClose: (handler: () => void | Promise<void>) => void = () => {}

/**
 * Register the handler for notifications raised by the Rust shell.
 *
 * The shell does work the interface never asked for -- refreshing subscribed
 * calendars on a timer -- and this is how it says something about it. The
 * payload is a `NotifySpec` minus the parts only a component could supply,
 * so `notify.svelte.ts` can post it unchanged.
 *
 * Outside Tauri nothing ever emits, so this is a no-op.
 */
export let onShellNotification: (handler: (spec: ShellNotification) => void) => void = () => {}

/**
 * Register the handler for a chosen tray menu item.
 *
 * The payload is the id the interface gave the item in `set_tray_menu`; the
 * routing back to a function lives in `lib/shell/tray.svelte.ts`. A no-op outside
 * Tauri, where there is no tray to choose anything from.
 */
export let onTrayAction: (handler: (id: string) => void) => void = () => {}

/**
 * Register the handler for the desktop gaining or losing somewhere to show a
 * tray icon (`jatayu-app`'s `tray::host`): a panel extension turned on or off.
 * Only Linux says so, and only the shell; elsewhere a no-op.
 */
export let onTrayHost: (handler: (there: boolean) => void) => void = () => {}

/**
 * Register the handler for a call ringing the person's phone, or no longer
 * ringing (`jatayu_service::push::calls`). `calls.svelte.ts` shows the
 * Answer / Decline card. The shell's window and web access's stream both
 * carry it; the mock never rings.
 */
export let onRing: (handler: (ring: Ring) => void) => void = () => {}

/**
 * Register the handler for a notification tapped while the phone app runs, or
 * clicked on a desktop where the click is heard: the address it was about,
 * such as `/?notice=<id>`. A phone one tapped while the app was closed is
 * asked for with `api.takeOpenedNotification`. Only the shell emits it.
 */
export let onNotificationOpened: (handler: (address: string) => void) => void = () => {}

/**
 * Register a handler for a call the phone's own ringing (CallKit, or the
 * full-screen call notification) was answered or ended on. The shell has
 * already asked the computer to answer and started voice mode natively, so
 * this only says what happened: `answered`, in `conversation`, or `ended`.
 * Only the phone shell emits it. One that happened before the page listened
 * is asked for with `api.phoneTakeCall`.
 */
export let onPhoneCall: (handler: (event: PhoneCall) => void) => void = () => {}
/** The phone shell applied what was pressed on the lock screen (`phone-sitting`). */
export let onPhoneSitting: (handler: (sitting: Sitting) => void) => void = () => {}
/** What the phone shell records in Apple Health changed (`phone-workout`). */
export let onPhoneWorkout: (handler: (status: PhoneRecording) => void) => void = () => {}
/** What the voice session of a call the phone shell answered says (`phone-call-voice`). */
export let onPhoneCallVoice: (handler: (event: VoiceEvent) => void) => void = () => {}

/**
 * Register the handler for a write that landed somewhere else.
 *
 * On a local vault, "somewhere else" is another command in this window, and the
 * store that made it ignores its own by origin. Under server mode it is another
 * machine, and this is how a list learns to reload. See `lib/live.svelte.ts`.
 */
export let onChange: (handler: (change: ChangeEvent) => void) => void = () => {}

/**
 * Register the handler for the vault locking or unlocking.
 *
 * Replaces polling for a remote client, where `pollAutoLock` every few seconds
 * would be a round trip every few seconds. The local window still polls,
 * because there the poll is an integer comparison.
 */
export let onLockState: (handler: (locked: boolean) => void) => void = () => {}

/**
 * Register the handler for the lock over this computer's windows being set or
 * lifted (`windowlock.rs`). The vault stays as it was: see `onLockState`.
 */
export let onWindowsLocked: (handler: (locked: boolean) => void) => void = () => {}

/**
 * Register the handler for the stream of changes from another computer: it
 * cannot be reached, it carries on, or something was missed. See
 * `lib/live.svelte.ts`. A window with its vault on this computer hears nothing.
 */
export let onStream: (handler: (state: StreamState) => void) => void = () => {}

/**
 * Register the handler for the OS-wide hotkey.
 *
 * The shell raises the window and emits this; the palette opens here. Outside
 * Tauri there is no desktop to claim a key from, so this is a no-op.
 */
export let onPalette: (handler: () => void) => void = () => {}

/**
 * Be told of a key the shell has claimed, or Fn on a Mac, pressed while a
 * shortcut is being recorded (`api.recordShortcut`): neither reaches the page.
 * Its combination, in the words `chooseShortcut` takes. Answers the way to
 * stop being told.
 */
export let onShortcutPressed: (handler: (accelerator: string) => void) => () => void =
  () => () => {}

/** What `api.updateStatus` answers has changed. Nothing says so on the web. */
export let onUpdateChange: (handler: () => void) => void = () => {}

/**
 * Register the handler for "open the calendar", raised when the tray's
 * optional meeting line (or its "Open" item) is chosen.
 *
 * The shell raises the window on its own before emitting this -- see
 * `tray.rs`'s `OPEN_MEETING_ID` -- so the handler's whole job is switching
 * to the calendar app section; `lib/shell/tray.svelte.ts` is where that happens.
 * Outside Tauri there is no tray to click, so this is a no-op.
 */
export let onOpenCalendar: (handler: () => void) => void = () => {}

/** What a window of one app hands back to the main window -- see `showInMain`. */
export interface ShowInMain {
  section: Section | null
  settings: string | null
  /** The part of that tab to open at -- see `panels.openSettings`. */
  part?: string | null
  /** The section there to scroll to, by its title. */
  heading?: string | null
  /**
   * One thing to open in its app -- a thread from a mail card on the panel,
   * the note its notes card is about. `kind` is the shell's word for it
   * (`windows::open_item`): `thread`, `note`, `task`, `event`, `entry`; one this
   * window has no way to open by id falls back to `section`.
   */
  open?: OpenItem | null
}

/** What `ShowInMain.open` names: a kind of record, and its id. */
export interface OpenItem {
  kind: string
  id: string
}

/**
 * Register this window's handler for being asked to show something: the main
 * window by a window of one app, for what is not that app, and a window of one
 * app by the shell, for what is. The shell has raised the window already. See
 * `lib/shell/appwindow.ts`.
 */
export let onShowInMain: (handler: (asked: ShowInMain) => void) => void = () => {}

/**
 * Register this window's handler for a `mailto:` link the shell was handed by
 * a press in a message or a story, whose frames the page cannot hear -- see
 * `crates/jatayu-app/src/navigation.rs`. The argument is the whole address. In
 * a browser the browser follows such a link itself, so this is a no-op.
 */
export let onMailLink: (handler: (url: string) => void) => void = () => {}

/**
 * Register the main window's handler for a conversation started from the talk
 * key beginning (`true`) or ending (`false`) -- see
 * `crates/jatayu-app/src/talk/mod.rs`'s `TALK_EVENT`. The player pauses for
 * it, as it does for voice mode in the window. Outside Tauri there is no key,
 * so this is a no-op.
 */
export let onTalk: (handler: (active: boolean) => void) => void = () => {}

/**
 * Register a handler for the conversation being muted (`true`) or unmuted
 * (`false`) from outside the window: the Mute button on a phone's Dynamic
 * Island or Live Update -- see `crates/jatayu-app/src/voice/live.rs`'s
 * `MUTED_EVENT`. Outside Tauri there is no island, so this is a no-op.
 */
export let onVoiceMuted: (handler: (muted: boolean) => void) => void = () => {}

// ── Meeting capture, from the Tauri shell ───────────────────────────────
//
// Three events the native capture code raises, per `docs/plans/meeting-notes.md`
// -- not vault writes, so they do not go through `onChange`. `meeting-status`
// arrives about four times a second while a recording is live and carries
// `null` the moment it stops; `meeting-still-on` is the "are you still on
// the call?" prompt after a long silence; `meeting-offer` is the "take notes
// for this?" banner, whether raised by a press (`automatic: false`) or
// already recording because "Always" is on (`automatic: true`).
//
// Outside Tauri there is no capture to hear from, so these stay the
// default no-ops -- except in mock mode, where `mock.ts` reassigns them to a
// small in-page pub/sub so the pill and the offer banner can be exercised
// with nothing but a browser. See `meetings.svelte.ts`'s "mock capture" for
// the trigger side.

/**
 * What `meeting-offer` carries. Not a stored record -- see the module doc.
 *
 * An offer is pending in the desktop shell until somebody answers it -- from
 * the banner, from the notification the shell raises, or from its tray --
 * so the shell, not this window, owns the list: `meetingOffers` reads it,
 * `meetingOfferAnswer` answers it, and `meeting-offer-settled` says one was
 * answered elsewhere (or the call ended). A calendar offer is about an event
 * with other people in it, about a minute before it starts, whether or not it
 * has a join link; a microphone offer is raised when another application
 * takes the microphone, tied to the calendar meeting on now if there is one
 * (then `eventId` and the rest are set) and standalone if not (then they are
 * null). `ready: false` means meeting notes are not set up yet, so the offer
 * asks to set them up rather than to record.
 *
 * `calendarId`, `uid` and `series` ride along beside `eventId` for
 * the shell's dismissal of a calendar offer to use: `eventId` is a feed event's own id, not
 * stable across a resync, so a "Never for this meeting" click that lands
 * after one would look up the wrong event, or none. `calendarId` and `uid`
 * are what survives that. `series` is needed too, and separately from
 * `uid`: a recurring Google or Microsoft event hands back a fresh `uid` for
 * every occurrence, so without a durable series id of its own, dismissing
 * one occurrence could only ever skip that one, not the series.
 */
export interface MeetingOfferPayload {
  /**
   * `event:{calendarId}:{uid}` for an offer about a calendar event (however
   * it was noticed), `mic:{n}` for a microphone offer with no event. What
   * `meetingOfferAnswer` and the shell's `meeting-offer-settled` event name
   * an offer by.
   */
  key: string
  /** How the meeting was noticed: its calendar event starting, or another app taking the microphone. */
  source: 'calendar' | 'microphone'
  eventId: string | null
  calendarId: string | null
  uid: string | null
  series?: string | null
  title: string
  start: string | null
  end: string | null
  calendarName: string | null
  /** The application using the microphone, for a microphone offer. */
  app: string | null
  /** The event's join link, for "Join & take notes". */
  joinUrl: string | null
  /** False: meeting notes are not set up yet, so the offer asks to set them up. */
  ready: boolean
  /** The shell has already started recording; this is a toast, not an ask. */
  automatic: boolean
  /** The corner card and the countdown, instead of a system notification. */
  autoRecord: boolean
  recordingId?: string | null
  /**
   * The recording of this same meeting that ended moments ago, when this is
   * a rejoin: the new recording carries on from it and its note is the one
   * written into.
   */
  continues?: RecordingId | null
}

/** How an offer was answered. `never`: for a calendar offer, never for this
 *  meeting's series; for a microphone offer, stop offering when the
 *  microphone turns on. `fresh`: for an offer to carry on an earlier note
 *  (`continues`), a new note instead -- this is another meeting; for any
 *  other offer, the same as `take`. */
export type MeetingOfferAnswer = 'take' | 'fresh' | 'join' | 'notNow' | 'never'

// The other three offer events, besides `meeting-offer` itself.
//
// `meeting-offer-settled` -- the offer was answered somewhere else, or the
// call or event it was about is over; drop it. `meeting-offer-failed` --
// answering from the notification or tray failed (`key` is "" for the
// tray's generic "Take notes now"). `meeting-offer-setup` -- "Set up meeting
// notes" was pressed on a notification, so open Settings -> Meetings.
export let onMeetingOfferSettled: (handler: (key: string) => void) => void = () => {}
export let onMeetingOfferFailed: (
  handler: (key: string, message: string) => void,
) => void = () => {}
export let onMeetingOfferSetup: (handler: (key: string) => void) => void = () => {}

export let onMeetingStatus: (handler: (status: CaptureStatus | null) => void) => void = () => {}
export let onMeetingStillOn: (handler: (recordingId: RecordingId) => void) => void = () => {}
export let onMeetingOffer: (handler: (offer: MeetingOfferPayload) => void) => void = () => {}
/** `{ key, seconds }`. `seconds` is null once the countdown has gone. */
export let onMeetingCountdown: (
  handler: (key: string, seconds: number | null) => void,
) => void = () => {}

/**
 * Say something to the assistant, streaming what it says back.
 *
 * Separate from the `api` object below because it is the one call that is not
 * request/response: a turn takes seconds and runs tools while it does, so the
 * reply arrives on a channel and this resolves only when the turn is over.
 * Rejects with the same `VaultError` every other command does.
 *
 * `attachments` are pictures sent with `prompt`, each made ready by
 * `api.preparePicture` first. `files` are whatever else was handed over, by
 * id: files already in the files catalog (`addFiles` puts them there). A
 * picture can be in both -- its catalogued file, and the small copy a model
 * is shown.
 *
 * Replaced with the mock implementation in dev-without-Tauri, so the panel is
 * as usable in a browser as the rest of the interface.
 */
export let sendMessage: (
  conversationId: ConversationId,
  prompt: string,
  onScreen: OnScreen | null,
  attachments: Attachment[],
  files: FileId[],
  onEvent: (event: AgentEvent) => void,
) => Promise<void> = async () => {
  throw new VaultError('unavailable', 'Jatayu couldn’t answer. Restart Jatayu and try again.')
}

/**
 * Talk to the assistant out loud in `conversationId`, streaming what the
 * session does back.
 *
 * Like `sendMessage` it is not request/response: the session is a long run of
 * events on a channel, and the last is always `ended`. Resolves once the
 * session is under way, not when it is over. Stopping, muting and telling it
 * what is on screen are separate calls in `api` (`voiceStop`, `voiceSetMuted`,
 * `voiceSetScreen`), because they reach the shell's microphone, not the vault.
 *
 * Rejects on the web and for a window looking at another computer's vault:
 * the microphone and speakers are this computer's.
 */
export let voiceStart: (
  conversationId: ConversationId,
  onScreen: OnScreen | null,
  onEvent: (event: VoiceEvent) => void,
) => Promise<void> = async () => {
  throw new VaultError('unavailable', 'Talking to Jatayu needs the desktop app.')
}

/**
 * Read `source` aloud at `speed`, streaming what the session does back.
 *
 * As `voiceStart`: a long run of events on a channel, the last always `ended`,
 * and it resolves once the session is under way. Starting while something is
 * being read replaces it. Pausing, skipping, the speed and stopping are
 * separate calls in `api` (`listenPause` and the rest), because they reach the
 * shell's speakers, not the vault.
 *
 * Rejects on the web and for a window looking at another computer's vault.
 */
export let listenStart: (
  source: ListenSource,
  speed: number,
  onEvent: (event: ListenEvent) => void,
  /** The sentence to begin at: where it was left. 0, or absent, from the top. */
  from?: number,
) => Promise<void> = async () => {
  throw new VaultError('unavailable', 'Listening needs the desktop app.')
}

/**
 * Listen for what is said, streaming the words heard so far. As `voiceStart`;
 * ending it is `api.dictationStop` (keep the words) or `api.dictationCancel`.
 */
export let dictationStart: (
  onEvent: (event: DictationEvent) => void,
) => Promise<void> = async () => {
  throw new VaultError('unavailable', 'Dictation needs the desktop app.')
}

if (SHELL) {
  const { listen } = await import('@tauri-apps/api/event')
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow')
  onSaveAndClose = (handler) => {
    // On this window, not `listen`'s every window: the shell asks each
    // window by name, and a window of one app closing must not take the
    // main window with it. See `windows.rs`.
    void getCurrentWebviewWindow().listen('jatayu://save-and-close', () => void handler())
  }
  onShellNotification = (handler) => {
    void listen<ShellNotification>('jatayu://notify', (event) => handler(event.payload))
  }
  onTrayAction = (handler) => {
    void listen<string>('jatayu://tray-action', (e) => handler(e.payload))
  }
  onTrayHost = (handler) => {
    void listen<boolean>('jatayu://tray-host', (e) => handler(e.payload))
  }
  onRing = (handler) => {
    // On this window: the shell picks the one to ring.
    void getCurrentWebviewWindow().listen<Ring>('jatayu://ring', (e) => handler(e.payload))
  }
  onPhoneCall = (handler) => {
    void listen<PhoneCall>('phone-call', (e) => handler(e.payload))
  }
  onPhoneSitting = (handler) => {
    void listen<Sitting>('phone-sitting', (e) => handler(e.payload))
  }
  onPhoneWorkout = (handler) => {
    void listen<PhoneRecording>('phone-workout', (e) => handler(e.payload))
  }
  onPhoneCallVoice = (handler) => {
    void listen<VoiceEvent>('phone-call-voice', (e) => handler(e.payload))
  }
  onNotificationOpened = (handler) => {
    if (MOBILE_SHELL) {
      void listen<string>('phone://notification-opened', (e) => handler(e.payload))
      return
    }
    // On this window: the shell names the one the subject belongs to, and
    // `listen` alone would hear what it says to any.
    void getCurrentWebviewWindow().listen<string>('jatayu://notification-opened', (e) =>
      handler(e.payload),
    )
  }
  onChange = (handler) => {
    void listen<ChangeEvent>('jatayu://changed', (e) => handler(e.payload))
  }
  onLockState = (handler) => {
    void listen<boolean>('jatayu://lock-state', (e) => handler(e.payload))
  }
  onWindowsLocked = (handler) => {
    void listen<boolean>('jatayu://windows-locked', (e) => handler(e.payload))
  }
  onStream = (handler) => {
    void listen<StreamState>('jatayu://stream', (e) => handler(e.payload))
  }
  onUpdateChange = (handler) => {
    void listen('jatayu://update', () => handler())
  }
  onPalette = (handler) => {
    void listen('jatayu://palette', () => handler())
  }
  onShortcutPressed = (handler) => {
    const listening = listen<string>('jatayu://shortcut-pressed', (e) => handler(e.payload))
    return () => void listening.then((stop) => stop())
  }
  onOpenCalendar = (handler) => {
    void listen('jatayu://open-calendar', () => handler())
  }
  onMailLink = (handler) => {
    // On this window: the shell names the one the link was pressed in.
    void getCurrentWebviewWindow().listen<string>('jatayu://mail-link', (e) => handler(e.payload))
  }
  onShowInMain = (handler) => {
    // On this window, as `onNotificationOpened` is.
    void getCurrentWebviewWindow().listen<ShowInMain>('jatayu://show-in-main', (e) =>
      handler(e.payload),
    )
  }
  onTalk = (handler) => {
    void listen<boolean>('jatayu://talk', (e) => handler(e.payload))
  }
  onVoiceMuted = (handler) => {
    void listen<boolean>('jatayu://voice/muted', (e) => handler(e.payload))
  }
  onMeetingStatus = (handler) => {
    void listen<CaptureStatus | null>('meeting-status', (e) => handler(e.payload))
  }
  onMeetingStillOn = (handler) => {
    // `capture/` emits the bare `RecordingId`, not `{ recordingId }` --
    // see `STILL_ON_EVENT`'s one call site.
    void listen<RecordingId>('meeting-still-on', (e) => handler(e.payload))
  }
  onMeetingOffer = (handler) => {
    void listen<MeetingOfferPayload>('meeting-offer', (e) => handler(e.payload))
  }
  onMeetingOfferSettled = (handler) => {
    void listen<{ key: string }>('meeting-offer-settled', (e) => handler(e.payload.key))
  }
  onMeetingOfferFailed = (handler) => {
    void listen<{ key: string; message: string }>('meeting-offer-failed', (e) =>
      handler(e.payload.key, e.payload.message),
    )
  }
  onMeetingOfferSetup = (handler) => {
    void listen<{ key: string }>('meeting-offer-setup', (e) => handler(e.payload.key))
  }
  onMeetingCountdown = (handler) => {
    void listen<{ key: string; seconds: number | null }>('meeting-countdown', (e) =>
      handler(e.payload.key, e.payload.seconds),
    )
  }

  const mod = await import('@tauri-apps/api/core')
  sendMessage = async (conversationId, prompt, onScreen, attachments, files, onEvent) => {
    const channel = new mod.Channel<AgentEvent>()
    channel.onmessage = onEvent
    // By name, not through `call`: a turn answers with a stream rather than a
    // value, so the shell has a command of its own for it. The generated
    // `SERVICE_COMMANDS` leaves the streaming ones out for the same reason.
    await mod.invoke<void>('send_message', {
      conversationId,
      prompt,
      onScreen,
      attachments,
      files,
      channel,
    })
  }
  /**
   * Start one of the shell's sessions that answer on a channel rather than
   * with a value -- talking, listening, dictating -- with `onEvent` hearing
   * all it says. Errors as `invoke` below gives them, which this does not go
   * through.
   */
  const startSession = async <E>(
    cmd: string,
    args: Record<string, unknown>,
    onEvent: (event: E) => void,
  ): Promise<void> => {
    const channel = new mod.Channel<E>()
    channel.onmessage = onEvent
    try {
      await mod.invoke<void>(cmd, { ...args, channel })
    } catch (raw) {
      if (raw && typeof raw === 'object' && 'code' in raw && 'message' in raw) {
        throw new VaultError(String(raw.code), String(raw.message))
      }
      throw new VaultError('unknown', String(raw))
    }
  }
  voiceStart = (conversationId, onScreen, onEvent) =>
    startSession<VoiceEvent>('voice_start', { conversationId, onScreen }, onEvent)
  listenStart = (source, speed, onEvent, from) =>
    startSession<ListenEvent>('listen_start', { source, speed, from: from ?? 0 }, onEvent)
  dictationStart = (onEvent) => startSession<DictationEvent>('dictation_start', {}, onEvent)
  invoke = async <T>(cmd: string, args?: InvokeArgs, requestId?: string): Promise<T> => {
    try {
      // Two kinds of call, and the split is not arbitrary. Almost everything
      // is a *service* command -- one entry in a table the Rust owns -- and
      // goes through the shell's single `call`, which either runs it here or
      // forwards it to whichever machine holds the vault. What is left is the
      // handful the shell alone can do: opening a vault, the tray, the raw
      // attachment body. Those are called by name.
      //
      // The set is generated from the Rust table, so the shell's half is
      // whatever is left over and cannot drift.
      if (!SERVICE_COMMANDS.has(cmd)) return await mod.invoke<T>(cmd, args)
      return await mod.invoke<T>('call', {
        name: cmd,
        args: args ?? {},
        requestId: requestId ?? null,
      })
    } catch (raw) {
      // Commands reject with `{ code, message }`; anything else is a bug in
      // the bridge and should surface as-is rather than be swallowed.
      if (raw && typeof raw === 'object' && 'code' in raw && 'message' in raw) {
        throw new VaultError(String(raw.code), String(raw.message))
      }
      throw new VaultError('unknown', String(raw))
    }
  }
} else if (WEB) {
  // Three of the events above arrive on web access's own stream, and the
  // rest -- the tray, the palette's OS-wide key, windows of one app, meeting
  // capture -- have nothing in a browser to come from.
  invoke = webInvoke
  sendMessage = webSendMessage
  onChange = onWebChange
  onLockState = onWebLockState
  onStream = onWebStream
  onShellNotification = onWebNotification
  onRing = onWebRing
  // The browser holds the microphone and the speaker itself, and the
  // session runs on the computer, as a phone app's does
  // (`jatayu_server::voice`). See `web-voice.ts`.
  voiceStart = webVoiceStart
  // Writing by voice likewise: the page's microphone, the computer's
  // models (`web-dictation.ts`).
  dictationStart = webDictationStart
  // `MOCK`, always, by here -- but written as the literal, because the bundler
  // drops only what it can see is false: a bare `else` shipped the mock.
} else if (import.meta.env.DEV) {
  const {
    mockInvoke,
    mockOnChange,
    mockOnMeetingCountdown,
    mockOnMeetingOffer,
    mockOnMeetingOfferFailed,
    mockOnMeetingOfferSettled,
    mockOnMeetingOfferSetup,
    mockOnMeetingStatus,
    mockOnMeetingStillOn,
  } = await import('../mock/mock')
  invoke = mockInvoke
  // Only the simulated research job raises change events -- every other mock
  // write is read back by the store that made it -- but a job moves on its
  // own, and a card that only changed when somebody reloaded would not show
  // what it is for. See `mock-jobs.ts`.
  onChange = mockOnChange
  // A real backend emits these from native capture code; the mock has none,
  // so it stands in with its own pub/sub, driven by `meetings.svelte.ts`'s
  // "mock capture" simulation rather than by anything crossing a bridge.
  onMeetingStatus = mockOnMeetingStatus
  onMeetingStillOn = mockOnMeetingStillOn
  onMeetingOffer = mockOnMeetingOffer
  onMeetingOfferSettled = mockOnMeetingOfferSettled
  onMeetingOfferFailed = mockOnMeetingOfferFailed
  onMeetingOfferSetup = mockOnMeetingOfferSetup
  onMeetingCountdown = mockOnMeetingCountdown
}

/**
 * The shell commands the phone shell registers -- `mobile.rs`'s
 * `invoke_handler`. Service commands go through `call` there as here.
 */
const PHONE_SHELL_COMMANDS = new Set([
  'bootstrap',
  // Catching an OAuth sign-in's answer on this device (`oauth-catch.ts`).
  'oauth_catch_begin',
  'oauth_open',
  'oauth_catch_wait',
  'oauth_catch_cancel',
  'call',
  // The phone keeps its own vault, and picks a folder for backups.
  'create_vault',
  'open_vault',
  'look_at_backup',
  'restore_backup',
  'restore_progress',
  'cancel_restore',
  'switch_vault',
  'other_vaults',
  'phone_pick_folder',
  'device_speech',
  'set_device_speech',
  'say_on_device',
  'list_remotes',
  'connect_remote',
  'reconnect_remote',
  'disconnect_remote',
  'forget_remote',
  'set_lends_desk',
  'connect_remote_login',
  'enroll_remote',
  'remote_can_recover',
  'recover_remote',
  'enable_remote_unlock',
  'disable_remote_unlock',
  // How the server reaches this person after a restart, while their vault is
  // locked: the phone's gap, since a closed app is told nothing.
  'get_wake_contact',
  'set_wake_contact',
  'rotate_wake_topic',
  'test_wake_contact',
  'put_blob',
  // Upload chunks for a page-picked file (camera photo, document): raw bytes,
  // as `put_blob`'s are.
  'upload_chunk',
  // Giving files out: the desktop's commands of the same names, ending at the
  // share sheet, and a page made into a PDF to print from there.
  'export_files',
  'save_export',
  'save_mail_part',
  'save_text',
  'save_blob',
  'share_page_as_pdf',
  'send_message',
  'post_notification',
  'voice_start',
  'voice_stop',
  'voice_set_muted',
  'voice_set_screen',
  // Reading aloud and dictating, on the phone's own speaker and microphone.
  'listen_start',
  'listen_pause',
  'listen_resume',
  'listen_skip',
  'listen_speed',
  'listen_stop',
  'dictation_start',
  'dictation_stop',
  'dictation_cancel',
  // The phone's own half: its app usage, the focus guard, its health data.
  // See docs/plans/phone.md.
  'phone_status',
  'phone_enable',
  'phone_permission',
  'phone_sync',
  'phone_health_reset',
  'phone_pick_apps',
  'phone_set_device',
  // The calendars already on a phone. See docs/plans/iphone-calendars.md.
  'phone_calendars',
  'phone_calendars_allow',
  'phone_calendars_choose',
  // The contacts already on the phone. See docs/plans/phone-contacts.md.
  'phone_contacts',
  'phone_contacts_allow',
  'phone_contacts_keep',
  // The camera, reading the code another computer shows to pair with.
  'phone_scan_code',
  // The status bar, in the theme's light or dark.
  'phone_set_appearance',
  'phone_microphone',
  'phone_mobile_downloads',
  'set_phone_mobile_downloads',
  'keyboard_status',
  'keyboard_setup',
  'keyboard_clear',
  'keyboard_open_settings',
  // This app's page in the phone's settings.
  'open_app_settings',
  // The number on the icon, on an iPhone's Home Screen (`phone::badge`).
  'set_badge',
  // This phone's notifications: the system's question, the push address
  // handed to the computer, the notification a tap opened. See
  // docs/plans/phone-notifications.md.
  'phone_notify',
  'set_phone_notify',
  'set_phone_preview',
  'set_phone_reminders',
  'sync_phone_notify',
  'take_opened_notification',
  'clear_notifications',
  // A call this phone rang for and answered natively (CallKit, or Android's
  // ringing notification), which the page may have missed while it loaded.
  'phone_take_call',
  // The session under way, on the lock screen.
  'phone_show_sitting',
  'phone_sitting_presses',
  // Workouts written to Apple Health.
  'phone_workout_status',
  'set_phone_workouts',
  'phone_follow_workout',
  // The phone's own audio player. See docs/plans/native-player.md.
  'player_order',
  'player_snapshot',
  // Face ID, a fingerprint or the passcode before the app shows anything.
  // See docs/plans/app-lock.md.
  'app_lock_status',
  'app_lock_unlock',
  'app_lock_returned',
  'app_lock_now',
  'app_lock_set',
])

/**
 * What the phone says to a desktop shell command the interface asks on its
 * own -- at startup, on a timer, on a pref changing -- where an error would
 * be a banner about nothing. Anything else is refused as unsupported, which
 * is right for something a person pressed: the control should not have been
 * offered, and the refusal says why.
 */
const PHONE_ANSWERS: Record<string, () => unknown> = {
  meeting_status: () => null,
  meeting_offers: () => [],
  set_tray_menu: () => false,
  hide_tray: () => undefined,
  set_tray_meeting: () => undefined,
  ready_to_close: () => undefined,
  show_in_main: () => undefined,
  clipboard_image: () => null,
  hotkey_status: () => ({
    on: false,
    registered: false,
    shortcut: '',
    desktopManaged: false,
    asksDesktop: false,
  }),
}

if (MOBILE_SHELL) {
  const shell = invoke
  invoke = async <T>(cmd: string, args?: InvokeArgs, requestId?: string): Promise<T> => {
    if (SERVICE_COMMANDS.has(cmd) || PHONE_SHELL_COMMANDS.has(cmd)) {
      return shell<T>(cmd, args, requestId)
    }
    // The mock's own stand-ins for what a real shell does another way (a
    // story's text over the protocol, say) are not shell commands at all.
    if (MOCK && cmd.startsWith('mock_')) return shell<T>(cmd, args, requestId)
    const answer = PHONE_ANSWERS[cmd]
    if (answer) return answer() as T
    if (MOCK) console.warn(`the phone shell has no ${cmd}`)
    throw new VaultError('unsupported', 'That needs the Jatayu app on a computer.')
  }
}

/**
 * The error code a server answers with when a paired desktop asks for
 * something that wants the password typed just now (see `Ctx::require_trusted`
 * in the service): changing an account's server, a
 * health token. Matches `codes::PROOF_NEEDED` there.
 */
export const PROOF_NEEDED = 'proof_needed'

/** Asks the person for the password and answers whether it was proved. */
let proofAsker: (() => Promise<boolean>) | null = null

/**
 * Say how to ask for the password; `ProofDialog` does. Kept out of this file
 * so the call path has no view in it.
 */
export function onProofNeeded(ask: () => Promise<boolean>): void {
  proofAsker = ask
}

// The one place a `proof_needed` is answered: ask, and if the password proved
// try the command once more. Not for `verify_password` itself, whose failure
// is a wrong password, and only once, so a server that keeps asking surfaces
// its error instead of a loop. The mock never raises it.
{
  const inner = invoke
  invoke = async <T>(cmd: string, args?: InvokeArgs, requestId?: string): Promise<T> => {
    try {
      return await inner<T>(cmd, args, requestId)
    } catch (e) {
      if (
        !(e instanceof VaultError) ||
        e.code !== PROOF_NEEDED ||
        cmd === 'verify_password' ||
        !proofAsker
      ) {
        throw e
      }
      if (!(await proofAsker())) throw e
      return inner<T>(cmd, args, requestId)
    }
  }
}

/**
 * An id for one *logical* write, so a retry of it is answered from the first
 * attempt rather than applied twice.
 *
 * The caller mints it, and that is the whole of the contract: an id must be
 * reused across retries of the same write and must not be reused for a
 * different one. Nothing here can decide that, which is why this is not done
 * automatically.
 *
 * It was, briefly, and the mistake is worth recording. Minting one per
 * `invoke` call gave every retry a *fresh* id, so the layer never engaged --
 * protection that looked present and was not. Deriving one by hashing the
 * arguments looks better and is worse: two identical writes are sometimes two
 * writes on purpose -- a second dose recorded at the same minute, the same
 * book added to a shelf twice -- and deduplicating those loses data silently.
 *
 * So: no id unless a caller has reasoned about it. Today that is the entry
 * autosave, which is the one retry loop in the interface whose write is
 * conditional and therefore the one that this failure mode actually bites.
 *
 * A counter behind a random prefix, rather than `crypto.randomUUID`, which
 * needs a secure context the packaged webview does not always provide -- the
 * same reason ids for records are minted in Rust. Uniqueness only has to hold
 * within one connection, and a prefix plus a counter gives that.
 */
const REQUEST_PREFIX = Math.random().toString(36).slice(2, 10)
let requestCounter = 0
export function newRequestId(): string {
  requestCounter += 1
  return `${REQUEST_PREFIX}-${requestCounter}`
}

export const isMock = MOCK
/** Tauri's phone build, or the mock standing in for it. See `MOBILE_SHELL`. */
export const mobileShell = MOBILE_SHELL
/**
 * Ask the app's own shell for one of its commands by name (the `oauth_*`
 * ones, today). Not for service commands: those go through `call`.
 */
export function shellInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(cmd, args)
}
/** A browser on web access, with no desktop shell behind it. */
export const isWeb = WEB
/** A browser on a server of several people: signing in takes a name. */
export const webAsksName = (): boolean => WEB && webMultiUser()
/** A new password set with the recovery code by a browser, which has no
 *  shell to do it before signing in. Only a browser calls this. */
export const recoverInBrowser = webRecover
/** The desktop shell is here: a tray, windows, files saved by the shell. */
export const hasShell = SHELL

/**
 * Call a command from the generated surface, typed against it.
 *
 * `gen-api.mjs` exists so that renaming an argument in Rust is a type error
 * here rather than a call that silently sends `undefined`, but every method
 * below used to write its own `invoke<T>('snake_name', {...})` by hand --
 * which meant the generated `Commands` interface had no reader at all, and a
 * rename that changed a field name or a return type compiled anyway, on both
 * sides, until somebody noticed the field come back as `undefined` at run
 * time. `K` is the camelCase key `Commands` and `COMMAND_NAMES` share, so a
 * method reads as `call('saveEntry', ...)` and the wire spelling is resolved
 * for it rather than repeated by hand at every call site.
 *
 * `requestId` is passed straight through to `invoke`, which is the same
 * "nobody attaches one unless they have reasoned about it" contract
 * `newRequestId` documents -- this does not consult `WRITE_COMMANDS` to
 * decide whether to mint or forward one, because today only `saveEntry` and
 * `saveNote` ever pass one at all, and every other write below is content to
 * retry as a fresh call if it is retried.
 */
export function call<K extends keyof Commands>(
  name: K,
  args: Commands[K]['args'],
  requestId?: string,
): Promise<Commands[K]['result']> {
  const wire = COMMAND_NAMES[name]
  const answered = invoke<Commands[K]['result']>(wire, args, requestId)
  const kind = (CHANGE_KINDS as Record<string, ChangeKind | undefined>)[wire]
  if (kind && ownWriteHeard) {
    const heard = ownWriteHeard
    void answered.then(
      () => heard(kind),
      () => {},
    )
  }
  return answered
}

/** Told of each write this window made, by the kind of change it raises. */
let ownWriteHeard: ((kind: ChangeKind) => void) | null = null

/**
 * Hear this window's own successful writes. A server never sends a client the
 * changes it made itself, so a phone or a web tab -- unlike a desktop window
 * over its own vault -- learns of them only here; what keeps a view drawn
 * from cached reads (the Overview's cards) from showing what was true before
 * a write made in another view of the same window.
 */
export function onOwnWrite(heard: (kind: ChangeKind) => void): void {
  ownWriteHeard = heard
}

/**
 * Call a command that is not yet in the generated surface, by its wire name.
 *
 * Two callers today, for two different reasons. `mail-api.ts` is the
 * "not yet" case: Phase 2-4 of `docs/plans/mail.md` name a couple of
 * commands other agents are still landing, and `gen-api.mjs` cannot
 * generate a typed method for one that does not exist in
 * `crates/jatayu-service/surface.json` yet -- once it does, that call
 * site becomes a one-line typed method here instead, the same way every
 * meeting-notes command did when the pipeline landed. `meetings.svelte.ts`'s
 * "Dev-only mock triggers" are the other case, and never graduate: no
 * `mock_trigger_meeting_offer` or `mock_trigger_still_on` command exists in
 * a real build, or ever will, so there is nothing for `gen-api.mjs` to
 * generate a typed method from.
 *
 * Mirrors what `call` does for a *known* command: under Tauri it always goes
 * through the shell's `call`, never by name directly, because a command this
 * build does not know about is never one of the handful the shell answers
 * itself.
 */
export function callCommand<T = unknown>(
  name: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  return MOCK ? invoke<T>(name, args) : invoke<T>('call', { name, args, requestId: null })
}

/** The scripted listening and dictating sessions, set in the mock build below
 *  and `null` everywhere else. */
export let mockListen: MockListenControls | null = null
export let mockDictation: MockDictationControls | null = null

export let mockFileUrl: (id: string) => string = () => ''
export let mockUploadChunk: (
  upload: string,
  offset: number,
  bytes: Uint8Array,
) => Promise<number> = async () => 0
if (MOCK) {
  const { mockFileUrl: f, mockUploadChunk: u } = await import('../mock/mock-files')
  mockFileUrl = f
  mockUploadChunk = u
  onPhoneWorkout = (await import('../mock/mock-phone')).mockOnPhoneWorkout
}

export let mockPlayUrl: (id: string) => string = () => ''
if (MOCK) {
  mockPlayUrl = (await import('../mock/mock-feed')).mockPlayUrl
}

export let mockMediaUrl: (blob: string) => string = () => ''
if (MOCK) {
  const { mockMediaUrl: f, mockSendMessage } = await import('../mock/mock')
  mockMediaUrl = f
  sendMessage = mockSendMessage
  voiceStart = (await import('../mock/mock-voice')).mockVoiceStart
  const listen = await import('../mock/mock-listen')
  listenStart = listen.mockListenStart
  mockListen = listen.mockListenControls
  const dictation = await import('../mock/mock-dictation')
  dictationStart = dictation.mockDictationStart
  mockDictation = dictation.mockDictationControls
}

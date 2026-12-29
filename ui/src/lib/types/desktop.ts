import type { Section } from '../apps'
import type { LocalModelInfo } from './meetings'

// ── Keys, voice typing, updates and the panel ────────────────────────────

/** The OS-wide keys, as the shell names them. */
export type KeyBinding = 'palette' | 'writing' | 'voiceTyping' | 'talk'

/**
 * One OS-wide key, as the settings pane draws it.
 *
 * `registered` false means this desktop did not grant it, which is the
 * ordinary case on a Wayland session with no portal rather than a failure.
 */
export interface KeyStatus {
  /** Somebody wants it claimed. */
  on: boolean
  /** The desktop says it is. */
  registered: boolean
  /** The combination, as the desktop describes it where it keeps the binding. */
  shortcut: string
  /** The desktop keeps the binding (Wayland's portal); a different key is chosen in its settings. */
  desktopManaged: boolean
  /** It keeps it, but can be asked for a different one here, which the person confirms in its dialog. */
  asksDesktop: boolean
  /** Why it is not claimed, when it is wanted and is not. */
  problem?: string | null
  /** This desktop lets no application take a key: no switch changes that. */
  unavailable?: boolean
  /** Where it is, what a system shortcut runs to open Jatayu. */
  command?: string | null
}

/** Whether Jatayu starts when the person signs in to this computer. */
export interface LoginStart {
  on: boolean
  /** Why the last change was not made. */
  problem: string | null
}

/** Which apps have an icon of their own on this computer. */
export interface AppIcons {
  /** Where the icons go; null where there are none to be had. */
  place: 'applications' | 'startMenu' | null
  added: Section[]
  /** Why the last change was not made. */
  problem: string | null
}

/** Writing help's per-machine setting: the shortcut over text selected in any application. */
export interface WritingSettings {
  enabled: boolean
  /** The combination chosen here -- what is offered to the desktop. */
  shortcut: string
  key: KeyStatus
  /** How the selection is read and the answer pasted on this desktop. */
  platform: 'wayland' | 'x11' | 'windows' | 'macos'
}

/** How dictation's key starts and stops listening. */
export type VoiceTypingKeyMode = 'toggle' | 'hold'

/** Voice typing's per-machine setting: the shortcut that types what is said into any text field. */
export interface VoiceTypingSettings {
  enabled: boolean
  /** The combination chosen here -- what is offered to the desktop. */
  shortcut: string
  /** Press to start and again to stop, or hold to talk. */
  mode: VoiceTypingKeyMode
  /** Write up what was heard on the medium model; off types it exactly as heard. */
  clean: boolean
  /** Listening hands-free, stop and type after this many seconds of quiet
   *  following what was said; 0 waits for the key. */
  finishAfterPause: number
  /** Put the words in the field while they are being said, where the desktop
   *  allows it; off, they are typed when it ends. */
  live: boolean
  key: KeyStatus
  /** How the answer is pasted on this desktop. */
  platform: 'wayland' | 'x11' | 'windows' | 'macos'
}

/** The talk key's per-machine setting: a spoken conversation with the
 *  assistant from anywhere, shown in the panel in the corner of the screen. */
export interface TalkSettings {
  enabled: boolean
  /** The combination chosen here -- what is offered to the desktop. */
  shortcut: string
  /** Press to start and again to end, or hold to talk. */
  mode: VoiceTypingKeyMode
  /** Keep the speech models loaded while the vault is unlocked. */
  keepReady: boolean
  /** A press within this many minutes of the last conversation carries it
   *  on; `0` always starts a new one. */
  continueMinutes: number
  key: KeyStatus
}

/** How far an update to a new version of the app has got. */
export type UpdateStep = 'downloading' | 'backingUp' | 'installing' | 'waiting' | 'restarting'

/** What the shell knows about new versions of the app -- see
 *  `crates/jatayu-app/src/updates/mod.rs`. */
export interface UpdateStatus {
  /** Whether this build can look for new versions at all. */
  supported: boolean
  current: string
  /** Whether it looks once a day without being asked. */
  check: boolean
  /** The version that is not wanted, on offer now or not. */
  skipped: string | null
  checkedAt: string | null
  error: string | null
  available: {
    version: string
    published: string | null
    /** The release's page: what changed, and every download. */
    page: string
    /** Whether this copy can replace itself. */
    installs: boolean
    asksPassword: boolean
    size: number | null
    /** The person said not this one. */
    skipped: boolean
  } | null
  /** Bytes while downloading; 0 of 0 otherwise. */
  progress: { step: UpdateStep; done: number; total: number } | null
  /** Whether the vault is copied first, and if not, why. */
  backup: 'made' | 'notSetUp' | 'locked' | 'notHere'
}

/** Where something that wants the person's attention goes: a card on the
 *  panel, answered there, or the desktop's own notification. */
export type PanelRoute = 'panel' | 'notification'

/** The panel's per-machine settings (`panel.json`) -- see
 *  `crates/jatayu-app/src/panel/settings.rs`. */
export interface PanelSettings {
  /** New mail and invitations, those the account lets through at all. */
  mail: PanelRoute
  /** A meeting's notes written, with the action items found in them. */
  notes: PanelRoute
  /** The assistant asking for a yes, a no or an answer while it works on its
   *  own, and a question from a conversation in a window out of sight. */
  asks: PanelRoute
  /** How long a mail card stays up unread, in seconds. */
  mailSeconds: number
  /** How long the action items stay up to be decided before what was not is
   *  left as proposals, in seconds. */
  notesSeconds: number
  /** The live card while a meeting is recorded: your notes, questions. */
  recordingCard: boolean
}

/** The wake word's per-machine setting: calling the assistant by name
 *  instead of pressing the talk key. */
export interface WakeSettings {
  enabled: boolean
  /** The wake word -- "Jatayu", the same for everybody, heard by a model
   *  trained on it. It cannot be changed. */
  name: string
  /** Stop listening while another application -- a call -- has the microphone. */
  pauseInCalls: boolean
  /** The microphone is open and the name is being listened for. */
  listening: boolean
  /** Why it could not listen when it last tried. */
  problem: string | null
  /** Why it is not listening right now, while switched on -- a moment that will pass. */
  waiting: string | null
  /** Whether this computer can tell that another application has the
   *  microphone. Where it cannot, neither stopping during calls nor offering
   *  notes for another application's call does anything. */
  micWatched: boolean
}

/** The microphone's per-machine settings: what is taken out of it before
 *  anything listens to the person. See `crates/jatayu-app/src/microphone.rs`. */
/** How alike to the person's voice what is heard must be. */
export type VoiceCheck = 'lenient' | 'balanced' | 'strict'

export interface MicrophoneSettings {
  /** Hear only utterances in the person's own voice. */
  onlyMyVoice: boolean
  /** How strictly. */
  strictness: VoiceCheck
  /** Take other voices out of the microphone (VoxLock). */
  isolateVoice: boolean
  /** DPDFNet in place of the ordinary noise suppression. */
  strongNoiseFilter: boolean
  /** A voiceprint of the person has been recorded, to compare with. */
  voiceRecorded: boolean
  /** And a sample of their voice kept with it, which taking out other voices
   *  needs: a voiceprint recorded before that was kept has none. */
  voiceSample: boolean
  /** Why the filters were last turned off part-way: this computer could not
   *  keep up with them. */
  problem: string | null
  /** The two filters' models, `voiceIsolation` and `noiseFilter`, on this
   *  computer: this is where they run, whichever computer holds the vault. */
  models: LocalModelInfo[]
}

// ── The tray ───────────────────────────────────────────────────────────
//
// The wire form of a tray menu, as `set_tray_menu` takes it. What the
// interface actually writes is a `TrayEntry` in `lib/shell/tray.svelte.ts`, which
// carries a handler as well; this is what is left after the handler has been
// put aside and kept on this side of the bridge.

export type TrayMenuItem =
  | {
      kind: 'action'
      id: string
      label: string
      enabled: boolean
      /** A checkbox rather than a plain item; `null` for a plain one. */
      checked: boolean | null
      /** Bring the window forward before the handler runs. */
      raise: boolean
    }
  | { kind: 'separator' }
  | { kind: 'submenu'; label: string; enabled: boolean; items: TrayMenuItem[] }

// ── The badge on the application's icon ───────────────────────────────────
//
// What `set_badge` takes: which counts the shell adds up into the number on
// the Dock or taskbar icon. Mirrors `jatayu-app`'s `badge::BadgeSources`.

export interface BadgeSources {
  /**
   * Which tasks, if any: those due today or already overdue (the count
   * beside "Today"), or every open one (beside "All tasks"). One choice
   * rather than two switches, because the first is a subset of the second.
   */
  tasks: 'off' | 'due' | 'open'
  /** Unread messages in each mail account's inbox, snoozed threads aside. */
  mail: boolean
  /** Runs and proposals not yet looked at -- the assistant button's count. */
  assistant: boolean
}

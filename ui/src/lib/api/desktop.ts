import { invoke } from './transport'
import type {
  DeskAbilities,
  DeviceSpeech,
  DeviceSpeechView,
  GoingKnown,
  KeyBinding,
  KeyStatus,
  MicrophoneSettings,
  ModelPlace,
  PanelSettings,
  TalkSettings,
  UpdateStatus,
  VoiceCheck,
  VoiceSample,
  VoiceTypingKeyMode,
  VoiceTypingSettings,
  WakeSettings,
  WritingSettings,
} from '../types'

export const desktopApi = {
  // ── The OS-wide hotkey ─────────────────────────────────────────────

  /**
   * Raise a desktop notification. By name, not through `call`: it is the
   * shell's to post, and only `notify.svelte.ts` should be deciding to. See
   * `crates/jatayu-app/src/notice.rs` for why the plugin does not do it.
   * `url` is where a tap on it goes in the phone app; a desktop has nowhere
   * to send a tap, and drops it. `isPrivate`: an iPhone set to careful shows
   * the title alone.
   */
  postNotification: (
    title: string,
    body: string | null,
    key: string | null,
    url: string | null = null,
    isPrivate = false,
    at: string | null = null,
  ) => invoke<void>('post_notification', { title, body, key, url, private: isPrivate, at }),

  /**
   * The picture on the system clipboard, as the bytes of the file it was
   * offered as -- PNG, JPEG, WebP or GIF, told apart by `sniffPicture` in
   * `clipboard-picture.ts` -- or `null` when there is none. That is the
   * answer on every desktop but Linux's, in a browser, and in mock mode,
   * because everywhere else a pasted picture reaches the page as a file. By name, not through `call`: WebKitGTK gives
   * a paste of a screenshot no files at all, and this is the shell reading
   * the clipboard on the page's behalf. Asked only after a paste that looked
   * like a picture (`clipboard-picture.ts`). See
   * `crates/jatayu-app/src/clipboard.rs`.
   *
   * The shell answers raw bytes, which arrive as an `ArrayBuffer`; the array
   * of numbers is the slow path `put_blob` also keeps for a webview that
   * blocks Tauri's custom protocol. Rejects, as every command does, when
   * there was a picture and it could not be had -- too large, or its owner
   * would not hand it over.
   */
  clipboardImage: async (): Promise<Uint8Array | null> => {
    const raw = await invoke<ArrayBuffer | Uint8Array | number[] | null>('clipboard_image')
    if (!raw) return null
    const bytes =
      raw instanceof Uint8Array
        ? raw
        : Array.isArray(raw)
          ? Uint8Array.from(raw)
          : new Uint8Array(raw)
    return bytes.length > 0 ? bytes : null
  },

  /**
   * Whether the desktop granted the key that raises the palette.
   *
   * False is an ordinary answer, not an error: Wayland has no protocol for an
   * application to claim a global key without the desktop's portal, and not
   * every compositor implements one. The settings pane says so and offers the
   * tray instead.
   */
  hotkeyStatus: () => invoke<KeyStatus>('hotkey_status'),
  setHotkey: (on: boolean) => invoke<KeyStatus>('set_hotkey', { on }),
  /**
   * Ask the desktop for a different key, where it keeps them and
   * `asksDesktop` says it can be asked. Answers once the person has said yes
   * or no in the desktop's own dialog. Where Jatayu claims the keys itself,
   * this changes the palette's; the others are saved with their own settings.
   */
  chooseShortcut: (binding: KeyBinding, shortcut: string) =>
    invoke<KeyStatus>('choose_shortcut', { binding, shortcut }),
  /**
   * A shortcut is being recorded, or that is over. Meanwhile the keys the shell
   * has claimed do nothing but say what they are (`onShortcutPressed`).
   */
  recordShortcut: (on: boolean) => invoke<void>('record_shortcut', { on }),

  /**
   * Writing help: a second OS-wide key, over text selected in any
   * application. Per machine, like the palette's key, and kept by the shell
   * rather than the vault -- see `crates/jatayu-app/src/writing/mod.rs`.
   * Unanswered in mock mode, where the pane leaves the row out.
   */
  writingSettings: () => invoke<WritingSettings>('writing_settings'),
  setWritingSettings: (enabled: boolean, shortcut: string | null = null) =>
    invoke<WritingSettings>('set_writing_settings', { enabled, shortcut }),

  /**
   * Voice typing: a third OS-wide key, over the microphone instead of a
   * selection. Per machine, kept by the shell -- see
   * `crates/jatayu-app/src/voicetyping/mod.rs`. Unanswered in mock mode,
   * where the pane leaves the section out. `null` leaves a field as it is.
   */
  voiceTypingSettings: () => invoke<VoiceTypingSettings>('voice_typing_settings'),
  setVoiceTypingSettings: (
    enabled: boolean,
    shortcut: string | null = null,
    mode: VoiceTypingKeyMode | null = null,
    clean: boolean | null = null,
    finishAfterPause: number | null = null,
    live: boolean | null = null,
  ) =>
    invoke<VoiceTypingSettings>('set_voice_typing_settings', {
      enabled,
      shortcut,
      mode,
      clean,
      finishAfterPause,
      live,
    }),

  /**
   * What this device hears and speaks with, over the vault's choice: a Mac
   * or an iPhone with its own recogniser and voices. Kept by the shell for
   * this device alone -- see `jatayu_core::speech::DeviceSpeech`.
   * `sayOnDevice` is a few seconds in the voice this device would use, a
   * built-in one by id or `null` for its usual.
   */
  deviceSpeech: () => invoke<DeviceSpeechView>('device_speech'),
  setDeviceSpeech: (choice: DeviceSpeech) =>
    invoke<DeviceSpeechView>('set_device_speech', { choice }),
  sayOnDevice: (voice: string | null, speed: number) =>
    invoke<VoiceSample>('say_on_device', { voice, speed }),

  // ── Where this computer's models run ───────────────────────────────

  modelPlace: () => invoke<ModelPlace>('model_place'),
  /** Let other programs on this computer use its models, or stop. */
  shareModels: (on: boolean) => invoke<ModelPlace>('share_models', { on }),
  newModelsKey: () => invoke<ModelPlace>('new_models_key'),
  /** Run them on the model server at `url`; null, in Jatayu again. Refused when
   *  it does not answer. */
  useModelServer: (url: string | null, key: string | null = null) =>
    invoke<ModelPlace>('use_model_server', { url, key }),

  /**
   * The talk key: a fourth OS-wide key, for a spoken conversation with the
   * assistant from anywhere. Per machine, kept by the shell -- see
   * `crates/jatayu-app/src/talk/mod.rs`. Unanswered in mock mode, where
   * the pane leaves the section out. `null` leaves a field as it is.
   */
  talkSettings: () => invoke<TalkSettings>('talk_settings'),
  setTalkSettings: (
    enabled: boolean,
    shortcut: string | null = null,
    mode: VoiceTypingKeyMode | null = null,
    keepReady: boolean | null = null,
    continueMinutes: number | null = null,
  ) =>
    invoke<TalkSettings>('set_talk_settings', {
      enabled,
      shortcut,
      mode,
      keepReady,
      continueMinutes,
    }),
  /** Start a spoken conversation from the panel, or end the one under way. */
  talkToggle: () => invoke<void>('talk_toggle'),

  /**
   * New versions of the app: what is known, a look now, the settings, and
   * becoming the one on offer -- see `crates/jatayu-app/src/updates`. The
   * desktop app's alone. `onUpdateChange` says when the answer is different.
   */
  updateStatus: () => invoke<UpdateStatus>('update_status'),
  updateCheck: () => invoke<UpdateStatus>('update_check'),
  setUpdateSettings: (check: boolean, skipped: string | null) =>
    invoke<UpdateStatus>('set_update_settings', { check, skipped }),
  /** Rejects with `confirm_required` when the vault could not be backed up first. */
  updateInstall: (skipBackup: boolean) => invoke<void>('update_install', { skipBackup }),
  /**
   * The panel in the corner of the screen: which things become a card on it
   * and which stay the desktop's own notifications, and how long its cards
   * stay up. Per machine, kept by the shell -- see
   * `crates/jatayu-app/src/panel/settings.rs`. Refused on a phone and on
   * web access, which have no panel; the pane leaves the section out there.
   */
  panelSettings: () => invoke<PanelSettings>('panel_settings'),
  /** Change them; answers with them as kept. */
  setPanelSettings: (settings: PanelSettings) =>
    invoke<PanelSettings>('set_panel_settings', { settings }),
  /**
   * Tell the panel which theme this window shows, resolved (never
   * `system`), so its cards are drawn in the same one. The main window's
   * alone -- see `app.applyTheme`.
   */
  setPanelTheme: (id: string) => invoke<void>('set_panel_theme', { theme: id }),
  /** Put the panel back in its corner and forget where it was dragged to. */
  panelResetPlace: () => invoke<void>('panel_reset_place'),

  /** What the assistant can do at this computer. The desktop app's alone. */
  deskAbilities: () => invoke<DeskAbilities>('desk_abilities'),

  /** The applications Jatayu may go about in on this computer, and what it
   *  knows of each. The desktop app's alone. */
  goingKnown: () => invoke<GoingKnown[]>('going_known'),
  /** Forget one, and take back the leave. */
  goingForget: (id: string) => invoke<void>('going_forget', { id }),

  /**
   * The wake word: calling the assistant by name instead of pressing the
   * talk key. Per machine, kept by the shell -- see
   * `crates/jatayu-app/src/wake.rs`. Unanswered in mock mode. `null`
   * leaves a field as it is.
   */
  wakeSettings: () => invoke<WakeSettings>('wake_settings'),
  setWakeSettings: (enabled: boolean, pauseInCalls: boolean | null = null) =>
    invoke<WakeSettings>('set_wake_settings', { enabled, pauseInCalls }),

  /**
   * The microphone: hearing only the person's voice, taking other voices out
   * of it, and the stronger noise filter. Per machine, kept by the shell --
   * see `crates/jatayu-app/src/microphone.rs`. `null` leaves a switch as
   * it is.
   */
  microphoneSettings: () => invoke<MicrophoneSettings>('microphone_settings'),
  setMicrophoneSettings: (
    onlyMyVoice: boolean | null = null,
    strictness: VoiceCheck | null = null,
    isolateVoice: boolean | null = null,
    strongNoiseFilter: boolean | null = null,
  ) =>
    invoke<MicrophoneSettings>('set_microphone_settings', {
      onlyMyVoice,
      strictness,
      isolateVoice,
      strongNoiseFilter,
    }),
  /** Download a filter's model to this computer, stop downloading it, or
   *  remove it. Progress is read from `microphoneSettings` again. */
  microphoneModel: (id: string, action: 'download' | 'cancel' | 'delete') =>
    invoke<MicrophoneSettings>('microphone_model', { id, action }),
}

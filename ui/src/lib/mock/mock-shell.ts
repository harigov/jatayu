// The shell's own odds and ends: windows, the tray, the badge, updates, the
// panel and this device's voice.

import type {
  PanelSettings,
  UpdateStatus,
  DeviceSpeech,
  DeviceSpeechView,
  GoingKnown,
} from '../types'
import { VaultError } from '../types'
import { mockVoiceSample } from './mock-voice'
import { str } from './mock-db'
import { mockModelPlaceCommand } from './mock-model-place'

/** This "machine" as a Mac with three voices of its own. */
let mockDeviceSpeech: DeviceSpeechView = {
  choice: {},
  device: 'Mac',
  ownSpeech: true,
  hearing: { available: true },
  speaking: { available: true },
  voices: [
    { id: 'samantha', name: 'Samantha', language: 'English (US)', natural: false },
    { id: 'ava', name: 'Ava', language: 'English (US)', natural: true },
    { id: 'daniel', name: 'Daniel', language: 'English (UK)', natural: true },
  ],
  remote: false,
}

/** No new version, unless the address has `?update` (or `?update=page`, for a
 *  copy that cannot replace itself). `&nobackup` has the backup before it fail. */
let mockUpdate: UpdateStatus = {
  supported: true,
  current: '1.0.0',
  check: true,
  skipped: null,
  checkedAt: null,
  error: null,
  available: new URLSearchParams(location.search).has('update')
    ? {
        version: '1.1.0',
        published: '2026-12-12T09:00:00Z',
        page: 'https://github.com/harigov/jatayu/releases',
        installs: new URLSearchParams(location.search).get('update') !== 'page',
        asksPassword: true,
        size: 119_090_142,
        skipped: false,
      }
    : null,
  progress: null,
  // `?gap` is about a vault on another computer, with none here to copy.
  backup: new URLSearchParams(location.search).has('gap') ? 'notHere' : 'notSetUp',
}

/** The panel's settings on this "machine", as `panel/settings.rs` starts
 *  them. */
let panelSettings: PanelSettings = {
  mail: 'panel',
  notes: 'panel',
  asks: 'panel',
  mailSeconds: 20,
  notesSeconds: 120,
  recordingCard: true,
}

/** Whether this "computer" starts Jatayu at sign-in. */
let startsAtLogin = false

/** The lock over this "computer's" windows, which `mock.ts` reads and lifts. */
export const mockWindows = { locked: false }

/** The apps with an icon of their own here. `?icons=none` is a computer that
 *  has none to give, as a Mac is. */
let appIconsAdded: string[] = []

function mockAppIcons() {
  const none = new URLSearchParams(location.search).get('icons') === 'none'
  return { place: none ? null : 'applications', added: [...appIconsAdded], problem: null }
}

export const MOCK_SHELL_SHELL_COMMANDS: ReadonlySet<string> = new Set([
  'set_tray_meeting',
  'start_at_login',
  'set_start_at_login',
  'set_badge',
  'open_app_window',
  'show_in_main',
  'reopen_app_windows',
  'lock_windows',
  'window_hidden',
  'page_ready',
  'app_icons',
  'set_app_icon',
  'update_status',
  'update_check',
  'set_update_settings',
  'update_install',
  'panel_settings',
  'set_panel_settings',
  'model_place',
  'share_models',
  'new_models_key',
  'use_model_server',
  'device_speech',
  'set_device_speech',
  'say_on_device',
  'set_panel_theme',
  'panel_reset_place',
  'desk_abilities',
  'going_known',
  'going_forget',
  'save_export',
  'save_mail_part',
  'save_text',
  'save_blob',
  'share_page_as_pdf',
])

/** The applications the assistant may go about in. Made up. */
let goingKnown: GoingKnown[] = [
  {
    id: 'slack',
    app: 'Slack',
    since: '2026-12-31T11:00:00Z',
    said: [
      'Ctrl+K finds a channel, from slack.com: seen to work',
      'Alt+Down goes to the next one, from slack.com: not tried yet',
      'The message box is under the conversation: seen to work',
    ],
  },
]

/** Answers the commands above, as the service would. */
export function mockShell(cmd: string, args: Record<string, unknown>): unknown {
  switch (cmd) {
    // ── The shell's own tray, called by name -- see `api.ts`'s `setTrayMenu`,
    //    `hideTray` and `setTrayMeeting` ─────────────────────────────────
    //
    // Unreachable in practice: every call site is gated by `tray.supported`
    // (`!isMock`, see `lib/shell/tray.svelte.ts`), the same reason `set_tray_menu`
    // and `hide_tray` above them have never needed a case of their own
    // either. Stubbed anyway, harmlessly, rather than left to fall through
    // to the "no mock for command" default below.

    case 'set_tray_meeting':
      return undefined

    case 'start_at_login':
      return { on: startsAtLogin, problem: null }

    case 'set_start_at_login':
      startsAtLogin = args.on === true
      return { on: startsAtLogin, problem: null }

    // The badge on the application's icon. Unreachable for the same reason:
    // `badge.supported` is `!isMock` -- see `lib/shell/badge.svelte.ts`.
    case 'set_badge':
      return undefined

    // An app in a window of its own -- see `lib/shell/appwindow.ts`. A tab here,
    // on a sample vault of its own: the preview has one page per tab, so
    // nothing written in one reaches the other, but the window's shape --
    // one app, no app bar -- can be looked at.
    case 'open_app_window':
      window.open(`${location.pathname}?window=${str(args.section)}`, '_blank')
      return undefined

    case 'show_in_main':
    case 'reopen_app_windows':
    case 'page_ready':
    case 'window_hidden':
      return undefined

    case 'lock_windows':
      mockWindows.locked = true
      return true

    case 'app_icons':
      return mockAppIcons()

    case 'set_app_icon':
      appIconsAdded = appIconsAdded.filter((s) => s !== args.section)
      if (args.on === true) appIconsAdded.push(str(args.section))
      return mockAppIcons()

    case 'update_status':
      return structuredClone(mockUpdate)

    case 'update_check':
      mockUpdate = { ...mockUpdate, checkedAt: new Date().toISOString() }
      return structuredClone(mockUpdate)

    case 'set_update_settings': {
      const { available } = mockUpdate
      mockUpdate = {
        ...mockUpdate,
        check: args.check === true,
        skipped: (args.skipped as string | null) ?? null,
        available: available && { ...available, skipped: args.skipped === available.version },
      }
      return structuredClone(mockUpdate)
    }

    case 'update_install':
      if (args.skipBackup !== true && new URLSearchParams(location.search).has('nobackup')) {
        throw new VaultError(
          'confirm_required',
          'The vault could not be backed up first: the folder is not there.',
        )
      }
      mockUpdate = { ...mockUpdate, progress: { step: 'installing', done: 0, total: 0 } }
      return undefined

    // The panel in the corner of the screen -- see `api.ts`'s
    // `panelSettings`. No panel in a browser tab, but its settings are kept
    // here so Settings → General can be looked at and changed; the theme and
    // the corner have nothing to tell.
    case 'panel_settings':
      return { ...panelSettings }

    case 'set_panel_settings':
      panelSettings = { ...(args.settings as PanelSettings) }
      return { ...panelSettings }

    // Where the models run. See `mock-model-place.ts`.
    case 'model_place':
    case 'share_models':
    case 'new_models_key':
    case 'use_model_server':
      return mockModelPlaceCommand(cmd, args)

    case 'device_speech':
      return structuredClone(mockDeviceSpeech)

    case 'set_device_speech':
      mockDeviceSpeech = {
        ...mockDeviceSpeech,
        choice: structuredClone(args.choice as DeviceSpeech),
      }
      return structuredClone(mockDeviceSpeech)

    case 'say_on_device':
      return mockVoiceSample()

    // This "computer" is a GNOME one, as its screen time is.
    case 'desk_abilities':
      return {
        apps: true,
        files: true,
        sections: true,
        media: true,
        volume: true,
        settings: ['do_not_disturb', 'dark_mode', 'night_light'],
        lock: true,
        copy: true,
        see: true,
        act: true,
        go: true,
        system: 'Linux',
      }

    case 'going_known':
      return structuredClone(goingKnown)

    case 'going_forget':
      goingKnown = goingKnown.filter((a) => a.id !== args.id)
      return undefined

    case 'set_panel_theme':
    case 'panel_reset_place':
      return undefined

    // Giving files out: as though the save dialog was answered. A page made
    // into a PDF goes to a share sheet, which announces nothing.
    case 'save_export':
    case 'save_mail_part':
    case 'save_text':
    case 'save_blob':
      return true

    case 'share_page_as_pdf':
      return false
    default:
      throw new VaultError('unknown', `no mock for command ${cmd}`)
  }
}

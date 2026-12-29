import { invoke, type OpenItem } from './transport'
import type { AppIcons, BadgeSources, LoginStart, TrayMenuItem } from '../types'
import type { Section } from '../apps'

export const windowApi = {
  /**
   * Import a file the user dropped or picked; returns its content address.
   *
   * The buffer is the whole payload rather than a field inside one, which
   * looks like a slip and is not: Tauri sends a top-level `ArrayBuffer` as
   * raw bytes and anything else as JSON. Wrapped in an object, a 100 MB
   * video became a hundred million JSON numbers -- hundreds of megabytes of
   * text to build, post and parse -- and froze the window while it did.
   * `put_blob` reads the request body to match.
   */
  putBlob: (bytes: Uint8Array) => invoke<string>('put_blob', bytes),

  /** Tells the shell that pending writes have landed and it may close. */
  readyToClose: () => invoke<void>('ready_to_close'),

  /**
   * Put these items in the tray menu, raising the icon if it is not up.
   *
   * False means this desktop has nowhere to put one -- a Linux session with
   * no StatusNotifier host -- rather than that something went wrong.
   */
  setTrayMenu: (items: TrayMenuItem[]) => invoke<boolean>('set_tray_menu', { items }),
  /** Take the tray icon down. */
  hideTray: () => invoke<void>('hide_tray'),
  /**
   * Turn the tray's optional "show the next meeting" line on or off.
   *
   * A machine preference rather than a vault one -- see
   * `lib/shell/tray.svelte.ts`'s `meetingPref` -- so this is called with the
   * *effective* value (the preference, collapsed with the tray switch
   * itself being on) rather than mirroring a vault write.
   */
  setTrayMeeting: (on: boolean) => invoke<void>('set_tray_meeting', { on }),

  /** Whether Jatayu starts when the person signs in to this computer. A
   *  desktop's own window only. */
  startAtLogin: () => invoke<LoginStart>('start_at_login'),
  setStartAtLogin: (on: boolean) => invoke<LoginStart>('set_start_at_login', { on }),

  /** Lock every window of Jatayu on this computer. False, and nothing locked,
   *  for a vault with no password. `wait` answers once the others have written
   *  out what was typed in them. A desktop only. */
  lockWindows: (wait: boolean) => invoke<boolean>('lock_windows', { wait }),
  /** This page is on its lock screen with nothing left to write. */
  windowHidden: () => invoke<void>('window_hidden'),
  /** The main page says it has started, on whatever screen. A desktop only. */
  pageReady: () => invoke<void>('page_ready'),

  /** Which apps have an icon of their own on this computer. */
  appIcons: () => invoke<AppIcons>('app_icons'),
  setAppIcon: (section: Section, on: boolean) => invoke<AppIcons>('set_app_icon', { section, on }),

  /**
   * Open an app in a window of its own, or bring forward the one already
   * showing it. See `lib/shell/appwindow.ts`.
   */
  openAppWindow: (section: Section) => invoke<void>('open_app_window', { section }),
  /**
   * Open the apps that had a window of their own when the app last ran, where
   * they were, out of `apps`: the ones there are to show. Once in the life of
   * the process; see `crates/jatayu-app/src/windows/keep.rs`.
   */
  reopenAppWindows: (apps: Section[]) => invoke<void>('reopen_app_windows', { apps }),
  /**
   * From a window of one app: bring the main window forward showing another
   * app, or Settings at a tab. `main` means the main window even for an app
   * that has a window open.
   */
  showInMain: (asked: {
    section?: Section
    settings?: string
    part?: string | null
    heading?: string | null
    open?: OpenItem
    main?: boolean
  }) =>
    invoke<void>('show_in_main', {
      section: asked.section ?? null,
      settings: asked.settings ?? null,
      part: asked.part ?? null,
      heading: asked.heading ?? null,
      open: asked.open ?? null,
      main: asked.main ?? null,
    }),
  /**
   * Choose what the number on the application's icon counts; nothing chosen
   * takes it off. The shell does the counting, and keeps it current with the
   * window hidden -- see `crates/jatayu-app/src/badge.rs`.
   */
  setBadge: (sources: BadgeSources) => invoke<void>('set_badge', { sources }),
}

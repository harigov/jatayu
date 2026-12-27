/**
 * What this page is running on, decided in one place.
 *
 * The interface runs in four places: the desktop shell's webview (WebKitGTK,
 * WKWebView or WebView2), the phone shell's (Android's WebView, iOS's
 * WKWebView), an ordinary browser on web access, and the browser-only mock
 * in development. Most of the interface does not care which. The few places
 * that do -- a keyboard label, the custom scheme's address, whether there is
 * a shell to ask -- read it from here rather than sniffing `navigator` each
 * in its own way, so a new platform is one more line here rather than a hunt
 * through components.
 *
 * Imports nothing, so a secondary window (`panel/`, `writing/`,
 * `voicetyping/`) can use it without pulling in `api.ts`. The transport
 * decisions built on top of these -- mock, web access, the phone shell --
 * stay in `api.ts` (`isMock`, `isWeb`, `mobileShell`, `hasShell`); the
 * phone's layout rule stays in `phone.svelte.ts` and `docs/mobile.md`.
 *
 * Each Apple check below is a different question, kept apart on purpose:
 * they disagree on an iPhone, whose user agent says "like Mac OS X" while its
 * `navigator.platform` says "iPhone". Pick the one the call site meant; do
 * not swap one for another without checking what an iPhone should see.
 */

const nav: Navigator | undefined = typeof navigator !== 'undefined' ? navigator : undefined

/**
 * Inside a Tauri shell -- the desktop app or the phone app -- rather than a
 * browser tab. `api.ts`'s `hasShell` is this same fact.
 */
export const inShell: boolean = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

/**
 * An Apple keyboard is likely: `navigator.platform` names a Mac, an iPhone or
 * an iPad. What the command bar, the top bar and the reader use to show ⌘
 * rather than Ctrl.
 */
export const appleKeyboard: boolean = /Mac|iPhone|iPad/.test(nav?.platform ?? '')

/**
 * `navigator.platform` names a Mac (and not an iPhone or iPad). The editor's
 * toolbar and the writing popup's paste key.
 */
export const macPlatform: boolean = /mac/i.test(nav?.platform ?? '')

/**
 * The user agent mentions "Mac". True on a Mac, and on an iPhone or iPad too
 * ("like Mac OS X"). What the shortcut labels in mail and Settings test.
 */
export const userAgentMac: boolean = nav?.userAgent?.includes('Mac') ?? false

/** The user agent mentions "Android": the Android phone shell, or a browser
 *  on an Android phone. */
export const userAgentAndroid: boolean = nav?.userAgent?.includes('Android') ?? false

/** The user agent mentions "Windows". */
export const userAgentWindows: boolean = nav?.userAgent?.includes('Windows') ?? false

/**
 * An iPhone or an iPad, in the app or in a browser. An iPad calls itself a
 * Mac, in its user agent and its `navigator.platform` alike; a Mac has no
 * touch screen. Asked each time rather than once, unlike the rest, since
 * tests ask it of several devices.
 */
export function isIOS(): boolean {
  if (typeof navigator === 'undefined') return false
  const agent = navigator.userAgent
  return /iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1)
}

/** What to call the handheld device in the person's hand, in a sentence. */
export function handheld(): 'iPad' | 'iPhone' | 'phone' {
  if (!isIOS()) return 'phone'
  return /iPhone|iPod/.test(navigator.userAgent) ? 'iPhone' : 'iPad'
}

/** Whether this device is likely to answer a call or a text message link: a
 *  phone, or a Mac handing it to one. */
export function canDial(): boolean {
  if (typeof navigator === 'undefined') return false
  return /Android|iPhone|iPad|iPod|Mac/.test(navigator.userAgent)
}

/** "iPhone · Safari": what Settings calls this browser among the phones. */
export function deviceLabel(ua: string = navigator.userAgent): string {
  const device = /iPhone/.test(ua)
    ? 'iPhone'
    : /iPad/.test(ua)
      ? 'iPad'
      : /Android/.test(ua)
        ? 'Android'
        : /Mac OS X|Macintosh/.test(ua)
          ? 'Mac'
          : /Windows/.test(ua)
            ? 'Windows'
            : /Linux|X11/.test(ua)
              ? 'Linux'
              : 'Browser'
  const browser = /Edg\//.test(ua)
    ? 'Edge'
    : /Firefox\//.test(ua)
      ? 'Firefox'
      : /Chrome\//.test(ua) || /CriOS\//.test(ua)
        ? 'Chrome'
        : /Safari\//.test(ua)
          ? 'Safari'
          : ''
  return browser ? `${device} · ${browser}` : device
}

/**
 * What this desktop calls the strip of the screen the tray icon is in, which
 * has three names. The wrong one is how a setting becomes unfindable: nobody
 * on macOS goes looking for a "system tray".
 */
export const trayWord: string = userAgentMac
  ? 'menu bar'
  : userAgentWindows
    ? 'notification area'
    : 'system tray'

/** And where the application's own icon is, on a desktop. */
export const dockWord: string = userAgentMac ? 'Dock' : userAgentWindows ? 'taskbar' : 'dock'

/** A folder on another disk, written the way this system writes one. */
export const backupFolderExample: string = userAgentWindows
  ? 'E:\\Backups\\Jatayu'
  : userAgentMac
    ? '/Volumes/Backup Disk/Jatayu'
    : '/media/you/Backup Disk/Jatayu'

/**
 * The webview serves the shell's custom scheme as `http://jatayu.localhost`
 * rather than as `jatayu://localhost`: Tauri does this on Windows (WebView2)
 * and on Android. `crates/jatayu-app/src/protocol/` accepts both shapes.
 */
export const schemeOverHttp: boolean = userAgentWindows || userAgentAndroid

/**
 * The origin the shell's custom scheme answers on, for one of its hosts:
 * `jatayu://<host>` where the webview allows a custom scheme, and
 * `http://jatayu.localhost/<host>` where it maps custom schemes onto an
 * http origin (see {@link schemeOverHttp}) -- there the scheme's own host has
 * nowhere to ride but the first path segment. `host` is `localhost` for
 * blobs, which is the one host that keeps no path segment of its own.
 */
export function schemeOrigin(host: string): string {
  if (schemeOverHttp) {
    return host === 'localhost' ? 'http://jatayu.localhost' : `http://jatayu.localhost/${host}`
  }
  return `jatayu://${host}`
}

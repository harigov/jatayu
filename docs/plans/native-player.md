# The phone's own player

Podcasts and recordings used to play in the page's media element everywhere.
On a phone that breaks: iOS stops the page's script a few seconds after a
pause, so the AirPods' or the lock screen's Play reached nobody until the app
was opened, and Android's web view shows the system no media controls at all.
So on a phone the sound is played by the phone's own player -- `AVPlayer` on an
iPhone, Media3's `ExoPlayer` on Android -- which the system wakes for a press.

(Owner, 22 Dec 2026: a real native player, not silence played to keep the page
awake; and platform-specific code behind one interface, each platform's in a
file of its own.)

## The layers

| Where | What |
|---|---|
| `ui/src/lib/audio/player.ts` | `AudioPlayer`: the one interface the player store plays through. Nothing in it names a platform. |
| `ui/src/lib/audio/web.ts` | `WebAudioPlayer`: the page's media element and `navigator.mediaSession`. Desktop, web access, every film. |
| `ui/src/lib/audio/native.ts` | `NativeAudioPlayer`: the phone app's, through the shell. |
| `ui/src/lib/audio/choose.ts` | Which of them plays a thing. The only place that asks what this is running on. |
| `ui/src/lib/player.svelte.ts` | The store: what is loaded, Up Next, what comes next. Talks to `AudioPlayer` only. |
| `crates/jatayu-app/src/phone/player/deck.rs` | `Deck`: pure rules, no Tauri, tested on a desktop. What was heard, when to report, ads, the sleep timer, what plays next. |
| `crates/jatayu-app/src/phone/player/shell.rs` | The task that holds the deck: the page's orders, the phone's events, the file's bytes, the reports. |
| `crates/jatayu-phone/src/player.rs` | The contract with the native code, the same for both phones. |
| `crates/jatayu-phone/ios/Sources/AudioPlayer.swift` | `AVPlayer`, `MPRemoteCommandCenter`, `MPNowPlayingInfoCenter`. |
| `crates/jatayu-phone/android/.../AudioPlayer.kt`, `PlayerService.kt` | `ExoPlayer`, `MediaSessionService`. |

## Who does what

The page may be asleep at any moment while the native player plays, so
everything that must happen on time happens in the shell, in the deck, whether
the page is awake or not (one path, not two): progress reported every 15 s, at
a pause, a seek and the end; an ad stepped over; the sleep timer; the next
thing started. The page says what it wants (`PageOrder`) and draws what it is
told (`Snapshot`, the whole state each time, so a page that missed some of
them is right after the next one). `AudioPlayer.runsItself` says which kind of
player it is: `false`, and the store does all that itself as it always has.

What plays next is worked out by the page ahead of time (Up Next, then its
fallbacks) and handed over (`next`). When the deck runs out, or the next thing
is an article to be read aloud, it stops and says `ended`; an awake page goes
on by its own rules.

The native side is only a player: it loads, plays, pauses, seeks, says what it
is doing, and answers the system's controls itself, at once -- a press while
the process was suspended must not wait on Rust.

## Bytes

A file is read through the shell from whichever vault is open, on this phone or
on a computer, sealed or not. The native player asks for a piece (`read`), the
shell answers it (`playerBytes`, base64, at most 512 KB). No loopback server:
iOS takes a suspended app's listening sockets away, and an address is one more
thing another app could ask.

## Limits

- An app the system has ended is not woken by a press; it has to be opened.
- A kind of file the phone's player cannot play (Ogg Opus, on some iPhones) is
  played by the page's element instead, as before.

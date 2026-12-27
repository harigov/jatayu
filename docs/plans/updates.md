# Updates: the app offering its own next version

The desktop app finds out about a new release by itself, and becomes it when
the person says so. There is no server: a release on GitHub carries a file
that describes it, and the app reads the newest one's.

Code: `crates/jatayu-app/src/updates` (the shell does all of it),
`ui/src/lib/updates.svelte.ts`, `UpdatesSection.svelte` (Settings → General)
and `UpdatePill.svelte` (the top bar). The release's half is
`scripts/update-manifest.mjs` and the `update` job of
`.github/workflows/release.yml`.

## What happens

1. **A look**, once a day: `releases/latest/download/latest.json`. The answer
   is kept in `updates-seen.json`, so starting the app again neither asks
   again nor forgets a version already found. It keeps looking once a day while
   a version is on offer, so a newer release replaces it, and Settings has
   "Check for updates" to ask now, offered even while one is on offer. It can
   be turned off. A failed look is logged and not mentioned; one somebody asked
   for says why.
2. **An offer**: one notice, "Jatayu X is out", then "Update" in the top bar
   and the details in Settings. The notice goes the way of every other
   (`docs/plans/notices.md`, source `versions`, key `app-version`): on the
   desktop or in the window, wherever the person is, once for each version. A
   click on it opens Settings → General. It is not sent when the person asked
   for the look themselves. "Skip this version" ends the offer for that
   version.
3. **The update**, when pressed: download and check; back up the vault; put
   the new version in place; quit as the tray's Quit does, which saves what
   was being typed and locks the vault; start again. A meeting being recorded,
   or a conversation with the assistant, has to end first; one that begins
   while the password is being typed is waited for. Background jobs
   need not: they resume.

| Installed as | Put in place by |
|---|---|
| `.deb`, `.rpm` | `pkexec` and the package manager, while the app runs |
| AppImage | one rename, while the app runs |
| macOS `.app` | unpacked beside the old one, `codesign --verify`, then the two swapped, while the app runs |
| Windows `.exe`, `.msi` | the installer, started as the app ends, which starts the app again |
| built from source | nothing: the offer links to the release's page |

The browser extension in Chrome and its relatives follows the app
([extension-updates.md](extension-updates.md)).

Phones have TestFlight, and a server is updated by whoever runs it. A desktop
whose vault is on a server checks the protocol number when it connects, and
says which of the two is older.

## Why it is believed

`latest.json` is `{ signed, signature }`. `signed` is the description as text:
the version, and each installer's address, size and SHA-256. `signature` is
minisign's over that text, checked against two keys that are built in:
`crates/jatayu-app/updater.pub`, whose private half the release workflow holds,
and `updater-spare.pub`, whose private half is kept offline and never in CI.
Either is believed, so losing or dropping one still leaves a way to send an
update; a key is retired by shipping a build whose list leaves it out (the
steps are under "Releasing" in the README). One signature covers every file,
and an old release cannot be offered as a new one by somebody who can write to
the release page but does not have a key. What such a person can do is keep new
versions from being heard of.

The workflow signs in a job with no build scripts and no token that can write
to the repository, and checks its signature against those keys before anything
is published. A build whose `updater.pub` is empty never looks. Every job that
reads a signing secret or publishes runs in the `release` environment, from
`main` only.

## Backups

A newer version may change the vault so that an older one refuses it. With a
backup destination set, a backup is made and waited for, and a failure is put
to the person ("Update without a backup?"). With none, Settings says so before
the button. It does not copy the database itself: that is gigabytes on a
vault with mail in it, in a place nobody would think to look.

## The Mac app's signature

Developer ID, hardened runtime, notarised, stapled. macOS keeps permissions
(microphone, accessibility) by who signed an app, so they outlast an update;
an ad hoc signature is a new stranger each time.

Under the hardened runtime the system refuses some things without even asking
unless `Entitlements.plist` claims them. (That file has no comments because
Apple's own tools can fail to read one that does.) It claims two:

- `device.audio-input`, the microphone;
- `automation.apple-events`, for dark mode through System Events
  (`src/desk/macos/settings.rs`).

Hearing what a call plays, pressing keys in other apps and Apple's speech
recogniser are asked about without a claim. Nothing is made executable while
running and no library signed by others is loaded, so neither is claimed.

The app is compiled before the certificate is there, and packed after
(`tauri build --no-bundle`, then `tauri bundle`), and for a release the packing
is a job of its own on a runner that compiles nothing, so that no crate's build
script is ever run beside it. `scripts/pack-mac-app.sh` does the packing.

## Why not `tauri-plugin-updater`

Its current versions need Tauri 2.12, and this repository is on 2.11 with
`tao` and `wry` patched. The newest that fits, 2.12.0, deletes the Mac app
when an install fails (fixed in 2.13.2), sets `SSL_CERT_FILE` to Debian's path
for the whole process at each check (2.13.1), and runs `dpkg -i`, which leaves
the package broken when a release needs a new library. The key is made with
the same tool, so moving to the plugin later needs no new one.

## Trying it

A debug build, or one with `--features drive`, takes `JATAYU_UPDATE_URL` and
`JATAYU_UPDATE_KEY` (the contents of a `.pub`) from its environment, and plain
http. `bundle_type()` is written into the program by the bundler, so only a
bundled one knows how it was installed. In the interface's preview, `?update`
has a new version out, `?update=page` one it cannot install, and
`&nobackup` a backup that fails.

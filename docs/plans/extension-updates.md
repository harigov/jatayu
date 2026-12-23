# The browser extension updates itself

Status: built, December 2026. Chrome, Edge, Brave and other Chromium browsers.
Firefox and Safari are updated by hand; see the end.

A browser updates an extension by itself only when it came from the browser's
store. Ours comes from a zip on the release page, so each release meant
unzipping, replacing a folder and pressing reload, in every browser. Now the
desktop app, which updates itself ([updates.md](updates.md)), brings the
extension along.

## How it works

1. **The app carries the extension.** The build of the extension that Chrome
   takes is inside the desktop app (`crates/jatayu-app/build.rs` lists the
   files, `src/browserext.rs` uses them).
2. **Once, by hand.** Settings → Connections → Browser → **Get the extension**
   puts it in `Jatayu browser extension` in the home folder. The person loads
   that folder in the browser (Developer mode, Load unpacked) and connects.
3. **The app refreshes the folder** a minute after it starts, when the folder
   is there and holds an older version.
4. **The extension notices.** Every thirty seconds `update.js` compares the
   version it is running with the one in `manifest.json` on the disk. When
   they differ it reloads itself, which makes the browser read the folder
   again. The connection, the options and the limits' counts are kept.

The folder is in plain sight, not under `~/.local/share` or the like: a browser
installed as a snap cannot read hidden folders. It is beside `~/Jatayu` and not
inside, because that folder's contents are the vault's Files.

## The folder

- Only the button makes it. A folder that was deleted is not put back.
- It is ours when the `name` in its `manifest.json` is, or, with no manifest to
  read, when nothing in it has a name we do not ship. Anything else with that name is
  left alone, and Settings says so.
- **A refresh never replaces a newer version**: two copies of the app on one
  computer would otherwise take turns. The button does as it is told.
- **Nothing is half written.** Every file is written to `.new` inside the
  folder and read back first; only then are they moved into place,
  `manifest.json` last. So the version on the disk changes only when all the
  rest is there. A refresh that fails is tried again ten minutes later, and one
  that was cut off half way at the next start: files are compared by content,
  not by version alone.
- Files that are no longer shipped are left where they are. Nothing loads them,
  and the version still running may.
- An app that was built and not installed (`cargo run`, a test) does not
  refresh anything by itself.

## The reload

A reload closes the extension's own pages and empties `storage.session`. So:

- It waits while the drawer or the menu is open, or a page of the extension
  (options, a blocked site) is the tab in front.
- It never happens while a reply is running or something is being saved. Both
  hold a shared Web Lock, `jatayu-busy`; the reload takes it alone or not at
  all.
- With the drawer open, the drawer says there is a new version and has an
  **Update** button, because a drawer can stay open for days. Pressing it
  closes the drawer: a browser opens one only for a press of its own button.
- What `storage.session` held is written to `storage.local` for the moment the
  reload takes and taken back: the screen time not sent yet, and which
  conversation each window's drawer was in. What the person typed is not
  written to the disk.
- Tabs of the extension that were in the background are opened again.
- One version is tried once. If the browser came back with the old one, the
  extension does not go round and round; the browser's next start reads the
  folder anyway.
- It only happens in a copy loaded from a folder (`management.getSelf()` says
  `development`). A copy from a store, or one put there by policy, is the
  browser's to update.

## New permissions

A copy loaded from a folder is given whatever its manifest asks for, without
the question a store update brings. So when a refresh adds a permission or a
website, the app says which in a notice (source `versions`, key
`browser-extension`).

## Version numbers

A browser takes one to four whole numbers and no suffix, so until now every
alpha was `1.0.0`. The extension now has the number the Windows installer
already has, `<version>.<n>` (`bundle.windows.wix.version`, 1.0.0.13 for
1.0.0-alpha.13), which rises with every release. `version_name` keeps the words.
The release's plan job fails when they disagree. The zips are named by it too.

## What it trusts

Any program running as the person can change the folder, and the browser would
load it. The same program could already change the browser's profile, or the
folder an unzipped extension was loaded from, so this opens nothing new.

## Not done

- **Firefox** updates an extension that is signed by Mozilla and names an
  `update_url`. That needs a Mozilla account and its key in the release
  workflow. The rising version numbers were the other thing it needed.
- **Safari** takes its extension from an app. Inside the Mac app it would be
  updated with it.
- **The Chrome Web Store** would replace all of this for Chromium browsers,
  after its review.

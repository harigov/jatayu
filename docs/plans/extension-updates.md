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
   version it is running with the one `manifest.json` on the disk points at.
   When they differ it reloads itself, which makes the browser read the
   manifest again. The connection, the options and the limits' counts are kept.

The folder is in plain sight, not under `~/.local/share` or the like: a browser
installed as a snap cannot read hidden folders. It is beside `~/Jatayu` and not
inside, because that folder's contents are the vault's Files.

## The folder

- Only the button makes it. A folder that was deleted is not put back.
- Inside it, **each version has a folder of its own**, and `manifest.json`
  points into the current one:

  ```
  Jatayu browser extension/
    manifest.json            "service_worker": "1.0.0.14-3fa9c2d1/background.js"
    1.0.0.13-0b77e1c4/       what a browser may still be running
    1.0.0.14-3fa9c2d1/
  ```

  A running extension reads its pages and the files it puts in web pages from
  the disk each time. Were they replaced under it, an old drawer would work with
  a new page agent for as long as it stayed open. The eight digits are of the
  contents, so nothing that differs ever takes another's place, whatever its
  number says. In the extension, `JatayuPage.ownFile` gives the path of a file
  beside the one that asks.
- **Nothing is half written.** The files are written and read back first, and
  the manifest last, in one step. Until then the browser has the old version,
  whole. A refresh that fails is tried again ten minutes later, and one that was
  cut off at the next start: files are compared by content.
- The version before the current one and the three newest others stay, for
  browsers that have not reloaded: a drawer can be left open through more than
  one update. Older ones are deleted: only folders with a name of that form, and
  nothing else that is in there.
- It is ours when the `name` in its `manifest.json` is, or, with no manifest to
  read, when there is nothing in it but versions. Anything else with that name
  is left alone, and Settings says so.
- **A refresh never replaces a newer version**: two copies of the app on one
  computer would otherwise take turns. The button does as it is told.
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
- The browser closes the extension's tabs, those it had put to sleep too. They
  are opened again, at the same page of the new version.
- A tab that names a version since deleted (the browser brought back an old
  session) is sent to the same page of the running one.
- One version is tried once. If the browser came back with the old one, the
  extension does not go round and round; the browser's next start reads the
  folder anyway.
- It only happens in a copy that is in a version's folder, which is the app's
  doing. The release's zip and a checkout have their files beside the manifest;
  they are replaced and reloaded by hand, since nothing says when the last file
  has arrived.

## New permissions

A copy loaded from a folder is given whatever its manifest asks for, without
the question a store update brings. So when a refresh or the button adds a
permission or a website, the app says which in a notice (source `versions`, key
`browser-extension`).

## Version numbers

A browser takes one to four whole numbers and no suffix, so until now every
alpha was `1.0.0`. The extension now has the number the Windows installer
already has, `<version>.<n>` (`bundle.windows.wix.version`, 1.0.0.13 for
1.0.0-alpha.13), which rises with every release. `version_name` keeps the words.
The release's plan job fails when they disagree, or when the number is not
higher than the last release's. The zips are named by it too.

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

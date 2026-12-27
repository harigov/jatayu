# Before announcing

Status: built, December 2026.

What changed in the release before Jatayu is announced to more people, and why.
It had been used by few, who knew what it did. Somebody new has to be able to
trust what the app and the website say about it, keep what they put in it
through updates, and find nothing switched on that they did not ask for. Each
line below is a rule the code now keeps. The detail is in
[`../design.md`](../design.md).

## Decisions

- **Computer control is off and asked for.** Opening apps, seeing the screen
  and using the mouse and keyboard stay off until somebody turns them on; setup
  asks. A connected computer uses this one only if this one allows it.
- **Journal and note files are sealed in new vaults** made with a password. An
  older vault is asked, and sealing what it already holds is its owner's press.
- **Nothing is read or fetched unasked.** A new vault describes no pictures,
  transcribes no recordings and loads no mail pictures until told to. A meeting
  brief searches the web only while web search is on. A computer records screen
  time only after a yes.
- **Sending by another tool is a choice**: Off, Ask me first, or Send without
  asking, per account. Jatayu itself always asks.
- **The protocol is a range.** Each side says the oldest version it works with,
  and a release keeps serving the clients of the last 90 days.
- **The schema number rises with any sealed shape**, so an older build refuses
  the vault rather than drop what it does not know.
- **There is a spare update key**, kept apart from the one releases are signed
  with, so that losing the first does not strand installed copies.
- **The app ids stay as they are.** Changing one would make every installed copy
  a different app.

## By area

**Releases.** A release is built and signed in the `release` environment, which
only `main` may use. `SECURITY.md` says how to report a problem privately.

**The vault and what survives.** A newer format or schema is refused with a
sentence rather than rewritten, and a handle without the write lock never
migrates. One record that cannot be read does not stop unlock, lists or export,
while anything that removes or rebuilds from a whole list reads strictly. A
repeat keeps its series, a tracked dose keeps its offset, and a document with
parts this build does not know opens read-only and is saved as it was.

**Backup and restore.** A destination has one writer, and never holds the
folder it is backing up. A file that cannot be restored is named and the rest
come back. Mail that was waiting to be sent comes back as drafts, and a
server's database is not replaced without being told to.

**Devices and servers.** A device can be removed, and a changed password
reaches the others. An `http://` model is accepted on this computer and the
home network only. A proxy's forwarded address counts only when the proxy is
named.

**The assistant.** After it has read something private it asks before clicking
or typing on a page, and follows only a few of a page's own links before asking.
Changes to mail that are hard to see afterwards are asked about once somebody
else's words are in the turn. A card shows the whole of what it will do, or
offers no yes.

**What it draws and reads.** Drawn pages get no network. Outside files are read
within limits of depth and size. A file that arrived from somebody else is
marked as downloaded where the system has such a mark.

**Phones and the browser extension.** Android's backup and device transfer
leave the app's data out. The extension sends its connection code only to a
local address that has shown it holds it, and asks before opening a signed-in
page for a vault that is elsewhere.

## What Jatayu says about itself

- `ui/src/help/privacy.md` lists what leaves the computer by kind, with what,
  when, to whom and how to stop it, and what stays readable without the
  password. It no longer says the list is every case: it is kept true, and a new
  way out adds a row.
- The website has a privacy policy (`site/privacy/`) and terms
  (`site/terms/`). They name the Jatayu project and no person, address or
  company, and say what the project runs itself: the website, the update check
  and the push relay.
- OpenRouter is asked for providers that say they do not collect data with each
  request that goes as JSON. Transcription goes as multipart, which does not
  carry that, and the privacy page says so.
- The relay writes no request logs, and `cloud-run.sh` keeps the host's request
  logs out of the project's stored logs. The words hold either way: Google Cloud
  may keep them for up to 30 days.
- The category a mail conversation is sorted into and the value of a tracked
  number are clear columns, and the documentation says so.
- Windows is alpha, and the phone apps are coming soon.

## Not done

- Speech through OpenRouter does not carry the preference. Their documentation
  names it for the JSON form of the request, not the multipart one sent now;
  changing over needs a try against a real account first.
- Settings → About has no links, so the privacy policy and the terms are on the
  website and in the README only.

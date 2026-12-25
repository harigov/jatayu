# Notifications that say something and open it

December 2026. Follows `phone-notifications.md` and `notices.md`.

A phone sometimes showed a notification that said only "Jatayu", and tapping it
opened the app on whatever was there before. Four causes, all fixed here:

1. **No address.** A notification posted by the phone app's own shell (a vault
   kept on the phone), by the page, or by the web app carried no address, and
   replaced the pushed one that had it. An iPhone that could not open a sealed
   push (locked since it was restarted) showed the relay's fixed words, and a tap
   on them read an address that was not there.
2. **An address that shows nothing.** `/` opens nothing. A tap on a chat that was
   already open left the old messages on screen, and one tapped while Settings
   was open went under it.
3. **An address too wide.** A reminder opened Tasks, not the task; a new event
   the calendar, not the event.
4. **A title that says nothing.** Jatayu's own messages and its questions were
   titled "Jatayu".

## The rule

Every notification says what it is, and a tap opens it. In order:

| The notification | A tap opens |
| --- | --- |
| asks something | the question, in Settings → Activity, ready to answer |
| says where it goes (`Notice::opens`) | that |
| belongs to a chat | the chat, read again, at its newest message |
| names a record by its key | the record: the task, the mail, the event, the note |
| anything else | itself in Settings → Activity, with its words |
| was posted with no notice behind it | Settings → Activity → Recent |

One table decides, `jatayu_core::notice::address_for_key`, with
`Notice::address` over it. The page has a twin (`addressForKey` in
`ui/src/lib/shell/open-address.ts`) for what it posts itself;
`crates/jatayu-core/tests/fixtures/notice_addresses.json` is the table both are
tested against, so a new key is added in three places and a test fails if one is
missed.

`/?app={section}&item={what}` names a record. A phone app too old to know `item`
opens the app, as before. The words an `item` can be are in the docs of
`address_for_key`.

## What each part does

- **The computer** (`notices/channels.rs`, `delivery.rs`, `push/calls.rs`,
  `agent/proactive/contact.rs`): every push's `url` is `Notice::address`, or a
  chat; never `/`. A helper's news opens the notification, not the chat it was
  asked for in, which does not have it.
- **The phone's shell** (`jatayu-app/src/notice/phone.rs`): a notification with no
  address gets its key's, else `RECENT`.
- **iPhone** (`Notifications.swift`): a tap with no address opens the sealed push
  again, now that the phone is unlocked, and uses its address; if it still
  cannot, `RECENT`.
- **Android** (`Notifications.kt`): a tap with no address opens `RECENT`.
- **The web app** (`web.ts`, `sw.js`): its own notifications carry an address too.
- **What the page is sent** (`Notification::opens`, filled in by `notices/sink.rs`):
  a page posts a notification of its own from the title, the body and the key,
  and the key of a job is the job, not the chat it was asked for in. So where a
  tap goes is said by the computer, and the page's table is for what it raises
  itself.
- **The page** (`open-address.ts`, `calls.svelte.ts`): reads the address, closes
  Settings when it goes elsewhere, opens the record, and reads a chat again even
  when it is the one open. If it cannot open it, it says so, and shows Recent.
  Mail is named by its message, however old by the time it is tapped, so
  `thread_of_message` says which conversation that is; an event outside the year
  ahead is looked for in its whole calendar.
- **Settings → Activity**: a row has **Open** when there is somewhere to go.

## Titles

`ask_title` heads a yes-or-no question by what yes does ("Delete this?"), on the
computer and the phone alike. A question in words is headed "Jatayu has a
question", or the routine's name. A message from Jatayu is "Message from Jatayu".
What it is about stays off a lock screen set to be careful, as before.

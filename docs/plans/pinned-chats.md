# Pinned chats, and the chat Jatayu writes in

Dec 25 2026. Asked for: a chat can be pinned for one subject, such as
"Fitness" or "Health", so that a continuous conversation on it stays apart
from the everyday chats. Each pin has an emoji, and the pins sit in a row of
icon buttons over the Assistant, the way Mail shows its categories. Jatayu
must never use a pinned chat for what it says unasked. A pin is for one
subject, and the notices and check-ins are not that subject.

## What was decided

- **A pin is a name, an emoji and a time.** `Pin` in `agent/records.rs` holds
  the emoji and when it was pinned. Pins come back in the order they were
  pinned, oldest first. A new chat can be pinned before anything is said in
  it. Rename, change the emoji, or unpin from its menu; deleting asks first.
- **Three kinds of chat.** A pinned chat; an everyday chat (a real chat, not
  pinned, and not one Jatayu writes in: `Conversation::is_regular`); and the
  chat Jatayu writes in. Everything asked from outside the Assistant's own
  page (the command bar, Help, a plan, "ask by voice", a call that belongs to
  no chat) goes to the newest everyday chat.
- **Jatayu writes to you in one chat a week, not one a day.** A chat a day
  left the list with two lines in each. One for good would be read back on
  every reply with last month's mornings in it. A week of them still fits in
  what the model is sent. The week's chat is titled
  "Jatayu · week of 21 Dec" (`thread_title` in `proactive/contact.rs`), it is
  marked `from_assistant`, and it has a button in the bar though it is not
  pinned. Pin it and it is yours; Jatayu begins another the next time it has
  something to say.
- **Nothing Jatayu says unasked goes into a pinned chat.** The write-back in
  `reach.rs` (`write_thread`) takes a job's results back into the chat the
  job was started in, even when that chat is pinned, because the person asked
  for them there. A "follow" job, which watches another service's agents,
  reports elsewhere and never writes to a pinned chat (`start_following` in
  `connections/helpers.rs`, `thread` in `notices/channels.rs`). With voice
  open in a pinned chat, an update from other work is said aloud and not
  written there.
- **Dated across days.** A message from an earlier day gets a divider on
  screen and a line for the model (`days_of` in `agent/replay.rs`), so a week
  of good mornings is not read as this morning's talk. The days are worked out
  over the messages the model is sent, not the whole chat, so a history cut in
  the middle of a day still says which. The nightly dream reads only what was
  said in its own window, however long the chat.
- **Yours the moment you pin it.** `Vault::assistant_thread` is the one place
  that says which chat is Jatayu's, for writing in it, reading the replies and
  the button. A chat deleted while its pin was being named is refused, not
  begun again empty under the same id.
- **Seen means drawn.** The dot on From Jatayu goes when `ChatThread` has drawn
  the chat (`agent.sawOwn`), not when it is merely the one open behind a list or
  a closed panel.

## Where it lives in the code

- Records: `Pin`, `Conversation::{pin, from_assistant, is_regular}` in
  `crates/jatayu-core/src/agent/records.rs`.
- Store: `ConversationQuery` with `regular_only` and `with_pinned`, in
  `crates/jatayu-core/src/store/agent.rs`.
- Vault: `Vault::pin_conversation` and `unpin_conversation` in
  `crates/jatayu-core/src/vault/agent.rs`. A chat Jatayu began becomes the
  person's when it is pinned.
- The week's chat: `week_of` and `AssistantBook::thread_on` in
  `crates/jatayu-core/src/agent/proactive.rs`; `ensure_thread` and
  `thread_title` in `crates/jatayu-service/src/agent/proactive/contact.rs`.
- Commands: `pin_conversation {id,title,emoji}`, `unpin_conversation {id}`, and
  `regular` on `list_conversations`.
- App: `agent.pinned`, `agent.own`, `agent.onRegular` and `agent.openRegular()`
  in `ui/src/lib/assistant/agent.svelte.ts`. Leaving the Assistant puts the
  side panel back on an everyday chat (`agent.leave`), once a reply still being
  written or said there is over.

## Left out, for now

- **Reordering pins.** They stay in the order they were pinned.
- **A full emoji picker.** The pin takes an emoji typed or pasted, up to
  `Pin::MAX_EMOJI_CHARS` characters, or one of a dozen suggestions: typing one
  on a Linux desktop is awkward.
- **A running summary for each pinned chat.** A pinned chat is read back as
  its recent messages, and by search and reading further back. A summary kept
  with each chat waits until reading further back proves too little.

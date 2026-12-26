# Deleting chats, one or many

Dec 26 2026. Asked for: "support for deleting a chat session as well as bulk
deleting chat sessions". A chat could be deleted already, but only from a
right-click in the list, which nobody finds, and never more than one at a time.

## What was decided

- **Where a chat is, it can be deleted.** The ⋯ over the open chat (a phone's top
  bar menu), its row's menu in the list, the side panel's list and a pin's menu.
- **Many are picked in the list.** "Select chats" is in the ⋯ of the list's first
  heading, in the list's own right-click menu, in a phone's top bar menu and in
  the command bar as "Delete chats…"; "Select" in a row's menu starts with that
  chat. The rows become checkboxes with a line over them: All, how many, Delete.
  Shift picks a run, Ctrl/Cmd A is All, `#` and Delete delete, Esc stops. This is
  the Feed's way of picking sources, and the two now share its parts (`SidePick`,
  `SidePickRow`).
- **All is every everyday chat, not the fifty listed.** The list holds the newest
  fifty; while chats are being picked it holds them all, so the count on the bar
  is what goes.
- **All leaves out what stands above the dates**: the pinned chats, and the one
  Jatayu writes in this week. Those are kept on purpose. They can be picked by
  hand, and the bar says so.
- **It goes at once, with an Undo.** Each chat waits in Recently deleted, so
  nothing is asked first (`consistency.md`: ask only for what cannot be undone).
  One Undo brings all of them back. A pinned chat is still asked about, as
  `pinned-chats.md` decided.
- **Not the chat a reply is being written in, nor the one being talked in.** Its
  row cannot be picked and its Delete is off until that is over. A window knows
  that only of its own chat, so the service refuses as well: a chat may be in use
  from the talk key, another window or a phone, and what was said next in it would
  have no chat to be written in. "All" goes on past one, and the toast says how
  many were left.
- **The chat on screen is replaced before it is deleted**, so nothing can be said
  into one that is going. The caret stays where it was: in the message box, `Z`
  would be a letter and not Undo. Undo opens the chat again, unless something has
  been begun in its place, or a phone is showing the list.

## Where it lives in the code

- `delete_conversations {ids}`, answering the ids that are gone, over
  `Vault::delete_conversations`: each chat is kept and deleted by itself, one
  that fails does not hold up the rest, and it is told to the other windows as
  one change, without the ids: it is not known until after which of them went.
  The app sends them one at a time to a server from before it.
  `Service::chat_in_use` is what both it and `delete_conversation` ask first.
- `agent.deleteThreads`, `startSelecting`, `checkAll` and the rest in
  `ui/src/lib/assistant/agent.svelte.ts`; the rules (`pickedByAll`,
  `rowsBetween`, `deleteQuestion`) in `agent.ts`; `DeleteChats.svelte` asks when
  there is something to ask.

## Left out

- **Deleting by age by itself** ("chats older than a year"). Nobody asked, and a
  chat is where a decision was made.
- **Deleting the record of a routine or a background job.** Those are cleaned up
  with the run they belong to.

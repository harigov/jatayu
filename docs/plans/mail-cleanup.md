# Clearing out mail: many senders at once, spam, blocks and Undo

What the owner asked for in December 2026, in three messages: select many
senders in Quick cleanup; find the ones at uncommon domains; one button for
the probable spam; a Block for somebody who does not honour an unsubscribe;
the Undo a sent message has, for ten seconds, on a delete or an archive;
filters for never read, never answered and whatever else helps; whether a
sender can be marked as spam; the same actions on one email by right-click
and on the noisy senders; and a noisy senders list that moves on when one is
dealt with.

## Decisions

- **Spam and block are one mechanism.** A block is a decision the Screener
  already kept, applied to arriving mail with the Screener on or off. Marking
  a sender as spam is the same decision with `spam: true`
  (`ScreenDecision::spam`): Spam instead of Trash, which also tells the mail
  provider. An account with no Spam folder uses Trash.
- **A conversation is not its sender.** In the mail list, "Mark as spam" moves
  the conversations picked and nothing else. Beside it, "Block" is the sender.
  In Quick cleanup and the noisy senders, where a row is a sender, both are.
  "Not spam" undoes both: back to the Inbox, and the sender unblocked, or
  allowed when it is their domain that is blocked.
- **A block spares what the person took part in**: conversations they replied
  to or starred, as "Remove all" does. A first fill of a new account does not
  apply blocks to mail from before them.
- **Undo is a held op, not a second move.** `archive`, `trash`, `mark_spam` and
  `block_senders` take `undoSeconds` (at most 30) and the outbox waits that
  long; `undo_moves` cancels the ones that have not run and names the ones that
  had, which the interface moves back. A long batch holds its first chunk
  longer, so all of it can still be taken back when the last has gone. Sending
  keeps its own delay, five seconds unless changed.
- **An Undo is exact.** A block is kept over whatever it was made over, one
  block deep, and `unblock_senders` with `undo` takes off only that one. Mail
  the Screener held keeps its hold until the move really runs, and its sender
  their place on the waiting list, so both are simply there again.
- **A held move takes what was there when it was asked for.** Messages stored
  after the op, told by the time in their id, stay where they arrived: a reply
  that comes in those ten seconds is not binned unread.
- **Likely spam is signs with weights** (`jatayu_core::mail::spam`), each a
  fact a row can say, four to be picked. No single sign is enough but writing
  on three days after being asked to stop. Anybody written to, in Contacts or
  allowed is never picked. Not a model: it has to be instant, free and
  explainable, and picking somebody wrongly costs more than missing one.
- **An unusual domain** is one whose ending is not on a list of common ones,
  nor one of the person's own, nor one where they write to two or more
  organisations.
- **History is counted once and shared** (`mail::senders`), across accounts,
  for ten minutes, in memory only. `inbox_senders` answers without it unless
  asked (`history: true`), so the dialog draws first.
- **"Select likely spam" narrows as it ticks**, so the next press never acts on
  something off screen. For the rest, a question is asked only when ticked rows
  are on other pages, or a block would reach somebody written to.
- **Noisy senders** count what is still listed in the Inbox this week. A row
  acted on goes at once in the interface (`mailHome.dealWith`) and by itself on
  the next read. The server names twelve and the card shows five, so the next
  is already there. "Leave off this list", marking read and moving to a category
  put a sender away until they write again (`noisy:{account}:{email}` among the
  dismissed suggestions).

## Where it is

| Part                                  | File                                           |
| ------------------------------------- | ---------------------------------------------- |
| Signs, weights, endings               | `jatayu-core/src/mail/spam.rs`                 |
| Blocks and "not spam"                 | `jatayu-core/src/mail/screener.rs`             |
| History                               | `jatayu-service/src/mail/senders.rs`           |
| `mark_spam`, `not_spam`, `undo_moves` | `jatayu-service/src/domains/mail.rs`           |
| `block_senders`, `unblock_senders`    | `jatayu-service/src/domains/mailscreener.rs`   |
| Filters, order, facts, the menu       | `ui/src/lib/senders.ts`                        |
| The offers of Undo, and the pill      | `ui/src/lib/undo.svelte.ts`, `MailUndo.svelte` |
| The dialog                            | `ui/src/components/MailCleanup.svelte`         |
| Blocked senders                       | `MailSortingPanel.svelte`, the Screener tab    |

## Left out

- Undo for marking read and for moving to a category: neither hides mail, and
  both are one press to put back.
- Sharing a block with the provider as a filter on its side: Gmail and
  Outlook each have their own API for it, and a block here already covers every
  account at once. A phone's own mail app will still show the mail until this
  one has moved it.

# Words as you speak, and conversations with names

Status: built, 23 December 2026. Two small things asked for together.

## Words as you speak

Asked for: dictated text should appear in the field while somebody is talking,
as it does with the iPhone's own keyboard, on the desktop and on phones. It all
came at once, after a pause.

### Hearing a sentence before it is over

The recognisers here (Qwen, Parakeet, Whisper) take audio whole. So the detector
keeps what has been said of the sentence under way (`Keeping` in
`speech/live.rs`), and the recogniser hears it from its beginning again and
again as it grows, on top of hearing it once at the end as before. Each answer
is a guess (`LiveEvent::Hearing`), and the sentence's own words replace it.

The real words come first, so a guess is made only when

- nothing else is being heard, and the sentence is still going;
- there is at least 0.8 s of it, and 0.4 s more than last time;
- as long has passed since the last guess as that one took, so guessing never
  has the recogniser more than half the time -- 1.5 s at most, since the first
  one also waits for the model to load;
- the last three did not each take over 1.5 s: a computer that slow gets none.

A recogniser reached over a connection is not asked for guesses
(`hears_early`). It would be sent, and charged for, the same audio many times.
With one of those the words come after each pause, as they did.

`DictationEvent::Heard` says everything so far, and in `pending` the end of it
that may still change. A client from before this ignores `pending` and shows the
words all the same. A guess never counts as something said for "pause to
finish", and is what the session ends with only when the real words never came.

### In the field

| Where                                     | How                                                            | At the end                                     |
| ----------------------------------------- | -------------------------------------------------------------- | ---------------------------------------------- |
| Phone keyboards                           | Marked text (`setMarkedText`), composing text on Android       | The written-up text takes its place, with Undo |
| GNOME on Wayland                          | The same, by our Shell extension                               | The written-up text takes its place            |
| macOS; X11 and Windows, hands-free        | Typed as keys, a word at a time                                | Stays as heard; not written up                 |
| X11, Windows, key held; KDE and others    | On the card                                                    | Written up and pasted, as before               |
| Jatayu's own boxes                        | They draw the session's words, so they only had to come sooner | As before                                      |

**Marked text** is how every input method shows a word half typed: underlined,
in the field, not yet part of the text. All of it can still be replaced, so the
write-up works as it did.

On GNOME only code inside the Shell can do that, and ours already runs there.
It gained `app.jatayu.Typing` (`Compose`, `Commit`, `Cancel`). GNOME keeps
programs from writing in each other's windows on purpose, so a caller must send
the token in the extension's config, which only this person's own programs can
read; and nothing is written on the lock screen, in a password field, or with a
control character in it. Where it cannot (an X11 application, no field, a
write-up of several lines) the text is pasted at the end as before. An updated
extension is loaded at the next login.

**Typed as keys**, a word cannot safely be taken back: the cursor may have moved.
So a word is typed once two guesses in a row agree on it and on the one after it
(`Words` in `voicetyping/live.rs`), and when the sentence's own words come, what
follows the typed ones is typed. That is why there is no write-up there. A
dictation so short that nothing was typed on the way is written up as usual. On
X11 and Windows, not while the key is held: its Ctrl and Alt would make shortcuts
of the letters.

On macOS it types while the key is held too, since 31 December 2026
(`TYPES_PAST_HELD_KEYS`). What `enigo` posts there comes from an event source
apart from the keyboard's and says that no modifier is down, so a held ⌃⌥ makes no
shortcut of it. The modifiers are not let go of first, as they are elsewhere: that
could tell the shortcut the person had let go, and end the dictation. Written on
Linux and not yet tried on a Mac.

Settings → Keyboard & voice → Voice typing → **Type while you speak** turns it
off on this computer.

On a phone Dictate no longer shows a preview to accept: the words are in the
field, and Undo takes them out. Ask and Rewrite still do. If a key is pressed or
the cursor moves, the words stay as they are and the dictation stops.

### Not done

- KDE and other Wayland desktops. Pasting each word through the portal would
  work hands-free, but takes over the clipboard while somebody talks.
- Guesses from a cloud recogniser. Some have a streaming API; that would be the
  way, not sending the audio again and again.

## Conversations with names

A conversation was called by the start of its first question. Now the small model
names it when the first answer is in (`agent/title.rs`, the quick ask
`assistant.title`, with a switch in Settings → AI features).

- Named while it still has the name it began with, in its first three questions.
  A name somebody gave it is never written over, and nothing had to be stored to
  know that.
- Sent: what the person said, without any page or selection that came with it,
  and never the reply: one made from the journal, or the email on screen, quotes
  it.
- Any failure leaves the name it has.
- **Rename** is on the title in the Assistant app, in a conversation's right-click
  menu, in the side panel's list and in a phone's top bar menu
  (`rename_conversation`). It does not move the conversation up the list.

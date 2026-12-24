# Show notes in the player, faster transcripts, and shortcuts you press

Built 23 December 2026.

The owner's asks: the player does not show an episode's description; a
transcript takes minutes to appear; a shortcut in Settings has to be typed
rather than pressed. (A fourth, a podcast that will not resume after a few
minutes' pause, was left until the phone build with the native player has been
tried: see [native-player.md](native-player.md).)

## Notes in the player

A third tab, Topics, Notes, Up Next. The notes come from the story already in
the vault. `ui/src/lib/player/show-notes.ts` reads the words, links and times out of
their HTML and `PlayerNotes.svelte` draws those itself, so none of the feed's
markup reaches the page. The story pane's sandboxed frame could not be used: a
time in the notes has to tell the player to go there, and that frame may not
run anything. A time past the end of the episode stays plain text.

## Transcripts

Three things made the wait, and each has its own answer.

- **Nothing was shown until the end.** `transcript_so_far` answers what has
  been heard, in order, and the Transcript tab draws it as it grows. It is held
  in memory only; the file is still written once, whole.
- **It began at the beginning.** An episode somebody is more than two minutes
  into is begun 45 seconds before where they are, at a turn, and its beginning
  is heard in a second pass. The episode being played goes to the front of the
  queue.
- **One piece at a time.** `Transcriber::at_once` says how many pieces a
  recogniser is worth asking for together: 4 for OpenAI and Gemini, 12 for Qwen
  on this computer, 1 for everything else. They are asked for together and kept
  in order (`speech::recording::listen`).

### Qwen, several clips at once

`speech::qwen` hears a recording's clips in one llama.cpp context, a lane each,
writing one token for all of them at a time. That context is separate from the
one a person's words are heard in, exists only while there are such clips, and
is not made when it would leave other programs less than `LEAVE_FREE`: then a
smaller one is tried, then clips one after another as before. Somebody
dictating, talking or in a meeting is answered as soon as the token being
written is done.

Measured on an RTX 3070 with the 0.6B model, on five minutes of an audiobook in
28 clips, the better of two runs. At most eight are heard together, in a context
of 4096 positions, however many are asked for:

| Clips asked for at once | Took | Times real time |
|---|---|---|
| one after another, as before | 6.3 s | 45 |
| 2 | 3.9 s | 72 |
| 4 | 3.6 s | 78 |
| 8 | 3.6 s | 78 |
| 12 | 3.6 s | 79 |
| 16 | 3.8 s | 74 |

At least 27 of the 28 clips had the same words as when heard alone. Hearing up to
sixteen together, in a context of 8192, was tried too, on a busier computer: it
also levelled off from four, and takes twice the memory. What holds it there was
not found. Somebody dictating meanwhile waited 0.4 s at most for a clip of their
own. To measure again: `tests/qwen_asr_real.rs`.

Parakeet, Whisper and Nemotron are not batched: sherpa-onnx hears one clip per
call here. They gain from the first two changes only.

A server for several people keeps its recognisers in worker processes and asks
for one piece at a time, as before.

## Shortcuts

- The page hears the keys (`ui/src/lib/shell/shortcut-press.ts`) and names each as the
  system claims it: a letter by the keyboard's layout on Windows and Linux, and by
  where the key is on a Mac.
- It cannot hear a key Jatayu has already claimed, since the system gives that
  to the shell. While a shortcut is being recorded the shell does not act on
  those and says which was pressed instead (`hotkey::record`, `PRESSED_EVENT`).
  Recording ends by itself after a minute.
- Fn on its own is not told to a web page, so on a Mac the shell listens for it
  in Jatayu's own window.
- On GNOME under Wayland the recorded keys are asked for through the portal, and
  GNOME asks the person to confirm. Other Wayland desktops change them in their
  own settings.
- The command palette's key can now be changed on Windows, macOS and X11 too. It
  is kept in `palette.json` beside the other keys' files.
- On a Mac the palette's key was shown as Cmd+Shift+Space and claimed as
  Ctrl+Shift+Space. Settings now shows the one that is claimed.

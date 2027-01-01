# Answering sooner: hearing the end, and speaking at once

December 2026. The owner's report: recognition is good, but Jatayu does not
notice well when somebody has stopped or is talking; an answer is on screen for
seconds before it is heard; and the few words meant to fill a wait came as late
as the answer. How other voice agents deal with each was read up on first
(LiveKit, Pipecat, OpenAI, Deepgram, Kyutai and others). [voice.md](voice.md)
has the session as a whole, and its numbers in brackets are used here.

## Where the time went

| Stage                      | Was                                                                                                         | Is                                                                                          |
| -------------------------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| Deciding they have stopped | The turn ended at the first pause that sounded finished, 0.2 s in, and cut people in two; or waited 1.2 s     | The words are taken at 0.2 s; the turn begins at 0.6 s, with all of them if they went on        |
| A cough over a reply       | Held the reply until the turn was over and its (no) words were back, 0.8 s and often far more                | Let go of at the first pause                                                                |
| Tools                      | One at a time                                                                                               | Lookups of one step together, up to six                                                     |
| A phrase for the wait      | Made when wanted, by the voice the answer needs too, and in front of it                                      | Every one made while listening. One that is not ready is not said                            |
| The first sentence         | Waited for whole from the model, then made whole by the voice                                                | From its first comma, and heard while it is being made                                      |
| The way to another device  | Whole sentences of 88 kB a second, held back by Nagle's algorithm                                           | Pieces, as Opus at 6 kB a second where the device can, with `TCP_NODELAY`                      |

## The end of a turn

`speech/detect.rs`. A judged detector says `Paused` at 0.2 s of quiet, with
everything said so far and whether it sounds finished, and `Ended` at
`SETTLED_SECONDS` (0.6 s) if it did and 1.2 s if it did not. The recogniser
starts at the pause (`speech/live.rs`), so its time is spent inside the wait
and not after it. If they go on, those words are thrown away and the whole is
heard again at the next pause: nobody is answered on half a sentence.

0.6 s is where the owner's own recordings stopped being cut in two. Less was
quicker and wrong; answering early on a guess and taking it back is a later
step, below.

At a pause the session is told what has been said (`on_words_so_far`). While a
reply is being held up for it, something with nothing in it -- a filler, our
own voice coming back, "mm-hmm" -- ends the utterance there (`let_go`), with no
words, and the reply goes on. Never a stop word, and never while it is only
listening: then an "um" is how a question begins. Our own words count only where
they sound finished, since somebody may begin with them and go on, and never
while a question waits for the yes or no they hold.

A recogniser on this computer cannot be stopped once it has begun and hears one
thing at a time, so it is not asked at a pause while it is still on an earlier
one; and one that has been slow three times running is asked only at a pause
that sounds like the end.

## Tools side by side

`agent/lanes.rs`. rig can run a step's calls at once, but the gate was written
for one at a time: a question is put and answered before the next call is
judged, and a change is seen by what comes after it. So a call that only reads
and has nothing to ask about shares a lane with others like it, and everything
else has the lane alone, in the order the model wrote them. Which of the
service's own tools may share is marked on each (`ServiceTool::alongside`);
those of the catalogue are the ones whose effect is `Read`. The prompt asks for
independent lookups in one step, because a model that asks one at a time gains
nothing.

Judging a lookup before the one beside it has answered is safe: both were
written before either answered, so nothing the first brought back can be in the
second.

`look_up_item` has the lane alone although it only reads: MusicBrainz and
OpenStreetMap take one question a second, and a shelf of records is looked up in
one step. Pages that need the unseen browser wait for each other there, two at a
time (`browser/reader.rs`), for as long as a step's worth of them can take.

## Phrases that are ready

`voice/rehearse.rs`, `voice/phrases.rs`. A voice on this computer makes every
phrase there is, one at a time and only while the session is listening, and
keeps them for as long as the app runs, by what makes a clip its own (voice,
speaker, speed, language). A phrase being made is let go of the moment anything
is really to be said. A provider's voice, which is paid for, makes the next one
for each kind of work.

A phrase is only said if it can be said now. "One moment." stands in for any
work; with neither, there is the working sound.

## Heard as it is made

`Synthesiser::synthesise_in_pieces` hands a clip over in pieces.
Zonos3-mini does it: 67 ms, 133 ms, 267 ms and then half a second at a time.
The pauses and the pace, which were worked out on a whole clip, are now worked
out along it (`speech/tempo.rs`, `synth/pace.rs`), to the same samples. The
others make a clip whole, as before. A voice in the separate process that a
server for several people uses does too.

Only while it makes sound faster than it is heard, by a fifth (`KEEPS_AHEAD`,
the middle of its last five clips). A large voice on a processor, or a computer
busy with something else, would otherwise stop in the middle of sentences to
wait for itself: timed on a busy computer, 2.6 s of one answer. Then clips are
made whole, as before, and the waits are between them.

`VoiceOutput::Play` has `more`: the pieces of one utterance, the last without
it. `Played` is for the last. A transport starts an utterance with 0.2 s of it
in hand, goes silent where a piece is late, and then wants twice as much, up to
a second (`audio/playback.rs` and `voice-worklet.js`, the same rules).

A clip that is streamed may be as long as any clip, and does not wait for a
second sentence to be said with it: a longer one starts no later. The first
words of a reply, and the first after a tool, are cut at a comma, semicolon or
colon once there are 24 characters and the sentence has not ended
(`SentenceSplitter::open_early`).

## The way to another device

`jatayu-server/src/pieces.rs`. A client says what it can take in its `open`
(`audio: ["pieces", "opus"]`). One that says nothing gets whole clips as
before, and a server that does not know the field sends them, so neither end
has to be new. What is new in a frame is in two bits of its sample rate, never
set for a client that did not ask.

| Client                    | Gets                          | A second of speech |
| ------------------------- | ----------------------------- | ------------------ |
| Another computer           | Opus, 48 kbit/s                | 6 kB               |
| A phone's app, a browser   | 16-bit samples at 24 kHz       | 48 kB              |
| Anything older             | Whole clips at the voice's rate | 88 kB (Zonos3-mini) |

The phone builds have no libopus. Browsers have a decoder (WebCodecs), but not
all of them; it is left for later.

## The first second of a dictation

A second report: after starting a dictation on a Mac, about the
first second of it was lost. The Mac was a client of another computer, which
turned out to matter little. Somebody who presses a key to dictate is talking
when the microphone opens, and two things needed a moment of quiet first:

- **The noise suppression** of every microphone (`audio/echo.rs`) takes what it
  hears first for the room, and turned speech down by 7 to 10 dB (the median of
  18 clips, 18 dB at worst) from 0.4 s to 1 s in. After a second of a faint,
  even hiss (`speech::pcm::quiet_room`) fed to it first and thrown away, it is
  under 1 dB. Zeros do not do it: it learns nothing from them. The price is a
  noisy room's own noise, let through for up to a second or two.
- **Silero** (`speech/detect.rs`) is a recurrent network and begins with nothing
  in it. Half a second of the same hiss goes in first, and is counted nowhere.

Checked through a dictation session with Cohere Nano, on "Good morning. Your
first meeting is with Maria at ten" in four synthetic voices, loud and quiet,
each beginning at its first sample: six of the eight lost or garbled the opening
before, and none does now. The owner's own recordings at their usual level came
out whole both ways, so it takes some voices, or some rooms, to lose it. One
turned down to a quarter still loses its first word.

What else could lose the beginning, and is changed too:

- Writing by voice in Jatayu's own windows opened the session first, on the
  server if that is where the vault is, and the microphone after it. Now both at
  once, and what is heard meanwhile is the first the session gets (`Ear` in
  `dictation/mod.rs`), as voice typing already did.
- With **Remove other voices** on, the sample of the person's voice was fetched
  before the microphone opened: over the network, for a client. Now it follows,
  and the models' thread waits up to 5 s for it with everything heard kept.
- The stronger noise filter was loaded by the thread that empties the
  microphone's buffer. Its own thread does it now.
- The card said "Listening" as soon as the device was open. A Bluetooth headset
  gives nothing for a second or so after that, so the card waits for the first
  sound (`EngineEvent::Hearing`), or 2.5 s.

What is said before the device is open cannot be kept, short of leaving the
microphone on. The log now says how long that is: "voice typing: listening,
counted from the key" has the microphone, the first sound and the session, in
milliseconds.

## Seeing where the time goes

One line in the log for each spoken turn, "a spoken turn, in milliseconds"
(`voice/session/stages.rs`): the quiet it took to be sure, the words, the
phrase, the model's first word, the tools, the first sound, and how much of a
reply was held up. It has times and counts, and nothing that was said.

## Measured

`tests/voice_timing_real.rs`: a spoken question through the real detector, the
real recogniser (Cohere Nano) and the real voice (Zonos3-mini), and a stand-in
for the model that takes a second to its first word and 25 ms for each after.
Counted from the last word of the question. No connection to cross.

| | Before | After |
| --- | --- | --- |
| The question understood | 0.5 to 1.0 s | 0.7 to 1.0 s |
| First sound, where a phrase was said | 1.0 to 1.5 s | 0.9 to 1.7 s |
| The answer on screen | 1.6 to 2.0 s | 1.7 to 1.9 s |
| The answer heard | 3.7 to 4.3 s, once 6.7 s | 2.5 s three times, 3.0 s, 4.0 s |
| The answer heard, after one tool | 4.6 s, twice | 3.6 s, once |

Read these with care:

- The voice was on the **processor** both times. The graphics card had no room
  beside the app that was running. On a card it is quicker, before and after.
- There are few runs, on a computer that was building other things. One more
  round after the change took 15.6 s, while somebody else's build had every
  core: nothing that runs a voice on the processor does well then.
- The first sound is no sooner here. What was fixed is a phrase made behind the
  answer, or in front of it, and this has hardly any of either; and the first
  question after opening comes before the phrases are all made.
- The turn itself begins later than it could, on purpose: it waits for 0.6 s of
  quiet so as not to cut anybody in two.

Not measured: a graphics card, another computer over a real connection, a
phone, a Bluetooth headset.

## Not done

- **Asking the model at the first pause**, before the turn is known to be over,
  and throwing the answer away if they go on. About 0.4 s sooner, for some
  answers paid for and never used.
- **A lighter first call to the model.** Its first word is now most of the
  wait.
- **Opus for the phones and the browser.**

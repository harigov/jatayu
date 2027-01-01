# Models in a library, run by the app or by a server of their own

> **Built, 31 December 2026.** Reviewed twice by Fable and Gemini Neon against the
> code before it was; what they changed is at the end. How it works now is in
> [design.md](../design.md), under *Other programs, and a model server*.

## What was asked

- Use the models Jatayu runs on this computer from other tools, without loading
  them twice.
- Jatayu can still run them itself, or be pointed at a model server and use that.
- One copy of the code; adding a model stays easy; Jatayu does not grow.
- A model name we do not have gets the default, not an error.
- As easy to run as Jatayu's own server.

## The design

```text
  In Jatayu (default)                        On a model server

  Jatayu ---- jatayu-models                  Jatayu ---- HTTP ---+
                   |                                             |
  other tools -- the API (a switch)          other tools - HTTP -+-- the API
                                                                     |
                                                                 jatayu-models
```

1. **`jatayu-models`, a library.** Every model that runs on this computer: the
   recognisers, voices, decision models and picture models, the small audio parts
   they need, the catalogue and downloads, and what decides which is in memory and
   on the graphics card. It knows nothing of the vault, a command or a feature; the
   models folder is passed in.
2. **`jatayu-model-server`, the API.** A library with a listener and a small
   program round it. The app mounts the listener in its own process, as it does for
   sharing and MCP, so Jatayu and other tools use the same loaded model and there is
   no second program to start, update or uninstall. The program is for Docker and
   for a computer without Jatayu.
3. **The API is OpenAI's**: `/v1/models`, `/v1/audio/transcriptions`,
   `/v1/audio/speech`, `/v1/decisions`, `/v1/images/generations`. Status, downloads
   and loading are under `/v1/jatayu/`. Each request stands alone.
4. **Where models run** is decided in one file, `jatayu_models::place`: here, in a
   household server's worker, or on a model server. Callers ask for "the
   recogniser" or "the voice" and do not know. The small audio parts (speech and
   turn detection, telling speakers apart, the wake word, the microphone filters)
   always run where Jatayu is.

## Jatayu on a model server

- Settings → Models → *Where models run*, kept for one computer: *In Jatayu*, or
  *On a model server* with an address and a key. `jatayu serve` takes the same from
  `JATAYU_MODEL_SERVER` and `JATAYU_MODEL_SERVER_KEY`.
- It uses a client of its own, not the one for OpenAI: that one drops what makes our
  models good. In one extra field, `jatayu`, go the words to expect, how the
  audio is to be heard, the sentence with its acting cues and respellings, and who is
  waiting; back come word times and how sure it was. Words as you speak, Parakeet's
  second hearing and Qwen's batches work as they do here.
- Jatayu is exact: it names its model and is told when it is missing, never given
  another. It asks for a model to be loaded before it is needed, and its time limits
  count work, not loading.
- If the server does not answer, Jatayu says so. It never quietly loads its own copy.
  Choosing the server lets go of what is loaded here.
- Choosing it is the person's yes to sending it there, mail to be sorted included: the
  card says so beside the choice, and no account is asked again.

## When a tool asks for a model we do not have

- There is a default for each kind: recogniser, voice, decision model, picture
  model. In the app it is the one Jatayu uses; in Docker, the first one named.
- A name that is unknown, missing or not downloaded gets the default. So does a
  speaker's name (`alloy`). The `x-jatayu-model` header says what was used.
- There is an error only when nothing of that kind is downloaded, or the default
  cannot do what was asked.

## What a tool can send and get

| | |
|---|---|
| Audio in | mp3, m4a, mp4, webm, ogg, flac, wav, up to 200 MB. Long audio is cut at pauses by our own speech detector |
| Words out | `json`, `text`, `verbose_json` (with segments), `srt`, `vtt`; with `stream`, each piece as it is heard |
| Speech out | `wav`, `opus`, `pcm`. `mp3`, `aac` and `flac` get a WAV, and its type says so: we have no encoder for them, and players read a WAV whatever it is called |
| Pictures out | base64, or a `data:` address for a tool that wants a link |
| Ignored, not refused | `temperature`, `instructions`, `stream_format` and the rest |

## Keeping it safe

- Every route but `/health` needs the key, on this computer too. A web page is
  refused by its `Origin`, and there are no CORS headers.
- The key is made at the first start and kept in a file only its owner can read,
  outside the vault. It is never logged; `docker compose exec models
  jatayu-model-server key` prints it. *New key* stops the old one.
- It answers this computer only, unless Docker's compose file or
  `JATAYU_MODELS_LISTEN` says otherwise. Plain http on a home network sends the key
  and the audio unencrypted, and Settings says so.
- The log has models, sizes and times, never words, audio, prompts or names of files.
- Requests have a size limit, and past a number waiting a tool is told to try again
  (429). One that disconnects is dropped at the next piece, and a picture is stopped.

## Who goes first

- A person waiting goes before background work, on every recogniser and the decision
  models, not only those on llama.cpp. Long audio is heard piece by piece, so live
  speech waits for one piece at most.
- Decision models and pictures make room on the graphics card as speech does:
  a model nobody has used for two minutes gives up its place.
- Downloads and deletes take a lock on that model's folder, which holds between
  programs. In the app, no other program may download or delete a model: that is
  Settings' business.

## Models in the cloud

Stay in Jatayu, in `jatayu-service-engines`, where the chat clients are. What they need
is the vault's keys and what each person has used, and there is nothing large to
share by loading it once. In the server, any tool with a key could spend money. What
both libraries use (`Transcriber`, `Synthesiser`, the tags a voice acts on, a WAV)
is beneath them, in `jatayu-service-base`.

## Running it

**With Jatayu:** a switch in Settings → Models, *Let other programs use them*.
It shows the address and a key to copy, and works while Jatayu is locked.

**On its own:** Docker, `crates/jatayu-model-server/deploy`.

```sh
docker compose up -d
docker compose exec models jatayu-model-server key
```

- It works with nothing set: it downloads a small recogniser and voice that run on
  any processor. `JATAYU_MODELS` names others, and the first of each kind is its
  default. `JATAYU_MODELS=medium` and `large` stand for the pairings Settings offers.
- Models and the key are on a volume. A graphics card is the same commented lines as
  in the household `compose.yaml`. `/health` answers while models download, and a
  request that comes too early is told how far along it is. A download that fails is
  tried again.
- linux/amd64 only. On a Mac, a container cannot reach the graphics card: use the
  switch, or `jatayu model-server`, which the app answers to without a window.

## Adding a model

| The new model | What it takes |
|---|---|
| Another size or version in a family we run | its name in core, one catalogue row |
| A new family (its own prompt, languages or runtime) | the same, and one adapter file in `jatayu-models` |

Nothing changes in the API, the client or the features. Tests go over the catalogue
and fail for a model the API does not list or the client cannot name.

## Order

| Step | What |
|---|---|
| 1 | Cut the engines' ties to mail and the vault; what both libraries share goes beneath them |
| 2 | Move the engines to `jatayu-models`, and the cloud clients to `jatayu-service-engines` |
| 3 | One file decides where a model runs; who goes first; room on the card; the folder lock |
| 4 | The API, the program, Docker |
| 5 | The client, the two settings, and `jatayu serve`'s |
| 6 | Measure: voice mode's first words within 50 ms of *In Jatayu*; live speech answered while an hour of audio is transcribed; the card frees for a second large model |

Measured on 31 December with the container held to 6 cores, TinyASR and Phonon: it was
ready 20 seconds after the first start, and used 430 MB. A five-second clip took 0.41 s
by itself and 0.44 s while 291 seconds of audio were heard (0.60 s at worst). OpenAI's
Python client worked unchanged, with `whisper-1`, `tts-1` and `alloy`.

Side by side in one run on a busy desktop, best of six: asking a server on the same
computer added 4 ms to a sentence said by Phonon and 28 ms to a clip heard by Cohere
Transcribe Nano. A second large model making room on the card was not measured: the
card was in use.

## Left out

- **A chat model.** Jatayu runs none; tools can call Ollama directly.
- **Settings reading names and speakers from the catalogue.** The interface keeps its
  tables, and tests hold them to the library's. Both reviewers would do it apart.
- **A voice heard while it is still speaking.** Zonos3-mini hands its sound over in
  pieces ([voice-latency](voice-latency.md)), which came after this was built. Through
  a model server it is heard a clip at a time, like the rest.
- **Household servers** keep their worker processes unless pointed at a model server.
- A phone using a model server. https of the server's own. An mp3 encoder.

## What the reviews changed

First: the single large trait went, and the claim that today's worker pool could be
pointed at a server. One API over HTTP, and owners for the folder and the card, came in.

Second:

- Both: a client of our own, since the OpenAI one drops cues, respellings and expected
  words; the server cuts long audio itself; where the key is kept; size limits, a
  bounded queue, stopping when a tool goes; what an mp3 request gets; `build.rs` moves
  with llama.cpp; the lock is one a model, as Jatayu keeps small parts in the same
  folder; plain http on a home network is allowed, which the draft denied.
- Both listed what a second program on the same computer would need: a login item,
  a way to stop it for updates, cleaning up after an uninstall. The app serving from
  its own process needs none of it, so that replaced it.
- Fable: words as you speak and how sure it was must survive the server; loading ahead
  of use. Neon: cue and language details; a decision model that never makes room.
- Not taken: leaving pictures out. They were asked for, and stopping a picture and
  making room for it answer the objection. Passing over a default by language was
  dropped as both asked.

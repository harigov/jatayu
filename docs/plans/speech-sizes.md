# Small, Medium and Large: speech on this computer

> **Built, December 2026.** The code is `jatayu_service::speech::{on_llama, cohere,
synth::on_llama}`, `jatayu_service::local`, `vendor/llama-cpp-sys-2`,
> `ui/src/lib/models/speech-size.ts` and `SpeechSize.svelte`. The tags a voice
> acts on are in [voice.md](voice.md), "One set of tags".

## What was asked

- A small set that runs on a processor, and medium and large sets for a
  graphics card or a Mac.
- Telugu, if possible.
- Voices that laugh and show feeling.
- One set of tags for that, however each model is asked.

Everything runs on the computer. Nothing new leaves the device; downloads come
from huggingface.co and are pinned by SHA-256.

## The sizes

**Speech and voice together**, at the top of the Speech tab, sets a recogniser
and a voice in one press, and **Download** fetches what is still missing (the
speech kit too). Either can be changed afterwards. A voice that already belongs
to the size is kept, as are the language and the speed.

| Size   | Hears                  | Speaks           | Needs                                  |
| ------ | ---------------------- | ---------------- | -------------------------------------- |
| Small  | TinyASR                | Phonon           | Any processor, under 0.5 GB of memory  |
| Medium | Cohere Transcribe Nano | Chatterbox Turbo | Best on a graphics card with 3 GB free |
| Large  | Cohere Transcribe      | Chatterbox Turbo | Best on a graphics card with 5 GB free |

- **Small: TinyASR and Phonon.** Both are light and quick on a processor.
  TinyASR comes as packs of a few languages, about 40 MB each, 73 languages in
  all, Telugu among them. It writes Chinese, Norwegian, Serbian, Uzbek and
  Kurdish in either of two ways, so the language menu lists both.
- **Medium: Cohere Transcribe Nano**, about 470 MB, close to the largest
  recognisers for a fraction of their size, with **Chatterbox Turbo**, about
  1 GB: English, one speaker, laughs and sighs.
- **Large: Cohere Transcribe**, about 1.2 GB and more accurate, with the same
  voice for now. `SIZES` names Maya2 first for Large, so it takes over once the
  catalogue lists it.

**In another language** a size picks what has it (`sizesFor`): the first
recogniser and the first voice in its lists that know the language Settings has,
or else the first of each. French is Cohere with Zonos3-mini. Telugu, which
Cohere does not hear, is TinyASR with Zonos3-mini, and Large is not offered,
since it would be the same again. A voice with speakers of several languages
starts at one of the language's own.

**Zonos3-mini** (Zyphra, Apache-2.0) was added at the end, when Hari asked about
it: upstream llama.cpp runs it as it is, and its files are public. 43 languages,
27 speakers recorded in ten of them, 2 GB. It only reads: Zyphra steers emotion
in its own program, not through llama.cpp. It reads figures itself, in every
language, so it is not given them in words.

Figures become words (`speech/numbers.rs`) for the voices that read them badly,
and only in English, which is all it has words for.

The large Cohere is a 4-bit conversion by someone else (`strangelab`) of the
same Apache-2.0 weights: llama.cpp's own stops at 8 bits for the audio half,
where nearly all the size is.

Cohere is told the language when one of its fourteen is set, and otherwise left
to find it. It takes no words to expect and gives no word times. Qwen takes
words; TinyASR is boosted with them. Parakeet, Whisper, Qwen3-ASR and Kokoro
stay to be picked by hand.

## Voices built and not offered

- **Caramel-2**: English, a woman and a man, with a tone for a whole line;
  8-bit. `convert/caramel_2.py` writes its files from the published ones.
- **Maya2 Native**: English and ten Indian languages, Telugu and Hindi among
  them, ten speakers; 8-bit, 2.8 GB. It laughs, which Zonos3-mini cannot.

Both are written and tested, and neither is in the catalogue, because their
converted files have no public home yet. The help pages do not mention them.

## Left out

- **Ming**: it would not run on Macs.
- **VoxCPM2**: larger than Caramel-2, which is made from it.
- **4-bit Caramel-2**: it made too many errors.
- **Zonos3-Small**: it laughs and listens too, and its smallest file is 36 GB.

## How the pieces fit

- **Recognisers.** `speech/on_llama.rs` cuts, places and hears, the same for
  all. What differs is a `Family` (prompt, how the answer is read, the token
  budget, words to expect, whether clips can share a context), in `qwen.rs` and
  `cohere.rs`. Cohere holds one clip to a context, so it hears them one at a
  time.
- **Voices.** `speech/synth/on_llama.rs` does the same for voices with a
  `Style`: the model's spelling of Jatayu's tags (`script::Dialect`), what it is
  handed, whether a tone covers a whole line, the language, and how speakers
  are named. A tag a model lacks is dropped, and prose cannot spell a model's
  own tags.
- **Placing.** `local::llama::place` puts a model on the card when its files fit
  with 512 MB to spare and a short trial there leaves that much too, and
  otherwise on the processor. It answers `Placed`, the model and the card's
  name.
- **Making room.** When a model does not fit, `local::resident::let_go` drops
  those on the card that nobody has used for two minutes, well before the 15
  idle minutes of the sweep. A model in use, or on the processor, stays.
  Deleting a model lets go of it first (`speech::local::release`), or Windows
  would refuse.
- **Not crashing.** ggml's Vulkan backend throws C++ exceptions when a card
  fills in the middle of the work, and one reaching Rust ends the app.
  `local/guard.cpp` catches them, `jatayu_llama_decode` for reading and
  `jatayu_mtmd_say` for speaking among its calls. The clip is then done on the
  processor.

## llama.cpp, our own copy

The published bindings carry an older llama.cpp, which knows neither Cohere nor
most of these voices. `vendor/llama-cpp-sys-2` is the same bindings round tag
`b13808`, patched three ways:

1. `0001-voxcpm2-caramel-2.patch`: Caramel-2, on upstream's VoxCPM2.
2. `0002-maya2.patch`: Maya2 Native.
3. `0003-vulkan-without-the-sdk.patch`: Vulkan with nothing installed.

`refresh.sh` rebuilds `llama.cpp/` from an upstream checkout and applies them.

## Vulkan without the SDK, and Windows

Windows now uses the graphics card as Linux does, through Vulkan. Apple silicon
uses Metal, and Intel Macs the processor. A build needs no Vulkan SDK, headers
or `glslc`: llama.cpp's CMake downloads the headers and the shader compiler
(Shaderc), pinned by SHA-256. The driver's library is opened when first needed
instead of linked, so the app starts on a computer with no Vulkan.

Shaders are compiled the first time a model runs on a card. That can take up to
half a minute, and the driver keeps them after. A voice does it with its trial
as it loads.

## Measured

On an RTX 3070 with 3.1 GB of its 8 GB free, and a Core i7-12700F, both busy
with other work. Both Coheres heard these two voices back word for word, but for
one "to" that Chatterbox Turbo left out.

| Pair                                 | On the card | Speaks, times real time |
| ------------------------------------ | ----------- | ----------------------- |
| Chatterbox Turbo and Transcribe Nano | 2.4 GB      | 4 to 8                  |
| Zonos3-mini and Transcribe Nano      | 3.1 GB      | 2 to 4                  |

- With no graphics driver Zonos3-mini speaks at 0.3 to 1.1 times real time, and
  what it says is the same.
- Cohere Transcribe did not fit beside Chatterbox Turbo in 3.1 GB, so it heard
  on the processor. The 5 GB asked for Large is worked out from its files.
- TinyASR hears at 12 to 39 times real time on the processor.
- Zonos3-mini's two Telugu speakers were heard back word for word by TinyASR.
- Caramel-2 speaks at 4 to 5 times real time on the card. Maya2 did not fit
  there and speaks at 0.4 on the processor.
- Qwen3-ASR 0.6B still hears many clips at once as it hears each alone (14 of
  14 the same), at about 109 times real time.
- The newer llama.cpp gives d3-nano the same top answer on all 86 messages of
  the December set, no probability moving by more than 0.01.
- Cohere Nano makes words up for a clip of nothing but zeros, though not for the
  faintest noise, so such a clip is not given to it.

## Not done

- A public home for Caramel-2's and Maya2's converted files.
- Nothing has been tried on a Mac or a Windows computer.
- Kokoro and Phonon stay on the processor.

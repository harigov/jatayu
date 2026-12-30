# tinyasr, as Jatayu vendors it

A speech recognizer with no dependencies: a Zipformer transducer with 4-bit
weights, Silero VAD, and `lid`, which tells which language is spoken. One
recognizer file covers one group of languages, is 30 to 40 MB to download and
takes about 120 MB of memory, on the processor alone.

Jatayu uses it through `speech::tiny` in `jatayu-service`: `Models::load_file`,
`Transcription` for a finished stretch of audio, and `lid::Model::detect`. The
model files are not part of this crate; `local::files::tiny` lists them.

Upstream: https://github.com/dkaraush/tinyasr. Models:
https://huggingface.co/TelegramMessenger/TinyASR. Both Apache-2.0 (LICENSE).

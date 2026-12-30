# Changelog

## 0.1.161, patched for Jatayu

Vendored from crates.io's `llama-cpp-sys-2` 0.1.161 (see the workspace
`Cargo.toml`, `[patch.crates-io]`), whose llama.cpp is of October 2026. This
one is llama.cpp's tag `b13808` (`llama.cpp/COMMIT`), for the Cohere
recognisers and the voices it has learned since, and is patched to run two more
voices, to build with Vulkan where there is no Vulkan SDK, and to go on when a
graphics card is full.

`refresh.sh` makes `llama.cpp/` again from a checkout of upstream: it copies
what the build reads, without the backends Jatayu does not build, and applies
`patches/` in order. Never edit `llama.cpp/` by hand: change the patch, or add
one, and run it.

- **`0001-voxcpm2-caramel-2.patch`**: Caramel-2, a voice made from VoxCPM2,
  which upstream runs. Its start token, pauses written as tokens (`<p:500>`),
  guidance that rises over the steps, and voices kept as what both language
  models remember after hearing one. `convert/caramel_2.py` writes its files
  from the published ones.
- **`0002-maya2.patch`**: Maya2 Native, English and ten Indian languages.
  Adapted from https://github.com/HV3002/ROCmFPX at
  `ded52d24dd68ab27e44e47f4848558fdd4609283` (MIT, the ggml authors), which
  adds it to an older llama.cpp. Its files are HV3002's own conversion, with
  the language model made 8-bit by upstream's `llama-quantize`.
- **`0003-vulkan-without-the-sdk.patch`**: the Vulkan headers are downloaded
  by the build, pinned by SHA-256, as the shader compiler already is; and the
  Vulkan loader is opened when a program first asks what graphics cards there
  are, instead of being linked. So a build needs nothing installed, and the app
  starts on a computer without Vulkan and uses its processor. The build's steps
  run in order on Windows, where the shader compiler was otherwise installed
  before it was configured, on some runs.
- **`0004-mtmd-no-room.patch`**: the half of a model that hears or speaks
  answers that it could not be loaded when a graphics card has no room for it.
  It aborted the whole program.

In the crate itself, `build.rs` no longer looks for a Vulkan SDK, its headers or
a loader to link, for the reason above, and links the picture library (`wuffs`)
newer llama.cpp reads images with, without which nothing links on Windows.
`Cargo.toml` is cut to what is used.

Goes when the published bindings carry a llama.cpp that has all of this. The
first two and the last would be worth offering upstream.

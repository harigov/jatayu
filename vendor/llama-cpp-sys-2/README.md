# llama-cpp-sys-2, as Jatayu builds it

Raw bindings to [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT), from
the crate of the same name in
[llama-cpp-rs](https://github.com/utilityai/llama-cpp-rs) (MIT OR Apache-2.0),
round a newer llama.cpp. [`CHANGELOG.md`](CHANGELOG.md) says what differs and
why.

    git clone https://github.com/ggml-org/llama.cpp /tmp/llama.cpp
    vendor/llama-cpp-sys-2/refresh.sh /tmp/llama.cpp <commit or tag>

# syntax=docker/dockerfile:1.7
#
# Jatayu's model server: the recognisers, voices, decision models and picture models
# that Jatayu runs, over OpenAI's API, and nothing else of Jatayu. Built from the root of
# the repository. linux/amd64 only (sherpa-onnx's pinned archive is x64). The base
# images, and why they are these, are the household server's: see /Dockerfile.

# Keep this tag in step with rust-toolchain.toml.
FROM rust:1.99-trixie AS build
RUN apt-get update \
 && apt-get install -y --no-install-recommends cmake pkg-config libclang-dev \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p jatayu-model-server --features speech,decisions \
 && install -D target/release/jatayu-model-server /out/jatayu-model-server

FROM debian:trixie-slim
# libvulkan1 and Mesa's drivers are for an AMD or Intel card passed in with /dev/dri;
# NVIDIA's container toolkit brings its own. libgomp1 is for the picture engine.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates libvulkan1 mesa-vulkan-drivers \
      libgomp1 \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /out/jatayu-model-server /usr/local/bin/jatayu-model-server
RUN useradd --uid 10001 --user-group --create-home --shell /usr/sbin/nologin jatayu \
 && install -d -o jatayu -g jatayu -m 700 /data
USER jatayu
# The models and the key are on the volume, so that an update fetches nothing again and
# the key stays the same.
ENV XDG_DATA_HOME=/data XDG_CONFIG_HOME=/data/config
# Everything inside the container; what can reach it is decided where its port is
# published.
ENV JATAYU_MODELS_LISTEN=0.0.0.0:7396
VOLUME /data
EXPOSE 7396
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD ["jatayu-model-server", "health"]
ENTRYPOINT ["jatayu-model-server"]

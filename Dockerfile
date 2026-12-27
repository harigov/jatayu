# syntax=docker/dockerfile:1.7
#
# A household Jatayu server: `jatayu serve --multi-user`, with the browser
# page that sets it up and administers it, and everything the server runs
# beside itself: Chromium for the assistant's browser and for printing PDFs,
# fonts, the local models' Vulkan engine, Node and uv for connections that
# start a program, and pg_dump. linux/amd64 only (sherpa-onnx's pinned
# archive is x64).
#
# Chromium keeps its sandbox here, as everywhere: run the container with
# docker/chromium-seccomp.json (compose.yaml does), or the browser and PDFs
# say they are unavailable and everything else works.
#
# Debian trixie rather than bookworm: the picture engine the server downloads
# is built on Ubuntu 24.04 and needs its newer C library.

# 1. The page: the same ui/ build the apps use; ui/dist holds index.html and
# admin.html. Its Node is also the one the server ships (step 3).
FROM node:26-trixie-slim AS ui
WORKDIR /src/ui
COPY ui/package.json ui/package-lock.json ./
RUN npm ci
COPY ui/ ./
RUN npm run build

# 2. The server binary, with the local decision models and recognisers
# (`decisions`: llama.cpp with its Vulkan backend, hence the Vulkan headers,
# SPIRV-Headers and glslc). Keep this tag in step with rust-toolchain.toml.
FROM rust:1.99-trixie AS build
RUN apt-get update \
 && apt-get install -y --no-install-recommends cmake pkg-config libdbus-1-dev libclang-dev \
      libvulkan-dev glslc spirv-headers \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
# The cache mounts keep the registry and compiled dependencies between builds;
# the binary is copied out because the target directory is not part of the image.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p jatayu-cli --bin jatayu --features decisions \
 && install -D target/release/jatayu /out/jatayu

# uv, for connections that start a Python program with `uvx`.
FROM ghcr.io/astral-sh/uv:0.13 AS uv

# 3. What runs.
FROM debian:trixie-slim
# - pg_dump must be at least as new as the database it dumps, and Debian's
#   own client is older than current Postgres, so the client comes from PGDG.
# - chromium is the assistant's browser and what prints PDFs and drawings;
#   the fonts are what those pages, SVG drawings and documents are set in
#   (Carlito stands in for Calibri in slides).
# - libvulkan1 and Mesa's drivers let the local models use an AMD or Intel
#   card passed in with /dev/dri; with none, they run on the processor.
#   NVIDIA's container toolkit brings its own driver.
# - libgomp1 is for the picture engine the server downloads.
# - curl is for the health check. sherpa-onnx is linked statically.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl gnupg libdbus-1-3 \
      chromium fonts-dejavu-core fonts-liberation2 fonts-crosextra-carlito \
      libvulkan1 mesa-vulkan-drivers libgomp1 \
 && install -d /usr/share/postgresql-common/pgdg \
 && curl -fsSL -o /usr/share/postgresql-common/pgdg/apt.postgresql.org.asc https://www.postgresql.org/media/keys/ACCC4CF8.asc \
 && echo "deb [signed-by=/usr/share/postgresql-common/pgdg/apt.postgresql.org.asc] https://apt.postgresql.org/pub/repos/apt trixie-pgdg main" > /etc/apt/sources.list.d/pgdg.list \
 && apt-get update \
 && apt-get install -y --no-install-recommends postgresql-client-17 \
 && apt-get purge -y gnupg && apt-get autoremove -y \
 && rm -rf /var/lib/apt/lists/*

# Node and npx, for connections that start a program with `npx` (the
# ready-made Chrome DevTools one does); uv and uvx, for Python ones.
COPY --from=ui /usr/local/bin/node /usr/local/bin/node
COPY --from=ui /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/npm
COPY --from=uv /uv /uvx /usr/local/bin/
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
 && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx

COPY --from=build /out/jatayu /usr/local/bin/jatayu
COPY --from=ui /src/ui/dist /usr/share/jatayu/ui

# A home of its own: Chromium, fontconfig and npm write their caches there.
RUN useradd --uid 10001 --user-group --create-home --shell /usr/sbin/nologin jatayu \
 && install -d -o jatayu -g jatayu -m 700 /srv/jatayu \
 # Scratch for decrypted copies. compose.yaml mounts memory here; this is for
 # a plain `docker run`, where the server warns that it is on disk.
 && install -d -o jatayu -g jatayu -m 700 /run/jatayu
USER jatayu

# Docker mounts secrets at /run/secrets; a secret named `jatayu-system-key`
# opens the system vault at boot.
ENV CREDENTIALS_DIRECTORY=/run/secrets
# So `docker compose exec jatayu jatayu admin ...` finds the same server.
ENV JATAYU_ROOT=/srv/jatayu JATAYU_RUNTIME=/run/jatayu
# What the server downloads -- models, voices, the picture engine, the Python
# uvx fetches -- goes on the volume, so an update does not fetch gigabytes
# again.
ENV XDG_DATA_HOME=/srv/jatayu/machine
VOLUME /srv/jatayu
EXPOSE 7397

# The server's own certificate is self-signed, hence -k. With --no-tls it
# answers plain http, so that is tried second.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsSk https://127.0.0.1:7397/v1/hello >/dev/null 2>&1 \
      || curl -fsS http://127.0.0.1:7397/v1/hello >/dev/null || exit 1

# --root and --runtime are global flags; `serve` listens on 0.0.0.0:7397 by
# default. Add --no-tls behind a reverse proxy that holds a real certificate.
ENTRYPOINT ["jatayu", "--root", "/srv/jatayu", "--runtime", "/run/jatayu", "serve", "--multi-user"]

# syntax=docker/dockerfile:1.7
#
# A household Jatayu server: `jatayu serve --multi-user`, with the browser
# page that sets it up and administers it. linux/amd64 only (sherpa-onnx's
# pinned archive is x64). Local models (`--features decisions`, which needs
# Vulkan) are left out of this image; see docs/plans/self-hosting-container.md.

# 1. The page: the same ui/ build the apps use; ui/dist holds index.html and
# admin.html.
FROM node:24-bookworm-slim AS ui
WORKDIR /src/ui
COPY ui/package.json ui/package-lock.json ./
RUN npm ci
COPY ui/ ./
RUN npm run build

# 2. The server binary. Keep this tag in step with rust-toolchain.toml.
FROM rust:1.99-bookworm AS build
RUN apt-get update \
 && apt-get install -y --no-install-recommends cmake pkg-config libdbus-1-dev libclang-dev \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
# The cache mounts keep the registry and compiled dependencies between builds;
# the binary is copied out because the target directory is not part of the image.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p jatayu-cli --bin jatayu \
 && install -D target/release/jatayu /out/jatayu

# 3. What runs.
FROM debian:bookworm-slim
# pg_dump must be at least as new as the database it dumps, and Debian's own
# client is older than current Postgres, so the client comes from PGDG.
# curl is for the health check only. sherpa-onnx is linked statically, so no
# other shared libraries ship beside the binary.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl gnupg libdbus-1-3 \
 && install -d /usr/share/postgresql-common/pgdg \
 && curl -fsSL -o /usr/share/postgresql-common/pgdg/apt.postgresql.org.asc https://www.postgresql.org/media/keys/ACCC4CF8.asc \
 && echo "deb [signed-by=/usr/share/postgresql-common/pgdg/apt.postgresql.org.asc] https://apt.postgresql.org/pub/repos/apt bookworm-pgdg main" > /etc/apt/sources.list.d/pgdg.list \
 && apt-get update \
 && apt-get install -y --no-install-recommends postgresql-client-17 \
 && apt-get purge -y gnupg && apt-get autoremove -y \
 && rm -rf /var/lib/apt/lists/*

COPY --from=build /out/jatayu /usr/local/bin/jatayu
COPY --from=ui /src/ui/dist /usr/share/jatayu/ui

RUN useradd --uid 10001 --user-group --no-create-home --shell /usr/sbin/nologin jatayu \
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
VOLUME /srv/jatayu
EXPOSE 7397

# The server's own certificate is self-signed, hence -k.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsSk https://127.0.0.1:7397/v1/hello >/dev/null || exit 1

# --root and --runtime are global flags; `serve` listens on 0.0.0.0:7397 by
# default. Add --no-tls behind a reverse proxy that holds a real certificate.
ENTRYPOINT ["jatayu", "--root", "/srv/jatayu", "--runtime", "/run/jatayu", "serve", "--multi-user"]

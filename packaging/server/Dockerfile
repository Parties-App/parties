# The Parties server as a container image.
#
#   docker build -f packaging/server/Dockerfile -t parties-server .
#
# from the root of the repository. What to give the container is in
# docs/self-hosting.md.
#
# Needs BuildKit, the default builder of Docker since version 23: the cache
# mounts, and the ignore list beside this file.

ARG RUST_VERSION=1.97.1
FROM rust:${RUST_VERSION}-bookworm AS build

# CMake builds Opus. partiesctl has it from the client engine it is built on,
# and does not use it.
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY . .

# Where crash reports go once the operator turns them on. Without it the server
# is built like any other from source, and sends none.
ARG PARTIES_SENTRY_DSN=

# What the runtime image gets is laid out in /out. The licences of what is
# compiled into the two programs and the plugins are in THIRD-PARTY-NOTICES.txt.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    set -eu; \
    PARTIES_SENTRY_DSN="$PARTIES_SENTRY_DSN" CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
    RUSTFLAGS='-C link-arg=-Wl,--build-id=sha1' \
        cargo build --release --locked -p parties-serverd -p partiesctl; \
    mkdir -p /out/usr/bin /out/data; \
    cp target/release/parties-server target/release/partiesctl /out/usr/bin/; \
    sh packaging/server/linux/debug-files.sh /symbols /out/usr/bin/parties-server; \
    objcopy --strip-debug /out/usr/bin/partiesctl; \
    documents=/out/usr/share/doc; \
    cargo run --locked -p parties-release -- licences server --out /tmp/licences; \
    mkdir -p "$documents/parties-server"; \
    cp LICENSE /tmp/licences/THIRD-PARTY-NOTICES.txt "$documents/parties-server/"

# The plugins that come with the server, each built for WebAssembly. Behind the
# stage above, and not beside it: both write into the same caches.
FROM build AS plugin-build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    --mount=type=cache,target=/src/plugins/target \
    set -eu; \
    rustup target add wasm32-wasip2 wasm32-unknown-unknown; \
    mkdir /plugins; \
    cargo run --locked -p parties-pack -- build plugins/poker /plugins/app.parties.poker.pplug

# A release has built them already, once for all of its packages, and puts the
# folder with them in the place of this stage:
#   docker buildx build --build-context plugins=<folder> ...
# The stage above is then not built at all.
FROM scratch AS plugins
COPY --from=plugin-build /plugins/ /

# They are laid out here, whoever built them: some versions of BuildKit give the
# mode of `COPY --chmod` to the folders it makes as well, and nobody but root gets
# into a folder with 644. Each by its name, so that a missing one stops the build.
FROM build AS plugin-files
COPY --from=plugins /app.parties.poker.pplug /handed/
RUN install -D -m 644 /handed/app.parties.poker.pplug \
    /out-plugins/usr/share/parties-server/plugins/app.parties.poker.pplug

# What was taken out of the server, for whoever reads the crash reports. Only
# `--target symbols` makes this one.
FROM scratch AS symbols
COPY --from=build /symbols/ /

# glibc, the C runtime and CA certificates; no shell and no package manager.
FROM gcr.io/distroless/cc-debian12:nonroot

COPY --from=build /out/usr/ /usr/
COPY --from=plugin-files /out-plugins/usr/ /usr/
# The volume gets the owner and the mode of this directory when it is new.
COPY --from=build --chown=nonroot:nonroot --chmod=700 /out/data /data

ENV PARTIES_DATA_DIR=/data \
    PARTIES_METRICS_LISTEN=127.0.0.1:9187

USER nonroot
WORKDIR /data
VOLUME /data
EXPOSE 7800/udp

HEALTHCHECK --interval=30s --timeout=10s --start-period=60s --retries=3 \
    CMD ["/usr/bin/parties-server", "healthcheck"]

# SIGTERM is a clean stop.
ENTRYPOINT ["/usr/bin/parties-server"]

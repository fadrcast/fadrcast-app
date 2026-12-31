# SPDX-License-Identifier: AGPL-3.0-only
# docker build -t fadrcast .
# For another architecture, without emulation: docker buildx build --platform linux/arm64 -t fadrcast .

FROM --platform=$BUILDPLATFORM node:24-trixie-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web .
RUN npm run build

FROM --platform=$BUILDPLATFORM rust:1.99-trixie AS server
ARG TARGETARCH
WORKDIR /src
COPY . .
COPY --from=web /src/web/build web/build
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target,id=fadrcast-$TARGETARCH <<'SH'
set -eu
case "$TARGETARCH" in
  amd64) triple=x86_64 ;;
  arm64) triple=aarch64 ;;
  *) echo "no build for $TARGETARCH" >&2; exit 1 ;;
esac
target=$triple-unknown-linux-gnu
if [ "$(uname -m)" != "$triple" ]; then
  apt-get update
  apt-get install -y --no-install-recommends "gcc-$(echo $triple | tr _ -)-linux-gnu" "libc6-dev-$TARGETARCH-cross"
  export "CARGO_TARGET_$(echo "$target" | tr a-z- A-Z_)_LINKER=$triple-linux-gnu-gcc"
fi
rustup target add "$target"
cargo build --release --locked --target "$target" -p fadrcast-api
install -D "target/$target/release/fadrcast" /out/usr/lib/fadrcast/fadrcast
install -D docker/fadrcast /out/usr/local/bin/fadrcast
install -D -m 644 LICENSE /out/usr/share/doc/fadrcast/LICENSE
mkdir -p /out/data/icecast /out/data/media
SH

# Liquidsoap comes with every codec it needs, on Debian. Nothing runs here: no emulation for another architecture.
FROM savonet/liquidsoap:v2.4.7
COPY --from=server /out/usr /usr
# For `fadrcast updater`, in a container of its own: see crates/updater.
COPY --from=docker/compose-bin:v5.8.1 /docker-compose /usr/local/bin/docker-compose
COPY --from=server --chown=1000:1000 /out/data /data
ENV APP_ENV=production \
    APP_BASE_PATH=/data \
    DATA_PATH=/data \
    MEDIA_PATH=/data/media \
    LIQUIDSOAP_COMMAND=liquidsoap \
    MALLOC_ARENA_MAX=2 \
    HOME=/data
USER 1000:1000
WORKDIR /data
VOLUME /data
EXPOSE 8080
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s --start-interval=2s CMD ["fadrcast", "healthcheck"]
ENTRYPOINT ["fadrcast"]
CMD ["serve"]

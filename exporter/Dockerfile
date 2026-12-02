# Compiles on the build machine's own architecture for each target (no emulation).
FROM --platform=$BUILDPLATFORM rust:1.100-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS build
ARG TARGETARCH
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) target=x86_64-unknown-linux-gnu; gcc=gcc-x86-64-linux-gnu; prefix=x86_64-linux-gnu ;; \
      arm64) target=aarch64-unknown-linux-gnu; gcc=gcc-aarch64-linux-gnu; prefix=aarch64-linux-gnu ;; \
      *) echo "Unsupported: $TARGETARCH"; exit 1 ;; \
    esac; \
    if [ "$(uname -m)" != "${target%%-*}" ]; then \
      apt-get update && apt-get install -y --no-install-recommends "$gcc" "libc6-dev-$TARGETARCH-cross" \
        && rm -rf /var/lib/apt/lists/*; \
      env=$(echo "$target" | tr a-z- A-Z_); \
      export "CARGO_TARGET_${env}_LINKER=$prefix-gcc" "CC_$(echo "$target" | tr - _)=$prefix-gcc"; \
    fi; \
    rustup target add "$target"; \
    cargo build --release --locked --target "$target"; \
    cp "target/$target/release/bitcoin-parquet" /bitcoin-parquet

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
COPY --from=build /bitcoin-parquet /usr/local/bin/
USER 1000:1000
WORKDIR /data
ENTRYPOINT ["bitcoin-parquet"]

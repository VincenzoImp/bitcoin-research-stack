# Bitcoin Core's official release binaries, used only when enough of the
# builders listed in bitcoin-core/guix.sigs signed their checksums.
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS verify
ARG VERSION=32.1
ARG GUIX_SIGS=3edb056457ae6ae698caa2e85c8c3ad636372471
ARG MIN_SIGNATURES=5
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl gnupg \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /verify
RUN set -eu; \
    case "$TARGETARCH" in amd64) arch=x86_64 ;; arm64) arch=aarch64 ;; *) echo "Unsupported: $TARGETARCH"; exit 1 ;; esac; \
    file="bitcoin-$VERSION-$arch-linux-gnu.tar.gz"; \
    base="https://bitcoincore.org/bin/bitcoin-core-$VERSION"; \
    curl -fsSL --remote-name-all "$base/SHA256SUMS" "$base/SHA256SUMS.asc" "$base/$file"; \
    curl -fsSL "https://github.com/bitcoin-core/guix.sigs/archive/$GUIX_SIGS.tar.gz" \
      | tar -xz --strip-components=1 --wildcards '*/builder-keys/*'; \
    gpg --batch --quiet --import builder-keys/*.gpg 2>/dev/null; \
    # GOODSIG: a good signature from a key that is neither expired nor revoked.
    signers=$(gpg --batch --status-fd 1 --verify SHA256SUMS.asc SHA256SUMS 2>/dev/null \
      | awk '$2 == "GOODSIG" {print $3}' | sort -u | wc -l); \
    echo "$signers builders signed the checksums"; \
    test "$signers" -ge "$MIN_SIGNATURES"; \
    grep " $file\$" SHA256SUMS | sha256sum -c -; \
    tar -xzf "$file"; \
    install -D -t /out "bitcoin-$VERSION/bin/bitcoind" "bitcoin-$VERSION/bin/bitcoin-cli"

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
COPY --from=verify /out/ /usr/local/bin/
COPY node-start /usr/local/bin/node-start
RUN useradd --system --uid 1000 --home-dir /data bitcoin && install -d -o bitcoin -g bitcoin /data
USER bitcoin
VOLUME /data
ENTRYPOINT ["node-start"]

# Tor from Debian's package, pinned: a new Debian release of it fails the build,
# which is the signal to bump the version here and the image tag in compose.yaml.
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
RUN apt-get update && apt-get install -y --no-install-recommends tor=0.4.9.15-0+deb13u1 \
    && rm -rf /var/lib/apt/lists/* \
    && usermod -u 1001 debian-tor && groupmod -g 1001 debian-tor \
    && install -d -o 1001 -g 1001 -m 700 /var/lib/tor
COPY tor-start /usr/local/bin/tor-start
USER 1001:1001
ENTRYPOINT ["tor-start"]

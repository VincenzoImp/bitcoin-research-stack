# More tools on the same node

Three open-source tools that read your node, tested against this stack. Each runs next to it from `compose.override.yaml`, which `./workbench` includes, so `./workbench up` starts it too. `./workbench up` gives each one a login limited to the calls it needs, with its password in `.env`.

They are built from a fixed commit of their own repository, on the first `./workbench up`: building takes from a few minutes to half an hour.

## Bitview

[Bitview](https://github.com/bitcoinresearchkit/mono), from the Bitcoin Research Kit: thousands of on-chain metrics, with charts and an API. It reads the block files directly, so it mounts the node's data read-only, wherever `storage` keeps it.

Mainnet: about 290 GB of disk, and 16 GB of memory for a first sync of a few hours. Building it takes about 5 GB of memory. Mining templates are on mainnet only.

```yaml
services:
  bitview:
    build:
      context: https://github.com/bitcoinresearchkit/mono.git#480f52ed0bcb0d09f776c02865a1fbad6b5c4c9d
      dockerfile_inline: |
        FROM rust:1.100-slim-bookworm AS build
        RUN apt-get update && apt-get install -y --no-install-recommends pkg-config
        WORKDIR /src
        COPY . .
        # Thin LTO: the same program, built with a third of the memory.
        RUN CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
            cargo build --release --locked -p bitviewd
        FROM debian:bookworm-slim
        RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
            && rm -rf /var/lib/apt/lists/*
        COPY --from=build /src/target/release/bitviewd /usr/local/bin/
        RUN useradd -m -u 1000 bitview && mkdir /home/bitview/.bitview && chown bitview /home/bitview/.bitview
        USER bitview
        ENTRYPOINT ["bitviewd", "--serverbind", "0.0.0.0"]
    command: [--bitcoindir, /bitcoin, --bitviewdir, /home/bitview/.bitview,
              --rpcconnect, bitcoin, --rpcport, "8332", --rpccookiefile, /etc/bitview-rpc]
    configs: [{source: bitview-rpc, target: /etc/bitview-rpc}]
    volumes: [bitcoin:/bitcoin:ro, bitview:/home/bitview/.bitview]
    ports: ["${BIND:-127.0.0.1}:3110:3110"]
    networks: [node]
    stop_grace_period: 30m
    restart: unless-stopped
    depends_on: {bitcoin: {condition: service_healthy}}

configs:
  bitview-rpc: {content: "bitview:${BITVIEW_RPC_PASSWORD}"}

volumes:
  bitview:
```

On a test network, add `--blocksdir, /bitcoin/signet/blocks` (or `testnet4`, `regtest`) to `command`. Open `http://localhost:3110` once its first sync is over.

## fork-observer

[fork-observer](https://github.com/0xB10C/fork-observer) draws the chain tips your node knows, with stale blocks and forks. Light: a few hundred MB of memory and disk.

```yaml
services:
  fork-observer:
    build:
      context: https://github.com/0xB10C/fork-observer.git#47d6f10de95358fc408b7c42a30b53ce32b77d75
      dockerfile_inline: |
        FROM rust:1.100-alpine AS build
        RUN apk add --no-cache musl-dev
        WORKDIR /src
        COPY . .
        RUN cargo build --release --locked
        FROM alpine:3.22
        COPY --from=build /src/target/release/fork-observer /usr/local/bin/
        COPY --from=build /src/www /app/www
        RUN mkdir /data && chown 1000:1000 /data
        WORKDIR /app
        USER 1000:1000
        CMD ["fork-observer"]
    environment: {CONFIG_FILE: /etc/fork-observer.toml}
    configs: [{source: fork-observer, target: /etc/fork-observer.toml}]
    volumes: [fork-observer:/data]
    ports: ["${BIND:-127.0.0.1}:2323:2323"]
    networks: [node]
    restart: unless-stopped
    depends_on: {bitcoin: {condition: service_healthy}}

configs:
  fork-observer:
    content: |
      database_path = "/data/fork-observer.sqlite"
      www_path = "/app/www"
      query_interval = 15
      address = "0.0.0.0:2323"
      rss_base_url = "http://localhost:2323/"
      footer_html = ""
      [[networks]]
      id = 1
      name = "My node"
      description = "Chain tips seen by my node"
      min_fork_height = 0
      max_interesting_heights = 100
          [networks.pool_identification]
          enable = false
          [[networks.nodes]]
          id = 0
          name = "bitcoin"
          description = "Bitcoin Workbench"
          rpc_host = "bitcoin"
          rpc_port = 8332
          rpc_user = "forkobserver"
          rpc_password = "${FORKOBSERVER_RPC_PASSWORD}"

volumes:
  fork-observer:
```

Open `http://localhost:2323`.

## miningpool-observer

[miningpool-observer](https://github.com/0xB10C/miningpool-observer) compares each block a pool mines with the template your node would have built: missing transactions, extra ones, sanctioned addresses. Mainnet only. A Postgres database grows by a few GB a year. It downloads the mining pool list and a list of sanctioned addresses from GitHub.

```yaml
services:
  miningpool-db:
    image: postgres:17.7-alpine@sha256:bb377b7239d2774ac8cc76f481596ce96c5a6b5e9d141f6d0a0ee371a6e7c0f2
    environment: {POSTGRES_USER: mpo, POSTGRES_PASSWORD: mpo, POSTGRES_DB: mpo}
    volumes: [miningpool-db:/var/lib/postgresql/data]
    networks: [node]
    healthcheck: {test: [CMD, pg_isready, -U, mpo], interval: 5s}
    restart: unless-stopped
  miningpool-daemon:
    build:
      context: https://github.com/0xB10C/miningpool-observer.git#56c211944278d14ef41ab7ce2dd8aebb0c77bae2
      dockerfile_inline: |
        FROM rust:1.100-slim-trixie AS build
        RUN apt-get update && apt-get install -y --no-install-recommends libpq-dev pkg-config libssl-dev
        WORKDIR /src
        COPY . .
        RUN cargo build --release --locked --bin miningpool-observer-daemon --bin miningpool-observer-web
        FROM debian:trixie-slim
        RUN apt-get update && apt-get install -y --no-install-recommends libpq5 ca-certificates \
            && rm -rf /var/lib/apt/lists/*
        COPY --from=build /src/target/release/miningpool-observer-daemon /src/target/release/miningpool-observer-web /usr/local/bin/
        COPY --from=build /src/www /app/www
        WORKDIR /app
        USER 1000:1000
    image: miningpool-observer:56c2119
    command: [miningpool-observer-daemon]
    environment: {CONFIG_FILE: /etc/daemon.toml}
    configs: [{source: miningpool-daemon, target: /etc/daemon.toml}]
    networks: [node]
    restart: unless-stopped
    depends_on:
      bitcoin: {condition: service_healthy}
      miningpool-db: {condition: service_healthy}
  miningpool-web:
    image: miningpool-observer:56c2119
    command: [miningpool-observer-web]
    environment: {CONFIG_FILE: /etc/web.toml}
    configs: [{source: miningpool-web, target: /etc/web.toml}]
    ports: ["${BIND:-127.0.0.1}:8081:8080"]
    networks: [node]
    restart: unless-stopped
    depends_on: [miningpool-daemon]

configs:
  miningpool-daemon:
    content: |
      database_url = "postgres://mpo:mpo@miningpool-db/mpo"
      rpc_host = "bitcoin"
      rpc_port = 8332
      rpc_user = "miningpoolobserver"
      rpc_password = "${MININGPOOLOBSERVER_RPC_PASSWORD}"
      log_level = "info"
      retag_transactions = false
      [prometheus]
          enable = false
          address = "127.0.0.1:23842"
  miningpool-web:
    content: |
      database_url = "postgres://mpo:mpo@miningpool-db/mpo"
      address = "0.0.0.0:8080"
      log_level = "info"
      www_dir_path = "/app/www"
      [site]
          base_url = "http://localhost:8081"
          title = "Mining pools seen by my node"
          footer = ""

volumes:
  miningpool-db:
```

Open `http://localhost:8081`. The database publishes no port, so its password never leaves the machine.

## Tested

On signet, Bitview and fork-observer; miningpool-observer on regtest, since it can't ask a signet node for templates. In each case the node logged no refused call.

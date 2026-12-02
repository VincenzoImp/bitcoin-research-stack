# Bitcoin Workbench

[![CI](https://github.com/VincenzoImp/bitcoin-workbench/actions/workflows/ci.yml/badge.svg)](https://github.com/VincenzoImp/bitcoin-workbench/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

**Your own Bitcoin node as a research lab: a private explorer, the whole blockchain as SQL tables, and a record of every mempool event.**

```sh
git clone https://github.com/VincenzoImp/bitcoin-workbench.git
cd bitcoin-workbench
./workbench init      # a few questions, each with a default
./workbench up
./workbench status
```

It needs Linux with [Docker Engine](https://docs.docker.com/engine/install/) and the Compose plugin, Python 3.9 or later, and an SSD. Everything stays on your machine.

## Choices

`./workbench init` asks five questions. Each is also a flag, such as `./workbench init --use research`, and `./workbench set use full` changes one later.

| Choice | Values | Default |
|---|---|---|
| `network` | `mainnet`, `signet`, `testnet4`, `regtest` | `mainnet` |
| `use` | `personal`: node and explorer. `research`: also data, mempool-events, notebook. `full`: also monitoring. | `personal` |
| `privacy` | `standard`, or `tor`: the node talks to other nodes only over Tor | `standard` |
| `access` | `local`: this machine only. `lan`: every network of this machine. `onion`: anywhere, through Tor onion addresses. Or one of its addresses, such as its Tailscale address. | `local` |
| `storage` | `docker`, or a folder such as `/mnt/bitcoin` for the chain, indexes and data. Fixed once data is in it. | `docker` |

`./workbench up explorer data` runs a custom set of modules instead.

## Modules

The node always runs.

| Module | What you get |
|---|---|
| *(node)* | Bitcoin Core 32.1: full archive with transaction index |
| `explorer` | [mempool](https://github.com/mempool/mempool) explorer, and [Fulcrum](https://github.com/cculianu/Fulcrum) for your wallets |
| `data` | Every block, transaction, input and output as [Parquet](https://parquet.apache.org) tables |
| `mempool-events` | Every transaction entering or leaving the mempool, with the time seen and its fee |
| `notebook` | JupyterLab with DuckDB and example notebooks |
| `monitoring` | Prometheus and a Grafana dashboard of the node |

## Resources

Measured on signet (333,000 blocks, 26 GB) with every module running, on 8 cores and 12 GB. Mainnet disk sizes are estimates, scaled from those measurements and from published chain sizes.

| Part | Memory at rest | CPU at rest | Disk on mainnet | First run |
|---|---|---|---|---|
| node | 2.2 GB + cache | under 1% | ~1 TB, +80 GB a year | sync: all cores; days on an SSD, weeks on a hard disk |
| explorer: Fulcrum | 2.3 GB | under 1% | 250–400 GB | index: up to 5 cores and 4 GB; 1.5 hours on signet, days on mainnet |
| explorer: mempool | 0.4 GB | ~1% | 5–20 GB | — |
| data | 0.4 GB | none | ~400 GB, about half the block files | export: ~2 cores, 0.5 GB; 5.5 minutes on signet |
| mempool-events | under 0.1 GB | none | a few GB a month | — |
| notebook | 0.1 GB, up to 4 GB in queries | none | — | — |
| monitoring | 0.5 GB | ~2% | ~10 GB a year | — |
| **all modules** | **~6 GB** | **~6% of one core** | **~1.7–1.9 TB** | |

| Machine | Fits |
|---|---|
| 4 cores, 8 GB, 2 TB | `use personal` |
| 4 cores or more, 16 GB, 4 TB | `use research` or `full` |

`./workbench up` gives the node's cache the memory the modules leave, and warns when memory or disk run short. Indexing is the heavy part; at rest the machine is almost idle.

To try it first, choose `signet`: a test network of about 30 GB, synced in about half an hour on a laptop.

## Use

### Explorer and wallets

The explorer is on port 8080: `./workbench status` prints the address. Wallets such as [Sparrow](https://sparrowwallet.com) or Electrum connect to port 50001 (TCP) or 50002 (SSL, self-signed). Fulcrum also serves addresses with very long histories.

With `access local`, everything listens on this machine only; use an SSH tunnel to reach it. With `access lan`, other devices on your networks can connect. Setting `access` to the machine's [Tailscale](https://tailscale.com) address serves your tailnet only, encrypted. The notebook runs code and its token travels unencrypted over plain HTTP: prefer the Tailscale address to `lan`. Docker's published ports bypass host firewalls such as UFW, so never use `lan` on a machine with a public IP. RPC and the databases are never published.

### Privacy

With `privacy tor`, the node connects only to peers on Tor, accepts no inbound connections and makes no DNS lookups, so after the switch your IP address is not revealed to other nodes, nor linked to the transactions you broadcast. The first sync runs over the open network, which is much faster: when `./workbench status` says it is done, run `./workbench up` to switch. Don't broadcast transactions before. Once on, Tor stays on. `status` shows the number of onion peers and warns if the node reaches anything else.

Your wallets already keep your addresses private without Tor: they ask your own node, not someone else's server.

With `access onion`, `status` prints `.onion` addresses for the explorer, the wallet port, the notebook and Grafana. Open them in [Tor Browser](https://www.torproject.org), or set a wallet such as Sparrow to use Tor. No router port is opened. Keep the addresses private: anyone who has one can reach the service, and the notebook and Grafana are then protected only by their token and password. The keys of the addresses are in `./workbench backup`.

### The blockchain in SQL

The `data` module writes four tables to `data/chain/` (in the storage folder, if you chose one), one file per difficulty period (2016 blocks):

| Table | One row per | Main columns |
|---|---|---|
| `blocks` | block | `height`, `hash`, `time`, `size`, `weight`, `fees`, `subsidy`, `coinbase_script` |
| `transactions` | transaction | `height`, `txid`, `vsize`, `weight`, `fee`, `input_count`, `output_count` |
| `inputs` | spent output | `txid`, `vin`, `prev_txid`, `prev_vout`, `prev_value`, `prev_address`, `sequence` |
| `outputs` | created output | `txid`, `vout`, `value`, `script_type`, `address`, `script_pubkey` |

Amounts are in satoshis. Hashes are 32-byte values in explorer order. Query the files with [DuckDB](https://duckdb.org), on the machine or in the `notebook` module:

```sql
SELECT date_trunc('month', time) AS month, sum(fees) / 1e8 AS fees_btc
FROM 'data/chain/blocks/*.parquet' GROUP BY 1 ORDER BY 1;

SELECT * FROM 'data/chain/outputs/*.parquet' WHERE txid = unhex('<txid>');
```

The export reads raw blocks and the outputs they spend over Core's REST interface, in parallel. On signet it exported 333,000 blocks in 10 minutes on a laptop; mainnet blocks are much larger, so the first export takes longer. Afterwards it adds blocks with 6 confirmations, about once an hour. If the chain reorganizes, the affected files are written again.

### Mempool events

The `mempool-events` module writes `data/mempool/*.parquet`, one file per 10 minutes. Each start records a `snapshot` of the mempool, then every `tx_added` (with fee and size), `tx_removed` (replaced, expired or evicted), `block_connected` and `block_disconnected`. A `gap` marks notifications lost because the recorder fell behind. The [mempool notebook](notebooks/mempool.ipynb) measures arrivals, fee rates and confirmation times.

### Notebook and monitoring

The notebook's address and token, and Grafana's password, are in `./workbench status`. The example notebooks are copied to `work/examples`, where your edits are kept.

### Commands

| Command | Does |
|---|---|
| `./workbench init` | asks the choices, writes `.env` and `local/` with new passwords |
| `./workbench set CHOICE VALUE` | changes `use`, `privacy`, `access` or `storage`; `./workbench up` applies it |
| `./workbench up [MODULE ...]` | starts the node and the modules of your choices, or the ones named |
| `./workbench status` | choices, sync progress, addresses and passwords, disk use |
| `./workbench logs [SERVICE]` | follows logs |
| `./workbench down` | stops everything, keeping the data. Run it before rebooting the machine. |
| `./workbench backup` | archives `.env`, `local/`, the explorer database, your notebooks and the onion keys |
| `./workbench update` | pulls the latest version and restarts |

Node options go in `local/bitcoin.conf`, then `./workbench up`. The cache size is set by `./workbench up`. Other changes to the services go in `compose.override.yaml`.

## Security

- **Verified node.** The Bitcoin Core image is built from the official release, and only if at least 5 of the builders in [guix.sigs](https://github.com/bitcoin-core/guix.sigs) signed it with valid keys.
- **Least privilege.** RPC is not published outside Docker, and each service has its own login, limited to the calls it makes. Core's REST interface, read-only, is open to the stack's containers. Containers drop all Linux capabilities, and most have a read-only file system.
- **No phoning home.** mempool's price and mining-pool updates are off, as are Grafana's analytics.
- **Pinned versions.** Third-party images are pinned by digest. This project's images are built by CI from this repository, with provenance attestations on the GHCR mirror, and a published version never changes. Dependabot proposes updates.

Back up `.env`, `local/` and `backups/`: they hold the passwords. The chain and its indexes can be rebuilt; `data/mempool` cannot.

## Licenses

Everything here is open source. This repository's code is [MIT](LICENSE). The components run as separate programs, each under its own license:

| Component | License |
|---|---|
| [Bitcoin Core](https://github.com/bitcoin/bitcoin) | MIT |
| [Fulcrum](https://github.com/cculianu/Fulcrum) | GPL-3.0 |
| [mempool](https://github.com/mempool/mempool) | AGPL-3.0, with a trademark addendum: its name and logo are not ours |
| [MariaDB](https://mariadb.org) | GPL-2.0 |
| [Tor](https://www.torproject.org) | BSD-3-Clause |
| [DuckDB](https://duckdb.org) | MIT |
| [JupyterLab](https://jupyter.org) | BSD-3-Clause |
| [Prometheus](https://prometheus.io) | Apache-2.0 |
| [Grafana](https://grafana.com/oss/grafana/) | AGPL-3.0 |
| [bitcoin-prometheus-exporter](https://github.com/jvstein/bitcoin-prometheus-exporter) | BSD-3-Clause |

This project's images are on Docker Hub ([`vincenzoimp/workbench-bitcoin`](https://hub.docker.com/r/vincenzoimp/workbench-bitcoin), [`bitcoin-parquet`](https://hub.docker.com/r/vincenzoimp/bitcoin-parquet), [`workbench-notebook`](https://hub.docker.com/r/vincenzoimp/workbench-notebook), [`workbench-tor`](https://hub.docker.com/r/vincenzoimp/workbench-tor)), mirrored on `ghcr.io/vincenzoimp/bitcoin-workbench`. `workbench-bitcoin` is an unofficial build of Bitcoin Core, verified as described above.

## Works with

These tools read the same node. They are not modules here, because they need their own build or extra privileges:

- [Bitview / Bitcoin Research Kit](https://github.com/bitcoinresearchkit/mono): hundreds of on-chain metrics. Give it the `bitcoin-workbench_bitcoin` volume read-only.
- [fork-observer](https://github.com/0xB10C/fork-observer) and [miningpool-observer](https://github.com/0xB10C/miningpool-observer): stale blocks, and the templates pools mine.
- [peer-observer](https://github.com/0xB10C/peer-observer): P2P telemetry. Needs a patched Core and eBPF privileges.

## Develop

```sh
tests/smoke.sh               # regtest: every module, transactions, a reorganization, Tor; data checked
cd exporter && cargo test    # the Parquet exporter
```

The exporter also works alone, against any Bitcoin Core 30 or later with `rest=1`: `bitcoin-parquet --node http://<node>:8332 sync --dir chain`.

## License

[MIT](LICENSE). The components keep their own licenses.

# Bitcoin Workbench

[![CI](https://github.com/VincenzoImp/bitcoin-workbench/actions/workflows/ci.yml/badge.svg)](https://github.com/VincenzoImp/bitcoin-workbench/actions/workflows/ci.yml)
[![Docker Hub](https://img.shields.io/badge/docker-vincenzoimp%2Fbitcoin--workbench-blue)](https://hub.docker.com/r/vincenzoimp/bitcoin-workbench)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

**Your own Bitcoin node, set up as a research lab.**

One command runs a full node on your machine, and around it:

- **A private explorer and wallet server.** Look up any address or transaction, and connect Sparrow or Electrum, without telling anyone what you own.
- **The whole blockchain as SQL tables.** Every block, transaction, input and output in Parquet, ready for DuckDB, pandas or Spark, and kept up to date.
- **Mempool events.** Every transaction your node sees, with its fee and the moment it arrived or left.
- **Privacy over Tor, notebooks and monitoring**, if you want them.

| Explorer | Notebook | Monitoring |
|---|---|---|
| ![Explorer](docs/images/explorer.png) | ![Notebook](docs/images/notebook.png) | ![Monitoring](docs/images/grafana.png) |

## Quick start

```sh
git clone https://github.com/VincenzoImp/bitcoin-workbench.git
cd bitcoin-workbench
./workbench init      # five questions, each with a sensible default
./workbench up
./workbench status    # progress, addresses and passwords
```

You need Linux with [Docker](https://docs.docker.com/engine/install/), Python 3.9 or later, and an SSD: 2 TB for a personal node, 4 TB for everything. To try it first, pick `signet`: 30 GB, synced in about half an hour.

## Your choices

| Choice | Options | Default |
|---|---|---|
| `network` | `mainnet` · `signet` · `testnet4` · `regtest` | `mainnet` |
| `use` | `personal`: node, explorer, wallet server · `research`: + data, mempool events, notebook · `full`: + monitoring | `personal` |
| `privacy` | `standard` · `tor`: talk to other nodes only over Tor and I2P, after a fast first sync · `tor-always` | `standard` |
| `access` | `local` · `lan` · `onion` · a single address, such as your Tailscale one | `local` |
| `storage` | `docker` · a folder, such as `/mnt/bitcoin` | `docker` |

Change one later with `./workbench set use research`, then `./workbench up`. Memory is sized automatically.

## What it takes

Memory measured on signet with every module running; disk sizes are mainnet estimates.

| | Memory at rest | Disk |
|---|---|---|
| Node: Bitcoin Core 32.1, full archive | 2 GB + cache | ~1 TB |
| Explorer: [mempool](https://github.com/mempool/mempool) and [Fulcrum](https://github.com/cculianu/Fulcrum) | 3 GB | 250–400 GB |
| Data, mempool events, notebook, monitoring | 1 GB | ~400 GB |

At rest the machine is almost idle; the first sync and indexing are the heavy part. Details in [docs/resources.md](docs/resources.md).

## A taste of the data

```sql
-- Miner fees per month, in BTC
SELECT date_trunc('month', time) AS month, sum(fees) / 1e8 AS fees
FROM 'data/chain/blocks/*.parquet' GROUP BY 1 ORDER BY 1;

-- Which output types new coins go to
SELECT script_type, count(*) FROM 'data/chain/outputs/*.parquet' GROUP BY 1 ORDER BY 2 DESC;
```

Tables, columns and mempool events: [docs/data.md](docs/data.md).

## Security

- **Verified node.** Bitcoin Core comes from the official release binaries, used only if at least 5 independent builders signed them.
- **Least privilege.** No RPC port leaves the machine. Each service has its own login, limited to the calls it needs, and drops the Linux capabilities it doesn't need.
- **Nothing phones home.** No price feeds, update checks or analytics.
- **Pinned and open.** Third-party images are pinned by digest, ours by versions that never change. Every component is open source.

## More

- [Privacy and remote access](docs/privacy.md): Tor, onion addresses, Tailscale
- [Running it](docs/operations.md): commands, configuration, backups, updates
- [Data](docs/data.md): tables, queries, the exporter as a standalone tool
- [More tools](docs/tools.md): Bitview, fork-observer and miningpool-observer on the same node
- [Resources](docs/resources.md): measurements and what fits on which machine
- [Contributing](CONTRIBUTING.md): tests and development

[MIT](LICENSE). The components keep their own open-source licenses, listed in [docs/operations.md](docs/operations.md#licenses).

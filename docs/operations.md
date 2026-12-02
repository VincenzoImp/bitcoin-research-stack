# Running it

## Commands

| Command | Does |
|---|---|
| `./workbench init` | asks the five choices, writes `.env` and `local/` with new passwords |
| `./workbench set CHOICE VALUE` | changes `use`, `privacy`, `access` or `storage` |
| `./workbench up [MODULE ...]` | starts the node and the modules of your choices, or the ones named |
| `./workbench status [--json]` | choices, sync progress, addresses and passwords, disk use |
| `./workbench logs [SERVICE]` | follows logs |
| `./workbench down` | stops everything and keeps the data. Run it before rebooting: the node may need minutes to save its cache, longer than Docker waits at shutdown. |
| `./workbench backup` | archives the configuration, the explorer database, your notebooks and the onion keys |
| `./workbench restore ARCHIVE` | sets up a fresh copy of the repository from a backup, with the same onion addresses |
| `./workbench snapshot [HEIGHT]` | writes the UTXO set at a height to `data/utxo/` |
| `./workbench update` | pulls the latest version and restarts |

Every choice is also a flag of `init`, such as `./workbench init --network signet --use research`. The modules, for a custom set: `explorer`, `data`, `mempool-events`, `notebook`, `monitoring`.

## Configuration

- `.env` and `local/` hold the choices and the passwords. Keep them private and backed up.
- Node options go in `local/bitcoin.conf`, then `./workbench up`. The cache size is set by `./workbench up`, from the memory the modules leave.
- Other changes to the services go in `compose.override.yaml`, which `./workbench` includes.
- `storage` can't change once data is in it: move the data first.

## Backups and updates

`./workbench backup` writes an archive to `backups/`; `./workbench restore` puts it back in a fresh copy of the repository. It leaves out the chain and its indexes, which can be rebuilt, and `data/`, which is large; copy `data/mempool` yourself if you need it, as it can't be rebuilt.

`./workbench update` pulls this repository and restarts with the new images.

## Images

This project's images are in one repository, [`vincenzoimp/bitcoin-workbench`](https://hub.docker.com/r/vincenzoimp/bitcoin-workbench) on Docker Hub, mirrored on `ghcr.io/vincenzoimp/bitcoin-workbench`, with one tag per component: `bitcoin-…`, `parquet-…`, `notebook-…`, `tor-…`.

- CI builds them from this repository for amd64 and arm64, with provenance attestations on GHCR. A published tag never changes.
- The `bitcoin` image packages the official Bitcoin Core binaries, used only if at least 5 builders in [guix.sigs](https://github.com/bitcoin-core/guix.sigs) signed them with valid keys. It is not an official image.
- The other components use their authors' images, pinned by digest.

## Licenses

This repository is [MIT](../LICENSE). Each component runs as a separate program under its own license:

| Component | License |
|---|---|
| [Bitcoin Core](https://github.com/bitcoin/bitcoin) | MIT |
| [Fulcrum](https://github.com/cculianu/Fulcrum) | GPL-3.0 |
| [mempool](https://github.com/mempool/mempool) | AGPL-3.0, with a trademark addendum: its name and logo are not ours |
| [MariaDB](https://mariadb.org) | GPL-2.0 |
| [Tor](https://www.torproject.org) | BSD-3-Clause |
| [i2pd](https://i2pd.website) | BSD-3-Clause |
| [DuckDB](https://duckdb.org) | MIT |
| [JupyterLab](https://jupyter.org) | BSD-3-Clause |
| [Prometheus](https://prometheus.io) | Apache-2.0 |
| [Grafana](https://grafana.com/oss/grafana/) | AGPL-3.0 |
| [bitcoin-prometheus-exporter](https://github.com/jvstein/bitcoin-prometheus-exporter) | BSD-3-Clause |

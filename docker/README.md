# Bitcoin Workbench

Your own Bitcoin node as a research lab: a private explorer, the whole blockchain as SQL tables, and a record of every mempool event.

These are the images of [Bitcoin Workbench](https://github.com/VincenzoImp/bitcoin-workbench). You don't run them by hand: the `workbench` command picks the right ones.

```sh
git clone https://github.com/VincenzoImp/bitcoin-workbench.git
cd bitcoin-workbench
./workbench init
./workbench up
```

## Tags

One tag per component and version, each for `linux/amd64` and `linux/arm64`. A published tag never changes.

| Tag | Contents |
|---|---|
| `bitcoin-<version>` | Bitcoin Core, built from the official release and accepted only if at least 5 builders in [guix.sigs](https://github.com/bitcoin-core/guix.sigs) signed it. An unofficial build. |
| `parquet-<version>` | [bitcoin-parquet](https://github.com/VincenzoImp/bitcoin-workbench/tree/main/exporter): exports the blockchain and mempool events to Parquet |
| `notebook-<version>` | JupyterLab with DuckDB and example notebooks |
| `tor-<version>` | Tor from Debian's package, for the node's privacy and onion services |

The same images are on `ghcr.io/vincenzoimp/bitcoin-workbench`, with build provenance attestations.

MIT licensed. The components keep their own licenses.

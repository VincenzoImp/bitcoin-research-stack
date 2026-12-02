# Bitcoin Workbench

**Your own Bitcoin node, set up as a research lab:** a private explorer and wallet server, the whole blockchain as SQL tables, and a record of the mempool. Source and documentation: [github.com/VincenzoImp/bitcoin-workbench](https://github.com/VincenzoImp/bitcoin-workbench).

The `workbench` command picks the right images; the `parquet` one also works on its own.

```sh
git clone https://github.com/VincenzoImp/bitcoin-workbench.git
cd bitcoin-workbench
./workbench init
./workbench up
```

## Tags

One tag per component and version, for `linux/amd64` and `linux/arm64`. A published tag never changes.

| Tag | Contents |
|---|---|
| `bitcoin-<version>` | Bitcoin Core's official release binaries, used only if at least 5 builders in [guix.sigs](https://github.com/bitcoin-core/guix.sigs) signed them. Not an official image. |
| `parquet-<version>` | `bitcoin-parquet`: exports the blockchain and mempool events to Parquet. Also works on its own with any Bitcoin Core 30+ that has `rest=1`. |
| `notebook-<version>` | JupyterLab with DuckDB and example notebooks |
| `tor-<version>` | Tor from Debian's package, for the node's privacy and onion services |

Mirrored on `ghcr.io/vincenzoimp/bitcoin-workbench`, with build provenance attestations. MIT licensed; the components keep their own licenses.

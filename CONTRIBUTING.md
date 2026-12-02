# Contributing

Issues and pull requests are welcome. Before opening a pull request:

```sh
tests/smoke.sh               # regtest, end to end: every module, transactions, a reorganization, Tor
cd exporter && cargo fmt --check && cargo clippy -- -D warnings && cargo test
```

`tests/smoke.sh` needs Docker with Compose, Python 3 with `pip install -r images/requirements.txt`, and internet access for Tor. CI runs the same checks.

Layout:

| Path | What |
|---|---|
| `workbench` | the command: choices, configuration, status (Python, standard library only) |
| `compose.yaml` | the services; modules are Compose profiles |
| `images/` | Bitcoin Core (verified build), notebook and Tor images |
| `exporter/` | `bitcoin-parquet`, the Rust exporter of the chain and mempool events |
| `notebooks/`, `monitoring/` | example notebooks, Prometheus and Grafana configuration |
| `docker/README.md` | the Docker Hub page |

Images are published by `.github/workflows/images.yml` when a release is published. To ship a change to an image, bump its tag in `compose.yaml`.

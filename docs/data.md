# Data

## The blockchain in SQL

The `data` module exports the chain to `data/chain/` (inside the storage folder, if you chose one): four tables in Parquet: one file per difficulty period of 2016 blocks, and smaller files for the period in progress. The module is called `data`; the program inside is `bitcoin-parquet`.

| Table | One row per | Main columns |
|---|---|---|
| `blocks` | block | `height`, `hash`, `time`, `size`, `weight`, `fees`, `subsidy`, `coinbase_script` |
| `transactions` | transaction | `height`, `txid`, `vsize`, `weight`, `fee`, `input_count`, `output_count` |
| `inputs` | spent output | `txid`, `vin`, `prev_txid`, `prev_vout`, `prev_value`, `prev_address`, `sequence` |
| `outputs` | created output | `txid`, `vout`, `value`, `script_type`, `address`, `script_pubkey` |

Amounts are in satoshis. Hashes are 32-byte values in explorer order: `lower(hex(txid))` prints one, `unhex('…')` finds one. `inputs` already carries the value and address of the output each input spends, so most questions need no join.

```sql
-- One transaction, with what it spent and created
SELECT * FROM 'data/chain/outputs/*.parquet' WHERE txid = unhex('<txid>');

-- The UTXO set at height H: created up to H and not spent up to H
SELECT o.script_type, count(*), sum(o.value) / 1e8 AS btc
FROM 'data/chain/outputs/*.parquet' o
ANTI JOIN (SELECT prev_txid, prev_vout FROM 'data/chain/inputs/*.parquet' WHERE height <= H) s
  ON s.prev_txid = o.txid AND s.prev_vout = o.vout
WHERE o.height <= H AND o.script_type <> 'op_return'
GROUP BY 1;
```

To also export the witness items of every input, as a `witnesses` table, add `DATA_WITNESS=true` to `.env` and run `./workbench up`. It costs about 200 GB on mainnet and applies to blocks exported from then on.

`./workbench snapshot [HEIGHT]` writes the UTXO set at a height to `data/utxo/HEIGHT.parquet`, with the same columns as `outputs`. Like Bitcoin Core, it leaves out the genesis output and unspendable scripts, so its count and total match `gettxoutsetinfo` (on mainnet, except for the two duplicate coinbase transactions of 2010).

How the export works:

- It reads raw blocks and the outputs they spend from Bitcoin Core's REST interface, in parallel. The first export of mainnet takes hours; see [resources](resources.md).
- Then it adds blocks once they have 6 confirmations, in batches of about an hour.
- If the chain reorganizes, the affected files are written again. A file appears only once it is complete.

## Mempool events

The `mempool-events` module writes `data/mempool/`, one Parquet file per 10 minutes. Each start records a `snapshot` of the mempool, then:

| Event | Meaning |
|---|---|
| `tx_added` | entered the mempool; `fee`, `vsize` and `weight` filled in |
| `tx_removed` | left without being mined: replaced, expired or evicted |
| `block_connected`, `block_disconnected` | a block joined or left the chain; mined transactions leave with it |
| `gap` | notifications were lost here: the recorder fell behind, or the node restarted |

Unlike the chain, these events cannot be rebuilt later: back them up if they matter.

## Notebooks

The `notebook` module runs JupyterLab with DuckDB. The examples, copied to `work/examples`, cover fees, output types, the UTXO set, mempool arrivals, confirmation times and address clustering.

## The exporter on its own

The exporter is a standalone tool, `bitcoin-parquet`, that works with any Bitcoin Core 30 or later with `rest=1`:

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD/chain:/data" vincenzoimp/bitcoin-workbench:parquet-0.2.0 \
  --node http://<node>:8332 sync --dir /data
```

#!/usr/bin/env bash
# End-to-end test on regtest: a fresh chain with real transactions and fees,
# every module running, a chain reorganization, and the exported data
# checked against the node.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/workbench-test.XXXXXX")
export COMPOSE_PROJECT_NAME="workbench-test-$$"
cleanup() {
    status=$?
    cd "$work"
    if (( status != 0 )); then docker compose logs --tail 30 || true; fi
    docker compose down -t 30 -v >/dev/null 2>&1 || true
    # The services' files belong to their own users: remove them from a container.
    docker run --rm -v "$work:/w" debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 rm -rf /w/storage >/dev/null 2>&1 || true
    rm -rf "$work"
    exit "$status"
}
trap cleanup EXIT

cp -R "$root"/{workbench,compose.yaml,images,exporter,notebooks,monitoring} "$work/"
rm -rf "$work/exporter/target"
cd "$work"

# This code, not published images; random host ports; a wallet to make
# transactions; blocks exported at one confirmation.
cat > compose.override.yaml <<'YAML'
services:
  bitcoin:
    pull_policy: build
    command: [-conf=/config/bitcoin.conf, -disablewallet=0, -fallbackfee=0.0002]
  fulcrum:
    ports: !override ["127.0.0.1::50001", "127.0.0.1::50002"]
  mempool-web:
    ports: !override ["127.0.0.1::8080"]
  data:
    pull_policy: build
    environment: {CONFIRMATIONS: "1"}
  mempool-events:
    pull_policy: build
  notebook:
    pull_policy: build
    ports: !override ["127.0.0.1::8888"]
  grafana:
    ports: !override ["127.0.0.1::3000"]
YAML
mkdir storage
./workbench init --network regtest --use full --privacy standard --access local --storage "$work/storage"
./workbench up

cli() { docker compose exec -T bitcoin bitcoin-cli -datadir=/data -conf=/config/bitcoin.conf "$@"; }
wait_for() {  # wait_for SECONDS DESCRIPTION COMMAND...
    local deadline=$((SECONDS + $1)) what=$2; shift 2
    until "$@" >/dev/null 2>&1; do
        if (( SECONDS > deadline )); then echo "Timed out: $what"; exit 1; fi
        sleep 2
    done
}
wait_for 120 "the node" cli getblockcount
cli createwallet test >/dev/null
address=$(cli getnewaddress)
cli generatetoaddress 110 "$address" >/dev/null
for _ in $(seq 20); do cli sendtoaddress "$address" 0.1 >/dev/null; done
sleep 3  # let the mempool recorder see them
cli generatetoaddress 1 "$address" >/dev/null
tip=$(cli getblockcount)

explorer="http://$(docker compose port mempool-web 8080)"
explorer_at() { test "$(curl -fsS "$explorer/api/blocks/tip/height")" = "$1"; }
wait_for 300 "explorer at the tip" explorer_at "$tip"
curl -fsS "$explorer/api/address/$address" | grep -q "\"$address\""

electrum() {  # electrum PORT TLS
    docker compose exec -T mempool-api node -e '
        const [port, tls] = [Number(process.argv[1]), process.argv[2] === "tls"];
        const s = tls ? require("tls").connect({port, host: "fulcrum", rejectUnauthorized: false})
                      : require("net").connect(port, "fulcrum");
        s.on(tls ? "secureConnect" : "connect", () =>
            s.write(JSON.stringify({id: 1, method: "server.version", params: ["test", "1.4"]}) + "\n"));
        s.setTimeout(5000, () => process.exit(1));
        s.on("data", d => process.exit(String(d).includes("Fulcrum") ? 0 : 1));
        s.on("error", () => process.exit(1));' "$1" "$2"
}
wait_for 120 "Fulcrum over TCP" electrum 50001 tcp
electrum 50002 tls

exported_to() {  # the export reached this tip, with the node's hashes
    python3 - "$1" <<'PY'
import json, subprocess, sys
import duckdb

tip = int(sys.argv[1])
if json.load(open("storage/data/chain/manifest.json"))["ranges"][-1]["end"] != tip:
    sys.exit(1)
for height, hash_ in duckdb.sql(f"SELECT height, lower(hex(hash)) FROM 'storage/data/chain/blocks/*.parquet' WHERE height > {tip} - 5").fetchall():
    node = subprocess.run(["docker", "compose", "exec", "-T", "bitcoin", "bitcoin-cli", "-datadir=/data",
                           "-conf=/config/bitcoin.conf", "getblockhash", str(height)],
                          capture_output=True, text=True).stdout.strip()
    if node != hash_:
        sys.exit(1)
PY
}
wait_for 180 "Parquet export at the tip" exported_to "$tip"
python3 - <<'PY'
import duckdb
fees = duckdb.sql("SELECT count(*), min(fee) FROM 'storage/data/chain/transactions/*.parquet' WHERE NOT is_coinbase").fetchall()
assert fees[0][0] == 20 and fees[0][1] > 0, fees
PY

# Reorganization: replace the last 2 blocks with a longer chain. (The 20
# transactions spent coinbase outputs that are immature again: Core drops them.)
cli invalidateblock "$(cli getblockhash $((tip - 1)))"
cli generatetoaddress 8 "$address" >/dev/null
new_tip=$(cli getblockcount)
wait_for 180 "Parquet export after the reorganization" exported_to "$new_tip"

docker compose stop mempool-events >/dev/null  # writes its last events

# Transactions per block, as the node sees them, to compare with the export.
node_txs=$(for h in $(seq 0 "$new_tip"); do cli getblock "$(cli getblockhash "$h")" | python3 -c 'import json,sys; print(len(json.load(sys.stdin)["tx"]))'; done | paste -sd+ - | bc)

python3 - "$new_tip" "$node_txs" <<'PY'
import sys
import duckdb

tip, node_txs = int(sys.argv[1]), int(sys.argv[2])
q = lambda sql: duckdb.sql(sql).fetchall()
assert q("SELECT count(*), count(DISTINCT height), max(height) FROM 'storage/data/chain/blocks/*.parquet'") == [(tip + 1, tip + 1, tip)]
assert q("SELECT count(*) FROM 'storage/data/chain/transactions/*.parquet'") == [(node_txs,)], node_txs
unmatched = q("""SELECT count(*) FROM 'storage/data/chain/inputs/*.parquet' i
    ANTI JOIN 'storage/data/chain/outputs/*.parquet' o ON o.txid = i.prev_txid AND o.vout = i.prev_vout""")
assert unmatched == [(0,)], unmatched
events = dict(q("SELECT event, count(*) FILTER (WHERE event <> 'tx_added' OR fee > 0) FROM 'storage/data/mempool/*.parquet' GROUP BY 1"))
assert events.get("tx_added", 0) >= 20 and events.get("block_disconnected") == 2, events
assert "gap" not in events, events
print(f"Parquet: {tip + 1} blocks after a reorganization, {node_txs} transactions as on the node. Mempool events: {events}")
PY

for notebook in blockchain mempool; do
    docker compose exec -T notebook jupyter nbconvert --to notebook --execute \
        --output "/tmp/$notebook.ipynb" "work/examples/$notebook.ipynb" >/dev/null
done

scraped() { docker compose exec -T prometheus wget -qO- 'http://localhost:9090/api/v1/query?query=bitcoin_blocks' | grep -q "\"$new_tip\""; }
wait_for 120 "Prometheus scrapes the node" scraped

if docker compose logs bitcoin | grep "not allowed to call method"; then exit 1; fi
./workbench status
./workbench backup
tar -tzf backups/*.tar.gz | grep -q notebooks.tar
helper=debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
docker run --rm -v "$work/storage:/s" "$helper" test -s /s/bitcoin/regtest/blocks/blk00000.dat  # chain in the chosen storage

# Storage can't move while data is in it.
if ./workbench set storage docker; then echo "storage changed while in use"; exit 1; fi

# Change of use: research has no monitoring.
./workbench set use research
./workbench up
if docker compose ps --services --status running | grep -q grafana; then echo "grafana still running"; exit 1; fi
# Privacy and access over Tor: the node keeps only onion networks, and the
# explorer and the wallet port answer at their onion addresses.
./workbench set privacy tor
./workbench set access onion
./workbench up
wait_for 120 "the node after the switch to Tor" cli getblockcount
cli getnetworkinfo | python3 -c '
import json, sys
reachable = {n["name"] for n in json.load(sys.stdin)["networks"] if n["reachable"]}
assert reachable == {"onion"}, reachable'
onion() { ./workbench status | awk -v name="$1" '$1 == "Onion" && $2 == name ":" {print $3}'; }
has_onion() { test -n "$(onion explorer)"; }
wait_for 120 "onion addresses" has_onion
explorer_onion=$(onion explorer) wallet_onion=$(onion wallet)
over_tor() { docker run --rm --network "${COMPOSE_PROJECT_NAME}_node" curlimages/curl:8.17.0 -fsS --max-time 60 --socks5-hostname tor:9050 "$@"; }
wait_for 300 "explorer over Tor" over_tor -o /dev/null "http://$explorer_onion/"
wallet_over_tor() {
    docker compose exec -T mempool-api node -e '
        const host = process.argv[1], s = require("net").connect(9050, "tor");
        let step = 0;
        s.on("connect", () => s.write(Buffer.from([5, 1, 0])));
        s.on("data", d => {
            if (step === 0) { step = 1; const h = Buffer.from(host);
                s.write(Buffer.concat([Buffer.from([5, 1, 0, 3, h.length]), h, Buffer.from([0xc3, 0x51])])); }
            else if (step === 1) { if (d[1] !== 0) process.exit(1); step = 2;
                s.write(JSON.stringify({id: 1, method: "server.version", params: ["test", "1.4"]}) + "\n"); }
            else process.exit(String(d).includes("Fulcrum") ? 0 : 1);
        });
        s.setTimeout(60000, () => process.exit(1));
        s.on("error", () => process.exit(1));' "$wallet_onion"
}
wait_for 300 "wallet port over Tor" wallet_over_tor
./workbench status | grep "Privacy: Tor"
echo "All checks passed."

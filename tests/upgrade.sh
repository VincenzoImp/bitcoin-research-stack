#!/usr/bin/env bash
# Upgrade test: run the latest release on regtest, then switch the same folder
# to this code and run ./workbench up. The chain, the configuration and the
# services must survive.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
release=$(git -C "$root" tag --sort=-v:refname --no-contains HEAD | head -1)  # the previous release
[ -n "$release" ] || { echo "No release tag: fetch the tags (git fetch --tags)."; exit 1; }
work=$(mktemp -d "${TMPDIR:-/tmp}/workbench-upgrade.XXXXXX")
export COMPOSE_PROJECT_NAME="workbench-upgrade-$$"
cleanup() {
    status=$?
    cd "$work"
    if (( status != 0 )); then docker compose logs --tail 30 || true; fi
    docker compose --profile '*' down -t 30 -v >/dev/null 2>&1 || true
    git -C "$root" worktree remove --force "$work" >/dev/null 2>&1 || rm -rf "$work"
    exit "$status"
}
trap cleanup EXIT

git -C "$root" worktree add --force --detach "$work" "$release" >/dev/null
cd "$work"
echo "Installing $release."
./workbench init --network regtest --use personal --privacy tor < /dev/null
./workbench up
cli() { docker compose exec -T bitcoin bitcoin-cli -datadir=/data -conf=/config/bitcoin.conf "$@"; }
until cli getblockcount >/dev/null 2>&1; do sleep 2; done
cli generatetoaddress 10 bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080 >/dev/null
./workbench up  # the release's second up switches the synced node to Tor
reachable() { cli getnetworkinfo | python3 -c 'import json, sys; print(" ".join(sorted(n["name"] for n in json.load(sys.stdin)["networks"] if n["reachable"])))'; }
until reachable 2>/dev/null | grep -qE '^(i2p )?onion$'; do sleep 2; done

echo "Upgrading to $(git -C "$root" rev-parse --short HEAD)."
git checkout --quiet --detach "$(git -C "$root" rev-parse HEAD)"
docker compose build --quiet  # this code's images, even if a tag was built before
./workbench up
for _ in $(seq 60); do cli getblockcount >/dev/null 2>&1 && break; sleep 2; done
test "$(cli getblockcount)" = 10
# Privacy stayed on through the upgrade: straight to Tor and I2P, no moment on clearnet.
docker compose exec -T bitcoin test -e /data/.first-sync-done
test "$(reachable)" = "i2p onion"
! grep -q "privacy tor (managed" local/bitcoin.conf
./workbench status
echo "Upgrade from $release passed."

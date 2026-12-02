# Privacy and remote access

## What stays private without Tor

Your wallets ask your own node about your addresses, not someone else's server, so nobody learns what you own. Explorer searches stay on your machine too. Without Tor, the peers your node connects to see its IP address, and could guess which transactions you broadcast.

## `privacy tor`

The node connects only to peers on Tor and [I2P](https://geti2p.net), accepts no inbound connections and makes no DNS lookups, so other nodes never see your IP address.

- The first sync runs over the open network, which is much faster. When it ends, the node switches to Tor and I2P by itself. Don't broadcast transactions before.
- Once on, privacy stays on, also while the node catches up after the machine was off.
- `privacy tor-always` uses Tor and I2P from the very first block. The first sync then takes much longer.
- `status` shows the onion and I2P peers, and warns if the node reaches anything else.
- Your internet provider can still see that this machine uses Tor and I2P, not what it does there.

## Remote access

Ports listen on this machine only by default. `./workbench status` prints the addresses.

| `access` | Who can connect | Notes |
|---|---|---|
| `local` | this machine | reach it from elsewhere with an SSH tunnel |
| a Tailscale address, such as `100.64.0.5` | your [tailnet](https://tailscale.com) | encrypted; the best way to use it from your laptop or phone |
| `lan` | every network of this machine | only on a trusted home network: Docker's ports bypass firewalls such as UFW, and the notebook's token travels unencrypted |
| `onion` | anyone with the `.onion` address | no router port opened; open the addresses in [Tor Browser](https://www.torproject.org), or set your wallet to use Tor |

With `onion`, the notebook and Grafana also require a client key, which `status` prints: Tor Browser asks for it the first time. The explorer and the wallet port need only their address, so keep the addresses private. The keys are in `./workbench backup`. RPC and the databases are never published, whatever you choose.

## Connecting a wallet

In [Sparrow](https://sparrowwallet.com) or Electrum, set the server to your machine's address, port `50001`, or `50002` for SSL with a self-signed certificate. With `access onion`, use the wallet onion address from `status`, with Tor enabled in the wallet.

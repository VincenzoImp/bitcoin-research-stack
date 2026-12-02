//! Bitcoin Core's REST interface: raw blocks and spent outputs, no credentials needed.

use std::io::Cursor;
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bitcoin::consensus::encode::{Decodable, VarInt, deserialize};
use bitcoin::hashes::Hash;
use bitcoin::{Block, BlockHash, Network, TxOut};

pub struct Rest {
    base: String,
    agent: ureq::Agent,
}

pub struct ChainInfo {
    pub network: Network,
    pub height: u32,
    pub syncing: bool,
}

impl Rest {
    pub fn new(url: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            // Enough idle connections for every parallel fetch: reopening them exhausts local ports.
            .max_idle_connections(64)
            .max_idle_connections_per_host(64)
            .build()
            .into();
        Self {
            base: url.trim_end_matches('/').to_string(),
            agent,
        }
    }

    /// GET a path, retrying while the node starts up or is briefly unreachable.
    /// Returns None when the node answers "not found".
    fn get_optional(&self, path: &str) -> Result<Option<Vec<u8>>> {
        let url = format!("{}/rest/{path}", self.base);
        for attempt in 0.. {
            match self.agent.get(&url).call() {
                Ok(mut response) if response.status() == 200 => {
                    let body = response
                        .body_mut()
                        .with_config()
                        .limit(1 << 30)
                        .read_to_vec()?;
                    return Ok(Some(body));
                }
                Ok(response) if response.status() == 404 => return Ok(None),
                Ok(response) if response.status() == 503 && attempt < 60 => {} // warming up
                Ok(response) => bail!("{url}: HTTP {}", response.status()),
                Err(error) if attempt < 10 => eprintln!("{url}: {error}, retrying"),
                Err(error) => return Err(error).context(url),
            }
            sleep(Duration::from_secs(5));
        }
        unreachable!()
    }

    fn get(&self, path: &str) -> Result<Vec<u8>> {
        self.get_optional(path)?
            .with_context(|| format!("{path}: not found"))
    }

    pub fn chain_info(&self) -> Result<ChainInfo> {
        let info: serde_json::Value = serde_json::from_slice(&self.get("chaininfo.json")?)?;
        let network = match info["chain"].as_str() {
            Some("main") => Network::Bitcoin,
            Some("test") => Network::Testnet,
            Some("testnet4") => Network::Testnet4,
            Some("signet") => Network::Signet,
            Some("regtest") => Network::Regtest,
            other => bail!("unknown chain {other:?}; is REST enabled (rest=1)?"),
        };
        Ok(ChainInfo {
            network,
            height: info["blocks"].as_u64().context("no block count")? as u32,
            syncing: info["initialblockdownload"].as_bool().unwrap_or(true),
        })
    }

    /// The best chain's block at a height, or None above the tip.
    pub fn hash(&self, height: u32) -> Result<Option<BlockHash>> {
        match self.get_optional(&format!("blockhashbyheight/{height}.bin"))? {
            Some(bytes) => Ok(Some(BlockHash::from_slice(&bytes)?)),
            None => Ok(None),
        }
    }

    pub fn block(&self, hash: &BlockHash) -> Result<Block> {
        Ok(deserialize(&self.get(&format!("block/{hash}.bin"))?)?)
    }

    /// The outputs each transaction of the block spends, in input order. Core 30+.
    pub fn spent_outputs(&self, hash: &BlockHash) -> Result<Vec<Vec<TxOut>>> {
        let bytes = self.get(&format!("spenttxouts/{hash}.bin"))?;
        let mut reader = Cursor::new(bytes.as_slice());
        let transactions = VarInt::consensus_decode(&mut reader)?.0;
        let mut spent = Vec::with_capacity(transactions as usize);
        for _ in 0..transactions {
            let count = VarInt::consensus_decode(&mut reader)?.0;
            let outputs: Result<Vec<_>, _> = (0..count)
                .map(|_| TxOut::consensus_decode(&mut reader))
                .collect();
            spent.push(outputs?);
        }
        Ok(spent)
    }
}

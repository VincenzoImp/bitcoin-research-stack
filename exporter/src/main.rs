//! Export a Bitcoin Core node's blockchain and mempool events to Parquet.

mod mempool;
mod rest;
mod sync;
mod tables;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Bitcoin Core's RPC/REST address (needs rest=1 in bitcoin.conf).
    #[arg(long, env = "BITCOIN_URL", default_value = "http://127.0.0.1:8332")]
    node: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Export the blockchain into blocks, transactions, inputs and outputs tables.
    Sync {
        /// Folder for the Parquet files.
        #[arg(long, env = "DATA_DIR", default_value = "chain")]
        dir: PathBuf,
        /// Export a block once it has this many confirmations.
        #[arg(long, env = "CONFIRMATIONS", default_value_t = 6)]
        confirmations: u32,
        /// Keep running and export new blocks as they are confirmed.
        #[arg(long, env = "FOLLOW")]
        follow: bool,
        /// Stop after this height (for tests and samples).
        #[arg(long)]
        stop_at: Option<u32>,
        /// Blocks fetched in parallel.
        #[arg(long, env = "JOBS", default_value_t = 8)]
        jobs: usize,
    },
    /// Record every mempool event (transaction added or removed, block connected) as it happens.
    Mempool {
        /// Folder for the Parquet files.
        #[arg(long, env = "DATA_DIR", default_value = "mempool")]
        dir: PathBuf,
        /// Core's zmqpubsequence address.
        #[arg(long, env = "ZMQ_SEQUENCE", default_value = "tcp://127.0.0.1:28333")]
        zmq: String,
        /// RPC user allowed getmempoolentry and getrawmempool.
        #[arg(long, env = "RPC_USER", default_value = "exporter")]
        rpc_user: String,
        #[arg(long, env = "RPC_PASSWORD", hide_env_values = true)]
        rpc_password: String,
        /// Minutes of events per file.
        #[arg(long, env = "ROTATE_MINUTES", default_value_t = 10)]
        rotate_minutes: u64,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let rest = rest::Rest::new(&cli.node);
    match cli.command {
        Command::Sync {
            dir,
            confirmations,
            follow,
            stop_at,
            jobs,
        } => {
            rayon::ThreadPoolBuilder::new()
                .num_threads(jobs)
                .build_global()?;
            sync::run(
                &rest,
                &sync::Options {
                    dir,
                    confirmations: confirmations.max(1),
                    follow,
                    stop_at,
                },
            )
        }
        Command::Mempool {
            dir,
            zmq,
            rpc_user,
            rpc_password,
            rotate_minutes,
        } => mempool::run(
            &cli.node,
            &mempool::Options {
                dir,
                zmq,
                rpc_user,
                rpc_password,
                rotate_minutes,
            },
        ),
    }
}

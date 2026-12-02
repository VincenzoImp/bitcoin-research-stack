//! Record Core's ZMQ "sequence" notifications: every transaction entering or
//! leaving the mempool and every block connected or disconnected, with the
//! time it was seen. Added transactions get their fee and size from RPC.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use arrow::array::{
    ArrayRef, FixedSizeBinaryBuilder, Int64Array, RecordBatch, StringArray,
    TimestampMicrosecondArray, UInt32Array, UInt64Array,
};
use arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use base64::Engine;
use bitcoin::hex::{DisplayHex, FromHex};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::properties::WriterProperties;
use serde_json::{Value, json};
use zeromq::{Socket, SocketRecv};

pub struct Options {
    pub dir: PathBuf,
    pub zmq: String,
    pub rpc_user: String,
    pub rpc_password: String,
    pub rotate_minutes: u64,
}

struct Event {
    time_us: i64,
    kind: &'static str,
    hash: [u8; 32],
    mempool_sequence: Option<u64>,
    zmq_sequence: Option<u32>,
    fee: Option<i64>,
    vsize: Option<u32>,
    weight: Option<u32>,
}

struct Rpc {
    url: String,
    auth: String,
    agent: ureq::Agent,
}

impl Rpc {
    fn call(&self, method: &str, params: Value) -> Result<Value> {
        let body = json!({"jsonrpc": "2.0", "id": 0, "method": method, "params": params});
        let mut response = self
            .agent
            .post(&self.url)
            .header("Authorization", &self.auth)
            .send_json(&body)?;
        let status = response.status();
        let reply: Value = response
            .body_mut()
            .with_config()
            .limit(1 << 30)
            .read_json()
            .with_context(|| format!("{method}: HTTP {status}"))?;
        if !reply["error"].is_null() {
            bail!("{method}: {}", reply["error"]);
        }
        Ok(reply["result"].clone())
    }
}

pub fn run(node: &str, options: &Options) -> Result<()> {
    fs::create_dir_all(&options.dir)?;
    let credentials = format!("{}:{}", options.rpc_user, options.rpc_password);
    let rpc = Arc::new(Rpc {
        url: node.trim_end_matches('/').to_string(),
        auth: format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(credentials)
        ),
        agent: ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .into(),
    });
    let (to_writer, writer_inbox) = channel::<Event>();
    let (to_lookup, lookup_inbox) = channel::<Event>();
    let dir = options.dir.clone();
    let rotate = Duration::from_secs(options.rotate_minutes.max(1) * 60);
    let writer = thread::spawn(move || write_files(&dir, rotate, writer_inbox));
    let lookup = {
        let (rpc, to_writer) = (rpc.clone(), to_writer.clone());
        thread::spawn(move || look_up(&rpc, lookup_inbox, &to_writer))
    };

    let recorded = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let mut socket = zeromq::SubSocket::new();
            socket
                .connect(&options.zmq)
                .await
                .with_context(|| format!("connecting to {}", options.zmq))?;
            socket.subscribe("sequence").await?;

            // The mempool as it is now, taken after subscribing so no event falls in between.
            let snapshot = rpc.call("getrawmempool", json!([false, true]))?;
            let sequence = snapshot["mempool_sequence"].as_u64();
            let txids = snapshot["txids"]
                .as_array()
                .context("getrawmempool: no txids")?;
            for txid in txids {
                let hash = <[u8; 32]>::from_hex(txid.as_str().unwrap_or_default())?;
                let mut event = new_event("snapshot", hash);
                event.mempool_sequence = sequence;
                to_writer.send(event)?;
            }
            eprintln!(
                "Recording mempool events ({} transactions in the mempool).",
                txids.len()
            );

            let mut terminate =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
            let mut last_zmq_sequence: Option<u32> = None;
            loop {
                tokio::select! {
                    message = socket.recv() => {
                        let frames = message?.into_vec();
                        let Some(event) = parse_sequence(&frames) else { continue };
                        // Lost notifications (a slow reader, or the node restarting): record where.
                        if let (Some(last), Some(this)) = (last_zmq_sequence, event.zmq_sequence)
                            && this != last.wrapping_add(1)
                        {
                                eprintln!("Notifications lost after number {last} (counter now {this}); recorded a gap.");
                                let mut gap = new_event("gap", [0; 32]);
                                gap.zmq_sequence = Some(this);
                                to_writer.send(gap)?;
                        }
                        last_zmq_sequence = event.zmq_sequence.or(last_zmq_sequence);
                        if event.kind == "tx_added" {
                            to_lookup.send(event)?;
                        } else {
                            to_writer.send(event)?;
                        }
                    }
                    _ = tokio::signal::ctrl_c() => break,
                    _ = terminate.recv() => break,
                }
            }
            anyhow::Ok(())
        });
    // Let the lookups finish, then the writer writes what is left.
    drop(to_lookup);
    drop(to_writer);
    lookup.join().expect("lookup thread");
    writer.join().expect("writer thread")?;
    recorded
}

/// Body: 32-byte hash, a label (C, D, A, R) and, for A and R, the mempool sequence.
fn parse_sequence(frames: &[bytes::Bytes]) -> Option<Event> {
    let body = frames.get(1)?;
    if body.len() < 33 {
        return None;
    }
    let kind = match body[32] {
        b'C' => "block_connected",
        b'D' => "block_disconnected",
        b'A' => "tx_added",
        b'R' => "tx_removed",
        _ => return None,
    };
    let mut event = new_event(kind, body[..32].try_into().ok()?);
    event.mempool_sequence = body
        .get(33..41)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap()));
    event.zmq_sequence = frames
        .get(2)
        .and_then(|b| b.get(..4))
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    Some(event)
}

fn look_up(rpc: &Rpc, inbox: Receiver<Event>, to_writer: &Sender<Event>) {
    for mut event in inbox {
        let txid = event.hash.to_lower_hex_string();
        // Fails if the transaction already left the mempool; the event is kept without details.
        if let Ok(entry) = rpc.call("getmempoolentry", json!([txid])) {
            event.fee = entry["fees"]["base"]
                .as_f64()
                .map(|btc| (btc * 1e8).round() as i64);
            event.vsize = entry["vsize"].as_u64().map(|v| v as u32);
            event.weight = entry["weight"].as_u64().map(|v| v as u32);
        }
        if to_writer.send(event).is_err() {
            return;
        }
    }
}

fn write_files(dir: &Path, rotate: Duration, inbox: Receiver<Event>) -> Result<()> {
    let mut events = Vec::new();
    let mut deadline = SystemTime::now() + rotate;
    loop {
        let timeout = deadline
            .duration_since(SystemTime::now())
            .unwrap_or_default();
        let stop = match inbox.recv_timeout(timeout) {
            Ok(event) => {
                events.push(event);
                false
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => true,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => false,
        };
        if stop || SystemTime::now() >= deadline {
            if !events.is_empty() {
                write_file(dir, std::mem::take(&mut events))?;
            }
            deadline = SystemTime::now() + rotate;
        }
        if stop {
            return Ok(());
        }
    }
}

fn write_file(dir: &Path, events: Vec<Event>) -> Result<()> {
    let first = events[0].time_us;
    let name = format!("{}", first); // microseconds since 1970: sorts by time
    let schema = Arc::new(Schema::new(vec![
        Field::new(
            "time",
            DataType::Timestamp(TimeUnit::Microsecond, Some("UTC".into())),
            false,
        ),
        Field::new("event", DataType::Utf8, false),
        Field::new("hash", DataType::FixedSizeBinary(32), false),
        Field::new("mempool_sequence", DataType::UInt64, true),
        Field::new("zmq_sequence", DataType::UInt32, true),
        Field::new("fee", DataType::Int64, true),
        Field::new("vsize", DataType::UInt32, true),
        Field::new("weight", DataType::UInt32, true),
    ]));
    let mut hashes = FixedSizeBinaryBuilder::with_capacity(events.len(), 32);
    for event in &events {
        hashes.append_value(event.hash)?;
    }
    let columns: Vec<ArrayRef> = vec![
        Arc::new(
            TimestampMicrosecondArray::from_iter_values(events.iter().map(|e| e.time_us))
                .with_timezone("UTC"),
        ),
        Arc::new(StringArray::from_iter_values(events.iter().map(|e| e.kind))),
        Arc::new(hashes.finish()),
        Arc::new(UInt64Array::from_iter(
            events.iter().map(|e| e.mempool_sequence),
        )),
        Arc::new(UInt32Array::from_iter(
            events.iter().map(|e| e.zmq_sequence),
        )),
        Arc::new(Int64Array::from_iter(events.iter().map(|e| e.fee))),
        Arc::new(UInt32Array::from_iter(events.iter().map(|e| e.vsize))),
        Arc::new(UInt32Array::from_iter(events.iter().map(|e| e.weight))),
    ];
    let batch = RecordBatch::try_new(schema.clone(), columns)?;
    let props = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::try_new(3)?))
        .build();
    let temporary = dir.join(format!(".{name}.tmp"));
    let mut writer = ArrowWriter::try_new(File::create(&temporary)?, schema, Some(props))?;
    writer.write(&batch)?;
    writer.close()?;
    fs::rename(temporary, dir.join(format!("{name}.parquet")))?;
    Ok(())
}

fn new_event(kind: &'static str, hash: [u8; 32]) -> Event {
    let time_us = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as i64;
    Event {
        time_us,
        kind,
        hash,
        mempool_sequence: None,
        zmq_sequence: None,
        fee: None,
        vsize: None,
        weight: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sequence_notifications() {
        let mut body = vec![7u8; 32];
        body.push(b'A');
        body.extend(42u64.to_le_bytes());
        let topic = bytes::Bytes::from_static(b"sequence");
        let frames = [
            topic.clone(),
            body.into(),
            9u32.to_le_bytes().to_vec().into(),
        ];
        let event = parse_sequence(&frames).unwrap();
        assert_eq!(
            (event.kind, event.mempool_sequence, event.zmq_sequence),
            ("tx_added", Some(42), Some(9))
        );
        let mut block = vec![1u8; 32];
        block.push(b'C');
        let event = parse_sequence(&[topic, block.into()]).unwrap();
        assert_eq!(
            (event.kind, event.mempool_sequence),
            ("block_connected", None)
        );
    }
}

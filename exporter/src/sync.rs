//! Keep a folder of Parquet files in step with the node's best chain.
//!
//! Files cover block ranges inside one difficulty period (2016 blocks). A
//! finished period ends up in one file per table; the current period is
//! written in smaller files as blocks get confirmed, then merged. A manifest
//! records each range and its last block hash, to detect reorganizations.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use bitcoin::{BlockHash, Network};
use parquet::arrow::ArrowWriter;
use rayon::prelude::*;
use serde_json::{Value, json};

use crate::rest::Rest;
use crate::tables::{Rows, WITNESSES, schemas, table_names, writer_properties};

const PERIOD: u32 = 2016;
const CHUNK: u32 = 64; // blocks fetched together (by --jobs threads), then written in order
const FOLLOW_BATCH: u32 = 6; // when following the tip, export in batches of about an hour

pub struct Options {
    pub dir: PathBuf,
    pub confirmations: u32,
    pub follow: bool,
    pub witness: bool,
}

#[derive(Clone)]
struct Range {
    start: u32,
    end: u32,
    end_hash: BlockHash,
}

pub fn run(rest: &Rest, options: &Options) -> Result<()> {
    for table in table_names(options.witness) {
        fs::create_dir_all(options.dir.join(table))?;
    }
    let mut waited = false;
    loop {
        let info = rest.chain_info()?;
        if info.syncing {
            if !waited {
                eprintln!(
                    "Waiting for the node's initial sync (block {}).",
                    info.height
                );
                waited = true;
            }
            sleep(Duration::from_secs(60));
            continue;
        }
        let mut ranges = load_manifest(&options.dir, info.network)?;
        drop_reorganized(rest, &options.dir, &mut ranges, info.network)?;
        remove_strays(&options.dir, &ranges)?;
        merge_finished_periods(
            rest,
            &options.dir,
            &mut ranges,
            info.network,
            options.witness,
        )?;

        let target = info.height + 1 - options.confirmations.min(info.height + 1);
        let mut next = ranges.last().map_or(0, |r| r.end + 1);
        while next <= target {
            let period_end = (next / PERIOD + 1) * PERIOD - 1;
            let end = period_end.min(target);
            // Following the tip, wait for a batch rather than writing a file per block.
            if options.follow && end < period_end && end + 1 - next < FOLLOW_BATCH {
                break;
            }
            let started = Instant::now();
            let previous = ranges.last().map(|r| r.end_hash);
            let range = export(
                rest,
                &options.dir,
                next,
                end,
                previous,
                info.network,
                options.witness,
            )?;
            eprintln!(
                "Blocks {next}-{end} exported in {:.1} s.",
                started.elapsed().as_secs_f64()
            );
            ranges.push(range);
            save_manifest(&options.dir, &ranges, info.network)?;
            merge_finished_periods(
                rest,
                &options.dir,
                &mut ranges,
                info.network,
                options.witness,
            )?;
            next = end + 1;
        }
        if !options.follow {
            return Ok(());
        }
        sleep(Duration::from_secs(60));
    }
}

/// Write blocks start..=end into one new file per table. `previous` is the
/// hash the first block must build on: the end of the last exported range.
fn export(
    rest: &Rest,
    dir: &Path,
    start: u32,
    end: u32,
    mut previous: Option<BlockHash>,
    network: Network,
    witness: bool,
) -> Result<Range> {
    let props = writer_properties();
    let name = file_name(start, end);
    let mut writers = Vec::new();
    let tables = table_names(witness);
    for (table, schema) in tables.iter().zip(schemas(witness)) {
        let file = File::create(dir.join(table).join(format!(".{name}.tmp")))?;
        writers.push(ArrowWriter::try_new(file, schema, Some(props.clone()))?);
    }
    let mut chunk_start = start;
    while chunk_start <= end {
        let chunk_end = (chunk_start + CHUNK - 1).min(end);
        let blocks: Vec<(BlockHash, BlockHash, Rows)> = (chunk_start..=chunk_end)
            .into_par_iter()
            .map(|height| {
                let hash = rest
                    .hash(height)?
                    .with_context(|| format!("no block {height}"))?;
                let block = rest.block(&hash)?;
                let spent = rest.spent_outputs(&hash)?;
                if spent.len() != block.txdata.len() {
                    bail!("block {height}: spent outputs don't match the transactions");
                }
                let rows = Rows::from_block(height, &block, &spent, network, witness);
                Ok((hash, block.header.prev_blockhash, rows))
            })
            .collect::<Result<_>>()?;
        for (hash, prev, rows) in blocks {
            if previous.is_some_and(|p| p != prev) {
                bail!("the chain changed during the export; it will be retried");
            }
            previous = Some(hash);
            for (writer, batch) in writers.iter_mut().zip(rows.into_batches()) {
                writer.write(&batch)?;
            }
        }
        chunk_start = chunk_end + 1;
    }
    for (table, writer) in tables.iter().zip(writers) {
        writer.into_inner()?.sync_all()?; // on disk before the manifest lists it
        let folder = dir.join(table);
        fs::rename(
            folder.join(format!(".{name}.tmp")),
            folder.join(format!("{name}.parquet")),
        )?;
    }
    Ok(Range {
        start,
        end,
        end_hash: previous.context("empty range")?,
    })
}

/// Replace the small files of each finished period with one file per table.
fn merge_finished_periods(
    rest: &Rest,
    dir: &Path,
    ranges: &mut Vec<Range>,
    network: Network,
    witness: bool,
) -> Result<()> {
    let finished = |period: u32| ranges.iter().any(|r| r.end == period * PERIOD + PERIOD - 1);
    let mut periods: Vec<u32> = ranges.iter().map(|r| r.start / PERIOD).collect();
    periods.dedup();
    let split: Vec<u32> = periods
        .into_iter()
        .filter(|&p| finished(p) && ranges.iter().filter(|r| r.start / PERIOD == p).count() > 1)
        .collect();
    for period in split {
        let parts: Vec<Range> = ranges
            .iter()
            .filter(|r| r.start / PERIOD == period)
            .cloned()
            .collect();
        let (start, end) = (period * PERIOD, period * PERIOD + PERIOD - 1);
        let previous = ranges
            .iter()
            .find(|r| r.end + 1 == start)
            .map(|r| r.end_hash);
        let merged = export(rest, dir, start, end, previous, network, witness)?;
        ranges.retain(|r| r.start / PERIOD != period);
        ranges.push(merged);
        ranges.sort_by_key(|r| r.start);
        save_manifest(dir, ranges, network)?;
        for part in parts {
            delete_files(dir, part.start, part.end)?;
        }
        eprintln!("Merged blocks {start}-{end} into one file per table.");
    }
    Ok(())
}

/// Delete ranges whose last block is no longer on the best chain.
fn drop_reorganized(
    rest: &Rest,
    dir: &Path,
    ranges: &mut Vec<Range>,
    network: Network,
) -> Result<()> {
    while let Some(last) = ranges.last() {
        // Errors are passed up: only the node's answer can prove a reorganization.
        if rest.hash(last.end)? == Some(last.end_hash) {
            return Ok(());
        }
        eprintln!(
            "Blocks {}-{} left the best chain; exporting them again.",
            last.start, last.end
        );
        delete_files(dir, last.start, last.end)?;
        ranges.pop();
        save_manifest(dir, ranges, network)?;
    }
    Ok(())
}

/// Files not in the manifest: left over from an interrupted export or merge.
fn remove_strays(dir: &Path, ranges: &[Range]) -> Result<()> {
    let known: Vec<String> = ranges
        .iter()
        .map(|r| format!("{}.parquet", file_name(r.start, r.end)))
        .collect();
    for table in all_tables(dir) {
        for entry in fs::read_dir(dir.join(table))? {
            let path = entry?.path();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if !known.contains(&name) {
                fs::remove_file(&path)?;
            }
        }
    }
    Ok(())
}

fn delete_files(dir: &Path, start: u32, end: u32) -> Result<()> {
    for table in all_tables(dir) {
        let path = dir
            .join(table)
            .join(format!("{}.parquet", file_name(start, end)));
        if path.exists() {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// The four tables, and the witness table if it was ever written here.
fn all_tables(dir: &Path) -> Vec<&'static str> {
    table_names(dir.join(WITNESSES).is_dir())
}

fn file_name(start: u32, end: u32) -> String {
    format!("{start:07}-{end:07}")
}

fn load_manifest(dir: &Path, network: Network) -> Result<Vec<Range>> {
    let path = dir.join("manifest.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let manifest: Value = serde_json::from_slice(&fs::read(&path)?)?;
    if manifest["network"] != network.to_core_arg() {
        bail!(
            "{} holds data from {}, not {}",
            dir.display(),
            manifest["network"],
            network
        );
    }
    let bad = || format!("bad manifest: {}", path.display());
    manifest["ranges"]
        .as_array()
        .with_context(bad)?
        .iter()
        .map(|r| {
            Ok(Range {
                start: r["start"].as_u64().with_context(bad)? as u32,
                end: r["end"].as_u64().with_context(bad)? as u32,
                end_hash: r["end_hash"].as_str().with_context(bad)?.parse()?,
            })
        })
        .collect()
}

fn save_manifest(dir: &Path, ranges: &[Range], network: Network) -> Result<()> {
    let manifest = json!({
        "network": network.to_core_arg(),
        "ranges": ranges.iter().map(|r| json!({
            "start": r.start, "end": r.end, "end_hash": r.end_hash.to_string(),
        })).collect::<Vec<_>>(),
    });
    let temporary = dir.join(".manifest.json.tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(&manifest)?)?;
    File::open(&temporary)?.sync_all()?;
    fs::rename(temporary, dir.join("manifest.json"))?;
    Ok(())
}

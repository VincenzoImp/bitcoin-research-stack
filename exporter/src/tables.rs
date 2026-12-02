//! The four tables, built column by column from blocks and the outputs they spend.

use std::sync::Arc;

use arrow::array::{
    ArrayRef, BinaryArray, BinaryBuilder, BooleanArray, FixedSizeBinaryBuilder, Int32Array,
    Int64Array, ListBuilder, RecordBatch, StringArray, TimestampMicrosecondArray, UInt32Array,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef, TimeUnit};
use bitcoin::hashes::Hash;
use bitcoin::{Address, Block, Network, Script, TxOut};
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::properties::WriterProperties;

pub const TABLES: [&str; 4] = ["blocks", "transactions", "inputs", "outputs"];
/// Optional fifth table: the witness items of each input, about 200 GB more on mainnet.
pub const WITNESSES: &str = "witnesses";

/// The tables written, in order.
pub fn table_names(witness: bool) -> Vec<&'static str> {
    let mut names = TABLES.to_vec();
    if witness {
        names.push(WITNESSES);
    }
    names
}

/// Hashes as shown by explorers and RPC (reversed byte order), so hex(txid) matches.
fn display<H: Hash<Bytes = [u8; 32]>>(hash: H) -> [u8; 32] {
    let mut bytes = hash.to_byte_array();
    bytes.reverse();
    bytes
}

fn script_type(script: &Script) -> &'static str {
    if script.is_p2pkh() {
        "p2pkh"
    } else if script.is_p2wpkh() {
        "p2wpkh"
    } else if script.is_p2tr() {
        "p2tr"
    } else if script.is_p2sh() {
        "p2sh"
    } else if script.is_p2wsh() {
        "p2wsh"
    } else if script.as_bytes() == [0x51, 0x02, 0x4e, 0x73] {
        "p2a"
    } else if script.is_op_return() {
        "op_return"
    } else if script.is_p2pk() {
        "p2pk"
    } else if script.is_multisig() {
        "multisig"
    } else if script.is_witness_program() {
        "witness_unknown"
    } else {
        "nonstandard"
    }
}

fn address(script: &Script, network: Network) -> Option<String> {
    Address::from_script(script, network)
        .ok()
        .map(|a| a.to_string())
}

fn subsidy(height: u32) -> i64 {
    let halvings = height / 210_000;
    if halvings >= 64 {
        0
    } else {
        (50 * 100_000_000i64) >> halvings
    }
}

/// Rows of all four tables for a range of blocks.
#[derive(Default)]
pub struct Rows {
    // blocks
    b_height: Vec<u32>,
    b_hash: Vec<[u8; 32]>,
    b_prev_hash: Vec<[u8; 32]>,
    b_time: Vec<i64>,
    b_version: Vec<i32>,
    b_bits: Vec<u32>,
    b_nonce: Vec<u32>,
    b_size: Vec<u32>,
    b_weight: Vec<u32>,
    b_tx_count: Vec<u32>,
    b_fees: Vec<i64>,
    b_subsidy: Vec<i64>,
    b_coinbase: Vec<Vec<u8>>,
    // transactions
    t_height: Vec<u32>,
    t_index: Vec<u32>,
    t_txid: Vec<[u8; 32]>,
    t_version: Vec<i32>,
    t_locktime: Vec<u32>,
    t_size: Vec<u32>,
    t_vsize: Vec<u32>,
    t_weight: Vec<u32>,
    t_coinbase: Vec<bool>,
    t_segwit: Vec<bool>,
    t_inputs: Vec<u32>,
    t_outputs: Vec<u32>,
    t_input_value: Vec<Option<i64>>,
    t_output_value: Vec<i64>,
    t_fee: Vec<Option<i64>>,
    // inputs (coinbase inputs are in blocks.coinbase_script)
    i_height: Vec<u32>,
    i_txid: Vec<[u8; 32]>,
    i_vin: Vec<u32>,
    i_prev_txid: Vec<[u8; 32]>,
    i_prev_vout: Vec<u32>,
    i_prev_value: Vec<i64>,
    i_prev_type: Vec<&'static str>,
    i_prev_address: Vec<Option<String>>,
    i_sequence: Vec<u32>,
    i_script_sig_size: Vec<u32>,
    i_witness_items: Vec<u32>,
    i_witness_size: Vec<u32>,
    // outputs
    o_height: Vec<u32>,
    o_txid: Vec<[u8; 32]>,
    o_vout: Vec<u32>,
    o_value: Vec<i64>,
    o_type: Vec<&'static str>,
    o_address: Vec<Option<String>>,
    o_script: Vec<Vec<u8>>,
    // witnesses (only with the option)
    witness: bool,
    w_height: Vec<u32>,
    w_txid: Vec<[u8; 32]>,
    w_vin: Vec<u32>,
    w_items: Vec<Vec<Vec<u8>>>,
}

impl Rows {
    pub fn from_block(
        height: u32,
        block: &Block,
        spent: &[Vec<TxOut>],
        network: Network,
        witness: bool,
    ) -> Self {
        let mut rows = Rows {
            witness,
            ..Rows::default()
        };
        let mut block_fees = 0;
        for (index, tx) in block.txdata.iter().enumerate() {
            let txid = display(tx.compute_txid());
            let coinbase = tx.is_coinbase();
            let prevouts: &[TxOut] = if coinbase { &[] } else { &spent[index] };
            let output_value: i64 = tx.output.iter().map(|o| o.value.to_sat() as i64).sum();
            let input_value: i64 = prevouts.iter().map(|o| o.value.to_sat() as i64).sum();
            if !coinbase {
                block_fees += input_value - output_value;
            }
            rows.t_height.push(height);
            rows.t_index.push(index as u32);
            rows.t_txid.push(txid);
            rows.t_version.push(tx.version.0);
            rows.t_locktime.push(tx.lock_time.to_consensus_u32());
            rows.t_size.push(tx.total_size() as u32);
            rows.t_vsize.push(tx.vsize() as u32);
            rows.t_weight.push(tx.weight().to_wu() as u32);
            rows.t_coinbase.push(coinbase);
            rows.t_segwit
                .push(tx.input.iter().any(|i| !i.witness.is_empty()));
            rows.t_inputs.push(tx.input.len() as u32);
            rows.t_outputs.push(tx.output.len() as u32);
            rows.t_input_value.push((!coinbase).then_some(input_value));
            rows.t_output_value.push(output_value);
            rows.t_fee
                .push((!coinbase).then_some(input_value - output_value));

            for (vin, (input, prevout)) in tx.input.iter().zip(prevouts).enumerate() {
                rows.i_height.push(height);
                rows.i_txid.push(txid);
                rows.i_vin.push(vin as u32);
                rows.i_prev_txid.push(display(input.previous_output.txid));
                rows.i_prev_vout.push(input.previous_output.vout);
                rows.i_prev_value.push(prevout.value.to_sat() as i64);
                rows.i_prev_type.push(script_type(&prevout.script_pubkey));
                rows.i_prev_address
                    .push(address(&prevout.script_pubkey, network));
                rows.i_sequence.push(input.sequence.0);
                rows.i_script_sig_size.push(input.script_sig.len() as u32);
                rows.i_witness_items.push(input.witness.len() as u32);
                rows.i_witness_size
                    .push(input.witness.iter().map(|w| w.len()).sum::<usize>() as u32);
                if witness && !input.witness.is_empty() {
                    rows.w_height.push(height);
                    rows.w_txid.push(txid);
                    rows.w_vin.push(vin as u32);
                    rows.w_items
                        .push(input.witness.iter().map(|w| w.to_vec()).collect());
                }
            }
            for (vout, output) in tx.output.iter().enumerate() {
                rows.o_height.push(height);
                rows.o_txid.push(txid);
                rows.o_vout.push(vout as u32);
                rows.o_value.push(output.value.to_sat() as i64);
                rows.o_type.push(script_type(&output.script_pubkey));
                rows.o_address.push(address(&output.script_pubkey, network));
                rows.o_script.push(output.script_pubkey.to_bytes());
            }
        }
        let header = &block.header;
        rows.b_height.push(height);
        rows.b_hash.push(display(block.block_hash()));
        rows.b_prev_hash.push(display(header.prev_blockhash));
        rows.b_time.push(header.time as i64 * 1_000_000); // Parquet has no seconds unit
        rows.b_version.push(header.version.to_consensus());
        rows.b_bits.push(header.bits.to_consensus());
        rows.b_nonce.push(header.nonce);
        rows.b_size.push(block.total_size() as u32);
        rows.b_weight.push(block.weight().to_wu() as u32);
        rows.b_tx_count.push(block.txdata.len() as u32);
        rows.b_fees.push(block_fees);
        rows.b_subsidy.push(subsidy(height));
        rows.b_coinbase
            .push(block.txdata[0].input[0].script_sig.to_bytes());
        rows
    }

    /// One record batch per table, in the order of TABLES.
    pub fn into_batches(self) -> Vec<RecordBatch> {
        let s = schemas(self.witness);
        let mut batches = vec![
            batch(
                &s[0],
                vec![
                    u32s(self.b_height),
                    hashes(self.b_hash),
                    hashes(self.b_prev_hash),
                    Arc::new(TimestampMicrosecondArray::from(self.b_time).with_timezone("UTC")),
                    Arc::new(Int32Array::from(self.b_version)),
                    u32s(self.b_bits),
                    u32s(self.b_nonce),
                    u32s(self.b_size),
                    u32s(self.b_weight),
                    u32s(self.b_tx_count),
                    i64s(self.b_fees),
                    i64s(self.b_subsidy),
                    bytes(self.b_coinbase),
                ],
            ),
            batch(
                &s[1],
                vec![
                    u32s(self.t_height),
                    u32s(self.t_index),
                    hashes(self.t_txid),
                    Arc::new(Int32Array::from(self.t_version)),
                    u32s(self.t_locktime),
                    u32s(self.t_size),
                    u32s(self.t_vsize),
                    u32s(self.t_weight),
                    Arc::new(BooleanArray::from(self.t_coinbase)),
                    Arc::new(BooleanArray::from(self.t_segwit)),
                    u32s(self.t_inputs),
                    u32s(self.t_outputs),
                    Arc::new(Int64Array::from(self.t_input_value)),
                    i64s(self.t_output_value),
                    Arc::new(Int64Array::from(self.t_fee)),
                ],
            ),
            batch(
                &s[2],
                vec![
                    u32s(self.i_height),
                    hashes(self.i_txid),
                    u32s(self.i_vin),
                    hashes(self.i_prev_txid),
                    u32s(self.i_prev_vout),
                    i64s(self.i_prev_value),
                    Arc::new(StringArray::from(self.i_prev_type)),
                    Arc::new(StringArray::from(self.i_prev_address)),
                    u32s(self.i_sequence),
                    u32s(self.i_script_sig_size),
                    u32s(self.i_witness_items),
                    u32s(self.i_witness_size),
                ],
            ),
            batch(
                &s[3],
                vec![
                    u32s(self.o_height),
                    hashes(self.o_txid),
                    u32s(self.o_vout),
                    i64s(self.o_value),
                    Arc::new(StringArray::from(self.o_type)),
                    Arc::new(StringArray::from(self.o_address)),
                    bytes(self.o_script),
                ],
            ),
        ];
        if self.witness {
            let mut items = ListBuilder::new(BinaryBuilder::new());
            for input in self.w_items {
                for item in input {
                    items.values().append_value(item);
                }
                items.append(true);
            }
            batches.push(batch(
                &s[4],
                vec![
                    u32s(self.w_height),
                    hashes(self.w_txid),
                    u32s(self.w_vin),
                    Arc::new(items.finish()),
                ],
            ));
        }
        batches
    }
}

/// ZSTD-compressed Parquet, shared by every file this tool writes.
pub fn writer_properties() -> WriterProperties {
    WriterProperties::builder()
        .set_compression(Compression::ZSTD(
            ZstdLevel::try_new(3).expect("valid level"),
        ))
        .build()
}

pub fn schemas(witness: bool) -> Vec<SchemaRef> {
    use DataType::*;
    let hash = || FixedSizeBinary(32);
    let field = |name: &str, kind: DataType, nullable: bool| Field::new(name, kind, nullable);
    let time = Timestamp(TimeUnit::Microsecond, Some("UTC".into()));
    [
        vec![
            field("height", UInt32, false),
            field("hash", hash(), false),
            field("prev_hash", hash(), false),
            field("time", time, false),
            field("version", Int32, false),
            field("bits", UInt32, false),
            field("nonce", UInt32, false),
            field("size", UInt32, false),
            field("weight", UInt32, false),
            field("tx_count", UInt32, false),
            field("fees", Int64, false),
            field("subsidy", Int64, false),
            field("coinbase_script", Binary, false),
        ],
        vec![
            field("height", UInt32, false),
            field("tx_index", UInt32, false),
            field("txid", hash(), false),
            field("version", Int32, false),
            field("locktime", UInt32, false),
            field("size", UInt32, false),
            field("vsize", UInt32, false),
            field("weight", UInt32, false),
            field("is_coinbase", Boolean, false),
            field("is_segwit", Boolean, false),
            field("input_count", UInt32, false),
            field("output_count", UInt32, false),
            field("input_value", Int64, true),
            field("output_value", Int64, false),
            field("fee", Int64, true),
        ],
        vec![
            field("height", UInt32, false),
            field("txid", hash(), false),
            field("vin", UInt32, false),
            field("prev_txid", hash(), false),
            field("prev_vout", UInt32, false),
            field("prev_value", Int64, false),
            field("prev_script_type", Utf8, false),
            field("prev_address", Utf8, true),
            field("sequence", UInt32, false),
            field("script_sig_size", UInt32, false),
            field("witness_items", UInt32, false),
            field("witness_size", UInt32, false),
        ],
        vec![
            field("height", UInt32, false),
            field("txid", hash(), false),
            field("vout", UInt32, false),
            field("value", Int64, false),
            field("script_type", Utf8, false),
            field("address", Utf8, true),
            field("script_pubkey", Binary, false),
        ],
        vec![
            field("height", UInt32, false),
            field("txid", hash(), false),
            field("vin", UInt32, false),
            field(
                "items",
                List(Arc::new(Field::new("item", Binary, true))),
                false,
            ),
        ],
    ]
    .into_iter()
    .take(if witness { 5 } else { 4 })
    .map(|fields| Arc::new(Schema::new(fields)))
    .collect()
}

fn batch(schema: &SchemaRef, columns: Vec<ArrayRef>) -> RecordBatch {
    RecordBatch::try_new(schema.clone(), columns).expect("columns match the schema")
}

fn u32s(values: Vec<u32>) -> ArrayRef {
    Arc::new(UInt32Array::from(values))
}

fn i64s(values: Vec<i64>) -> ArrayRef {
    Arc::new(Int64Array::from(values))
}

fn hashes(values: Vec<[u8; 32]>) -> ArrayRef {
    let mut builder = FixedSizeBinaryBuilder::with_capacity(values.len(), 32);
    for value in values {
        builder.append_value(value).expect("32-byte hashes");
    }
    Arc::new(builder.finish())
}

fn bytes(values: Vec<Vec<u8>>) -> ArrayRef {
    Arc::new(BinaryArray::from_iter_values(values))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitcoin::blockdata::constants::genesis_block;

    #[test]
    fn genesis_block_rows() {
        let block = genesis_block(Network::Bitcoin);
        let [blocks, transactions, inputs, outputs] =
            &Rows::from_block(0, &block, &[vec![]], Network::Bitcoin, false).into_batches()[..]
        else {
            panic!()
        };
        assert_eq!((blocks.num_rows(), transactions.num_rows()), (1, 1));
        assert_eq!((inputs.num_rows(), outputs.num_rows()), (0, 1));
        let hash = blocks
            .column(1)
            .as_any()
            .downcast_ref::<arrow::array::FixedSizeBinaryArray>();
        let hex: String = hash
            .unwrap()
            .value(0)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex,
            "000000000019d6689c085ae165831e934ff763ae46a2a6c172b3f1b60a8ce26f"
        );
        let value = outputs
            .column(3)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap();
        assert_eq!(value.value(0), 50 * 100_000_000);
        let kind = outputs
            .column(4)
            .as_any()
            .downcast_ref::<StringArray>()
            .unwrap();
        assert_eq!(kind.value(0), "p2pk");
    }

    #[test]
    fn witness_rows() {
        use bitcoin::{OutPoint, Sequence, Transaction, TxIn, Witness, absolute, transaction};
        let mut block = genesis_block(Network::Regtest);
        let spender = Transaction {
            version: transaction::Version::TWO,
            lock_time: absolute::LockTime::ZERO,
            input: vec![TxIn {
                previous_output: OutPoint::new(block.txdata[0].compute_txid(), 0),
                script_sig: bitcoin::ScriptBuf::new(),
                sequence: Sequence::MAX,
                witness: Witness::from_slice(&[vec![1u8, 2], vec![3]]),
            }],
            output: vec![],
        };
        block.txdata.push(spender);
        let spent = [vec![], vec![block.txdata[0].output[0].clone()]];
        let batches = Rows::from_block(1, &block, &spent, Network::Regtest, true).into_batches();
        assert_eq!(batches.len(), 5);
        let items = batches[4]
            .column(3)
            .as_any()
            .downcast_ref::<arrow::array::ListArray>()
            .unwrap();
        assert_eq!(items.value_length(0), 2);
        assert_eq!(
            Rows::from_block(1, &block, &spent, Network::Regtest, false)
                .into_batches()
                .len(),
            4
        );
    }

    #[test]
    fn subsidy_halves() {
        assert_eq!(subsidy(0), 5_000_000_000);
        assert_eq!(subsidy(210_000), 2_500_000_000);
        assert_eq!(subsidy(840_000), 312_500_000);
        assert_eq!(subsidy(64 * 210_000), 0);
    }

    #[test]
    fn script_types() {
        let p2a = bitcoin::ScriptBuf::from_bytes(vec![0x51, 0x02, 0x4e, 0x73]);
        assert_eq!(script_type(&p2a), "p2a");
        let op_return = bitcoin::ScriptBuf::new_op_return([1u8, 2, 3]);
        assert_eq!(script_type(&op_return), "op_return");
    }
}

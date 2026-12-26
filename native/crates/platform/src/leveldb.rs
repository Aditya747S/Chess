//! Minimal, bounded, version-tolerant reader for Chromium/WebView2 LevelDB
//! storage files (`.log` write-ahead logs and `.ldb`/`.sst` tables).
//!
//! Only what the legacy WebView2 localStorage/sessionStorage profile needs is
//! implemented: WAL physical records with CRC32C, WriteBatch decoding with
//! per-entry sequence numbers, SSTable footer/index/data blocks (raw and Snappy
//! compressed), and merge-by-highest-sequence semantics including tombstones.
//! Corrupt records/blocks are skipped rather than aborting the whole profile.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::OnceLock;

pub(crate) const MAX_RAW_ENTRIES: usize = 200_000;
pub(crate) const MAX_RAW_BYTES: usize = 64 * 1024 * 1024;
const MAX_RECORD_BYTES: usize = 16 * 1024 * 1024;
const MAX_BLOCK_BYTES: usize = 16 * 1024 * 1024;
const MAX_FRAGMENTS: usize = 16 * 1024 * 1024;
const LOG_BLOCK_SIZE: usize = 32 * 1024;
const FOOTER_SIZE: usize = 48;
// LevelDB kTableMagicNumber (0xdb4775248b80fb57) in little-endian byte order.
const TABLE_MAGIC: [u8; 8] = [0x57, 0xfb, 0x80, 0x8b, 0x24, 0x75, 0x47, 0xdb];

#[derive(Default)]
pub(crate) struct LatestEntries {
    map: BTreeMap<Vec<u8>, (u64, Option<Vec<u8>>)>,
    bytes: usize,
    pub(crate) truncated: bool,
}

impl LatestEntries {
    pub(crate) fn insert(&mut self, key: Vec<u8>, seq: u64, value: Option<Vec<u8>>) {
        let new_value_len = value.as_ref().map_or(0, Vec::len);
        let key_len = key.len();
        if let Some((old_seq, old_val_len)) = self
            .map
            .get(&key)
            .map(|(seq, val)| (*seq, val.as_ref().map_or(0, Vec::len)))
        {
            if seq < old_seq {
                return;
            }
            let next_bytes = self.bytes.saturating_sub(old_val_len) + new_value_len;
            if next_bytes > MAX_RAW_BYTES {
                self.truncated = true;
                return;
            }
            self.bytes = next_bytes;
            self.map.insert(key, (seq, value));
        } else {
            if self.map.len() >= MAX_RAW_ENTRIES
                || self.bytes + key_len + new_value_len > MAX_RAW_BYTES
            {
                self.truncated = true;
                return;
            }
            self.bytes += key_len + new_value_len;
            self.map.insert(key, (seq, value));
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    pub(crate) fn into_latest(self) -> BTreeMap<Vec<u8>, Option<Vec<u8>>> {
        self.map
            .into_iter()
            .map(|(key, (_seq, value))| (key, value))
            .collect()
    }
}

pub(crate) fn crc32c_masked(data: &[u8]) -> u32 {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut crc = index as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0x82f6_3b78
                } else {
                    crc >> 1
                };
            }
            *slot = crc;
        }
        table
    });
    let mut crc = !0u32;
    for &byte in data {
        let index = ((crc ^ u32::from(byte)) & 0xff) as usize;
        crc = (crc >> 8) ^ table[index];
    }
    let crc = !crc;
    ((crc >> 15) | (crc << 17)).wrapping_add(0xa282_ead8)
}

fn read_varint32(data: &[u8]) -> Option<(u32, usize)> {
    let mut result = 0u32;
    let mut shift = 0u32;
    for (index, &byte) in data.iter().enumerate().take(5) {
        if shift == 28 && byte > 0x0f {
            return None;
        }
        result |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some((result, index + 1));
        }
        shift += 7;
    }
    None
}

fn read_varint64(data: &[u8]) -> Option<(u64, usize)> {
    let mut result = 0u64;
    let mut shift = 0u32;
    for (index, &byte) in data.iter().enumerate().take(10) {
        if shift == 63 && byte > 0x01 {
            return None;
        }
        result |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some((result, index + 1));
        }
        shift += 7;
    }
    None
}

fn read_block_handle(data: &[u8]) -> Option<(u64, u64, usize)> {
    let (offset, used) = read_varint64(data)?;
    let (size, used2) = read_varint64(&data[used..])?;
    Some((offset, size, used + used2))
}

fn process_wal_record(data: &[u8], out: &mut LatestEntries) -> bool {
    if data.len() < 12 {
        return false;
    }
    let seq = u64::from_le_bytes(data[0..8].try_into().unwrap_or([0; 8]));
    let count = u32::from_le_bytes(data[8..12].try_into().unwrap_or([0; 4]));
    if count as usize > data.len() / 2 + 1 {
        return false;
    }
    let mut pos = 12usize;
    let mut parsed = false;
    for index in 0..count {
        if pos >= data.len() {
            break;
        }
        let tag = data[pos];
        pos += 1;
        let Some((key_len, used)) = read_varint32(&data[pos..]) else {
            break;
        };
        pos += used;
        let key_len = key_len as usize;
        if key_len > data.len().saturating_sub(pos) {
            break;
        }
        let key = data[pos..pos + key_len].to_vec();
        pos += key_len;
        let entry_seq = seq.wrapping_add(u64::from(index));
        match tag {
            0 => {
                out.insert(key, entry_seq, None);
                parsed = true;
            }
            1 => {
                let Some((value_len, used)) = read_varint32(&data[pos..]) else {
                    break;
                };
                pos += used;
                let value_len = value_len as usize;
                if value_len > data.len().saturating_sub(pos) {
                    break;
                }
                let value = data[pos..pos + value_len].to_vec();
                pos += value_len;
                out.insert(key, entry_seq, Some(value));
                parsed = true;
            }
            _ => break,
        }
    }
    parsed
}

fn read_up_to(file: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0usize;
    while filled < buffer.len() {
        let read = file.read(&mut buffer[filled..])?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    Ok(filled)
}

/// Parses a LevelDB `.log` file. Returns the number of WriteBatch records
/// decoded; corrupt/truncated records are skipped without error.
pub(crate) fn parse_log_file(path: &Path, out: &mut LatestEntries) -> io::Result<usize> {
    let mut file = File::open(path)?;
    let mut block = vec![0u8; LOG_BLOCK_SIZE];
    let mut fragments: Vec<u8> = Vec::new();
    let mut parsed = 0usize;
    loop {
        let read = read_up_to(&mut file, &mut block)?;
        if read == 0 {
            break;
        }
        let mut pos = 0usize;
        while pos + 7 <= read {
            let crc = u32::from_le_bytes(block[pos..pos + 4].try_into().unwrap_or([0; 4]));
            let length =
                u16::from_le_bytes(block[pos + 4..pos + 6].try_into().unwrap_or([0; 2])) as usize;
            let record_type = block[pos + 6];
            if record_type == 0 {
                // Zero-filled padding to the end of the 32 KiB block.
                break;
            }
            let data_start = pos + 7;
            let Some(data_end) = data_start.checked_add(length) else {
                break;
            };
            if data_end > read {
                break;
            }
            let data = &block[data_start..data_end];
            let actual_crc = crc32c_masked(&block[pos + 6..data_end]);
            if actual_crc != crc {
                fragments.clear();
                pos = data_end;
                continue;
            }
            match record_type {
                1 => {
                    fragments.clear();
                    if process_wal_record(data, out) {
                        parsed += 1;
                    }
                }
                2 => {
                    fragments.clear();
                    if data.len() <= MAX_FRAGMENTS {
                        fragments.extend_from_slice(data);
                    }
                }
                3 => {
                    if !fragments.is_empty() && fragments.len() + data.len() <= MAX_FRAGMENTS {
                        fragments.extend_from_slice(data);
                    } else {
                        fragments.clear();
                    }
                }
                4 => {
                    if !fragments.is_empty() && fragments.len() + data.len() <= MAX_FRAGMENTS {
                        fragments.extend_from_slice(data);
                        if process_wal_record(&fragments, out) {
                            parsed += 1;
                        }
                    }
                    fragments.clear();
                }
                _ => fragments.clear(),
            }
            pos = data_end;
        }
        if read < LOG_BLOCK_SIZE {
            break;
        }
    }
    Ok(parsed)
}

fn snappy_decompress(input: &[u8], max_output: usize) -> Option<Vec<u8>> {
    let (declared_len, mut pos) = read_varint32(input)?;
    let declared_len = declared_len as usize;
    if declared_len > max_output {
        return None;
    }
    let mut out = Vec::with_capacity(declared_len.min(64 * 1024));
    while pos < input.len() {
        let tag = input[pos];
        pos += 1;
        let kind = tag & 0x03;
        if kind == 0 {
            let mut len = (tag >> 2) as usize;
            if len < 60 {
                len += 1;
            } else {
                let extra = len - 59;
                if extra > 4 || pos + extra > input.len() {
                    return None;
                }
                let mut raw_len = 0usize;
                for i in 0..extra {
                    raw_len |= (input[pos + i] as usize) << (8 * i);
                }
                pos += extra;
                len = raw_len.checked_add(1)?;
            }
            if pos + len > input.len() || out.len() + len > max_output {
                return None;
            }
            out.extend_from_slice(&input[pos..pos + len]);
            pos += len;
            continue;
        }
        let (copy_len, offset) = match kind {
            1 => {
                if pos >= input.len() {
                    return None;
                }
                let len = 4 + ((tag >> 2) & 0x07) as usize;
                let offset = (((tag >> 5) as usize) << 8) | input[pos] as usize;
                pos += 1;
                (len, offset)
            }
            2 => {
                if pos + 2 > input.len() {
                    return None;
                }
                let len = 1 + (tag >> 2) as usize;
                let offset = u16::from_le_bytes([input[pos], input[pos + 1]]) as usize;
                pos += 2;
                (len, offset)
            }
            3 => {
                if pos + 4 > input.len() {
                    return None;
                }
                let len = 1 + (tag >> 2) as usize;
                let offset =
                    u32::from_le_bytes([input[pos], input[pos + 1], input[pos + 2], input[pos + 3]])
                        as usize;
                pos += 4;
                (len, offset)
            }
            _ => return None,
        };
        if offset == 0 || offset > out.len() || out.len() + copy_len > max_output {
            return None;
        }
        for _ in 0..copy_len {
            let byte = out[out.len() - offset];
            out.push(byte);
        }
    }
    if out.len() != declared_len {
        return None;
    }
    Some(out)
}

fn parse_block_entries(block: &[u8]) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
    if block.len() < 4 {
        return None;
    }
    let num_restarts =
        u32::from_le_bytes(block[block.len() - 4..].try_into().ok()?) as usize;
    let trailer = 4usize.checked_add(num_restarts.checked_mul(4)?)?;
    if trailer > block.len() {
        return None;
    }
    let data_end = block.len() - trailer;
    let mut entries = Vec::new();
    let mut pos = 0usize;
    let mut prev_key: Vec<u8> = Vec::new();
    while pos < data_end {
        if entries.len() >= MAX_RAW_ENTRIES {
            break;
        }
        let (shared, used) = read_varint32(&block[pos..data_end])?;
        pos += used;
        let (non_shared, used) = read_varint32(&block[pos..data_end])?;
        pos += used;
        let (value_len, used) = read_varint32(&block[pos..data_end])?;
        pos += used;
        let shared = shared as usize;
        let non_shared = non_shared as usize;
        let value_len = value_len as usize;
        if shared > prev_key.len() {
            return None;
        }
        let key_end = pos.checked_add(non_shared)?;
        let value_end = key_end.checked_add(value_len)?;
        if value_end > data_end {
            return None;
        }
        let mut key = Vec::with_capacity(shared + non_shared);
        key.extend_from_slice(&prev_key[..shared]);
        key.extend_from_slice(&block[pos..key_end]);
        let value = block[key_end..value_end].to_vec();
        prev_key = key.clone();
        entries.push((key, value));
        pos = value_end;
    }
    Some(entries)
}

fn read_leveldb_block(
    file: &mut File,
    offset: u64,
    size: u64,
    file_len: u64,
) -> Option<Vec<u8>> {
    if size == 0 || size > MAX_BLOCK_BYTES as u64 {
        return None;
    }
    let end = offset.checked_add(size)?;
    if end >= file_len {
        // The compression-type byte lives immediately after block contents.
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut compressed = vec![0u8; size as usize];
    file.read_exact(&mut compressed).ok()?;
    let mut compression = [0u8; 1];
    file.read_exact(&mut compression).ok()?;
    match compression[0] {
        0 => Some(compressed),
        1 => snappy_decompress(&compressed, MAX_BLOCK_BYTES),
        _ => None,
    }
}

/// Parses a LevelDB `.ldb`/`.sst` table. Returns the number of table entries
/// visited; corrupt blocks are skipped.
pub(crate) fn parse_table_file(path: &Path, out: &mut LatestEntries) -> io::Result<usize> {
    let mut file = File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len < FOOTER_SIZE as u64 {
        return Ok(0);
    }
    file.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
    let mut footer = [0u8; FOOTER_SIZE];
    file.read_exact(&mut footer)?;
    if footer[40..48] != TABLE_MAGIC[..] {
        return Ok(0);
    }
    let Some((_meta_offset, _meta_size, used)) = read_block_handle(&footer) else {
        return Ok(0);
    };
    let Some((index_offset, index_size, _)) = read_block_handle(&footer[used..]) else {
        return Ok(0);
    };
    let Some(index_bytes) =
        read_leveldb_block(&mut file, index_offset, index_size, file_len)
    else {
        return Ok(0);
    };
    let Some(index_entries) = parse_block_entries(&index_bytes) else {
        return Ok(0);
    };
    let mut visited = 0usize;
    for (_separator, handle) in index_entries {
        let Some((offset, size, _)) = read_block_handle(&handle) else {
            continue;
        };
        let Some(block_bytes) = read_leveldb_block(&mut file, offset, size, file_len) else {
            continue;
        };
        let Some(entries) = parse_block_entries(&block_bytes) else {
            continue;
        };
        for (internal_key, value) in entries {
            if internal_key.len() < 8 {
                continue;
            }
            let trailer = u64::from_le_bytes(
                internal_key[internal_key.len() - 8..]
                    .try_into()
                    .unwrap_or([0; 8]),
            );
            let value_type = (trailer & 0xff) as u8;
            let seq = trailer >> 8;
            let user_key = internal_key[..internal_key.len() - 8].to_vec();
            match value_type {
                0 => out.insert(user_key, seq, None),
                1 => out.insert(user_key, seq, Some(value)),
                _ => {}
            }
            visited += 1;
        }
    }
    Ok(visited)
}

/// Parses one LevelDB data file based on its extension.
pub(crate) fn parse_file(path: &Path, out: &mut LatestEntries) -> io::Result<usize> {
    let lower = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if lower.ends_with(".log") {
        parse_log_file(path, out)
    } else if lower.ends_with(".ldb") || lower.ends_with(".sst") {
        parse_table_file(path, out)
    } else {
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn varint32(mut value: u32, out: &mut Vec<u8>) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn varint64(mut value: u64, out: &mut Vec<u8>) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn wal_batch(seq: u64, entries: &[(&[u8], Option<&[u8]>)]) -> Vec<u8> {
        let mut batch = Vec::new();
        batch.extend_from_slice(&seq.to_le_bytes());
        batch.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (key, value) in entries {
            batch.push(if value.is_some() { 1 } else { 0 });
            varint32(key.len() as u32, &mut batch);
            batch.extend_from_slice(key);
            if let Some(value) = value {
                varint32(value.len() as u32, &mut batch);
                batch.extend_from_slice(value);
            }
        }
        batch
    }

    fn wal_record(record_type: u8, data: &[u8]) -> Vec<u8> {
        let mut body = vec![record_type];
        body.extend_from_slice(data);
        let crc = crc32c_masked(&body);
        let mut out = Vec::new();
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u16).to_le_bytes());
        out.push(record_type);
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn crc32c_matches_leveldb_masked_vector() {
        // LevelDB computes CRC32C(type+data) and masks the result.
        assert_eq!(crc32c_masked(b"123456789"), 0xc78a_b0e5);
    }

    #[test]
    fn snappy_handles_literals_and_overlapping_copies() {
        // literal "ab" + copy offset 2 length 4 -> "ababab"
        let input = [6u8, 0x08, b'a', b'b', 0x01, 0x02];
        let decoded = snappy_decompress(&input, 64).unwrap();
        assert_eq!(decoded, b"ababab");
        assert!(snappy_decompress(&[10, 0x08, b'a', b'b'], 64).is_none());
    }

    #[test]
    fn parses_wal_batches_with_sequence_precedence_and_tombstones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("000003.log");
        let mut bytes = Vec::new();
        // Put a=1 at seq 1, put b=2 at seq 2, then delete a at seq 3, put a=9 at seq 4.
        bytes.extend_from_slice(&wal_record(
            1,
            &wal_batch(
                1,
                &[("a".as_bytes(), Some("1".as_bytes())), ("b".as_bytes(), Some("2".as_bytes()))],
            ),
        ));
        bytes.extend_from_slice(&wal_record(
            1,
            &wal_batch(3, &[("a".as_bytes(), None), ("a".as_bytes(), Some("9".as_bytes()))]),
        ));
        // Corrupt record followed by a valid one: corruption is skipped.
        let mut corrupt = wal_record(1, &wal_batch(10, &[("z".as_bytes(), Some("bad".as_bytes()))]));
        corrupt[0] ^= 0xff;
        bytes.extend_from_slice(&corrupt);
        bytes.extend_from_slice(&wal_record(
            1,
            &wal_batch(11, &[("c".as_bytes(), Some("3".as_bytes()))]),
        ));
        bytes.resize(LOG_BLOCK_SIZE, 0);
        fs::write(&path, &bytes).unwrap();
        let mut out = LatestEntries::default();
        let parsed = parse_log_file(&path, &mut out).unwrap();
        assert_eq!(parsed, 3);
        let latest = out.into_latest();
        assert_eq!(latest.get(b"a".as_slice()).unwrap(), &Some(b"9".to_vec()));
        assert_eq!(latest.get(b"b".as_slice()).unwrap(), &Some(b"2".to_vec()));
        assert_eq!(latest.get(b"c".as_slice()).unwrap(), &Some(b"3".to_vec()));
        assert!(!latest.contains_key(b"z".as_slice()));
    }

    #[test]
    fn parses_uncompressed_sstable_blocks_and_snappy_blocks() {
        fn block(entries: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
            let mut out = Vec::new();
            for (key, value) in entries {
                varint32(0, &mut out);
                varint32(key.len() as u32, &mut out);
                varint32(value.len() as u32, &mut out);
                out.extend_from_slice(key);
                out.extend_from_slice(value);
            }
            out.extend_from_slice(&0u32.to_le_bytes()); // one restart
            out
        }
        fn internal_key(user_key: &[u8], seq: u64) -> Vec<u8> {
            let mut key = user_key.to_vec();
            key.extend_from_slice(&((seq << 8) | 1).to_le_bytes());
            key
        }
        fn literal_block(payload: &[u8]) -> Vec<u8> {
            // Snappy literal covering the whole payload (<= 60 bytes).
            let mut out = vec![];
            varint32(payload.len() as u32, &mut out);
            out.push(((payload.len() as u8 - 1) << 2) | 0);
            out.extend_from_slice(payload);
            out
        }

        let data_block = block(&[
            (internal_key(b"k1", 1), b"v1".to_vec()),
            (internal_key(b"k2", 2), b"v2".to_vec()),
        ]);
        let compressed = literal_block(&data_block);
        let data_offset = 0u64;
        let data_size = compressed.len() as u64;

        // One index entry pointing at the data block.
        let index_key = internal_key(b"~", 0);
        let mut handle = Vec::new();
        varint64(data_offset, &mut handle);
        varint64(data_size, &mut handle);
        let index_block = block(&[(index_key, handle)]);
        let index_offset = compressed.len() as u64 + 1;
        let index_size = index_block.len() as u64;

        let mut payload = Vec::new();
        payload.extend_from_slice(&compressed);
        payload.push(1); // snappy
        payload.extend_from_slice(&index_block);
        payload.push(0); // uncompressed
        // Footer: metaindex handle (empty), index handle, padding, magic.
        let mut footer = Vec::new();
        varint64(0, &mut footer);
        varint64(0, &mut footer);
        varint64(index_offset, &mut footer);
        varint64(index_size, &mut footer);
        footer.resize(40, 0);
        footer.extend_from_slice(&TABLE_MAGIC);
        payload.extend_from_slice(&footer);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("000004.ldb");
        fs::write(&path, payload).unwrap();
        let mut out = LatestEntries::default();
        let visited = parse_table_file(&path, &mut out).unwrap();
        assert_eq!(visited, 2);
        let latest = out.into_latest();
        assert_eq!(latest.get(b"k1".as_slice()).unwrap(), &Some(b"v1".to_vec()));
        assert_eq!(latest.get(b"k2".as_slice()).unwrap(), &Some(b"v2".to_vec()));
    }
}

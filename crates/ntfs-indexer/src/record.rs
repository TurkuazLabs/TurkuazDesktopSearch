// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/record.rs
// Amac: USN V2 veri bloklarini dogrular.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Dosya ve ebeveyn kimliklerini ve ham UTF-16 adini korur.
// Bagimli Oldugu Katman: Standard Library

use std::io;

const CURSOR_BYTES: usize = 8;
const V2_HEADER_BYTES: usize = 60;
const FILE_REFERENCE_OFFSET: usize = 8;
const PARENT_REFERENCE_OFFSET: usize = 16;
const USN_OFFSET: usize = 24;
const REASON_OFFSET: usize = 40;
const ATTRIBUTES_OFFSET: usize = 52;
const NAME_LENGTH_OFFSET: usize = 56;
const NAME_OFFSET_OFFSET: usize = 58;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// Full 64-bit NTFS reference, including its sequence bits.
/// Never compare references from different volume sessions as a file identity.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FileReference(pub u64);

/// One raw metadata record. No path resolution or authorization is performed.
pub struct Record {
    pub file: FileReference,
    pub parent: FileReference,
    pub usn: i64,
    pub attributes: u32,
    /// Exact UTF-16 code units; even unpaired surrogates are preserved.
    pub name: Vec<u16>,
}

impl Record {
    pub fn is_directory(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
    }
}

/// The next enumeration cursor and records from one successful OS response.
pub struct Batch {
    pub next_cursor: u64,
    pub records: Vec<Record>,
}

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

// These readers are only called on validated fixed-size headers.
fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().expect("header"))
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("header"))
}

fn read_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().expect("header"))
}

/// Decode exactly the bytes returned by FSCTL_ENUM_USN_DATA (V2.0 only).
///
/// The initial cursor is zero. A successful page must advance its cursor.
/// Any malformed or unsupported record rejects the entire page, including
/// records decoded before the error. Zero records with progress is valid.
// @dev-id TDS-NTFS-001
// @purpose Validate all driver-provided record and filename bounds.
// @reason Avoid out-of-bounds reads and silently incomplete enumeration.
// @contract No unsafe code, no lossy name conversion, no partial batch on error.
pub fn decode_batch(bytes: &[u8], current_cursor: u64) -> io::Result<Batch> {
    if bytes.len() < CURSOR_BYTES {
        return Err(invalid_data("missing enumeration cursor"));
    }
    let next_cursor = read_u64(bytes, 0);
    if next_cursor <= current_cursor {
        return Err(invalid_data("enumeration cursor did not advance"));
    }

    let mut records = Vec::new();
    decode_records(&bytes[CURSOR_BYTES..], |record, _reason| {
        records.push(record);
        Ok(())
    })?;
    Ok(Batch {
        next_cursor,
        records,
    })
}

/// Common V2.0 decoder for the distinct enumeration and journal cursors.
pub(crate) fn decode_records(
    mut remaining: &[u8],
    mut accept: impl FnMut(Record, u32) -> io::Result<()>,
) -> io::Result<()> {
    while !remaining.is_empty() {
        if remaining.len() < V2_HEADER_BYTES {
            return Err(invalid_data("truncated USN record header"));
        }
        let record_len = read_u32(remaining, 0) as usize;
        if record_len < V2_HEADER_BYTES || record_len > remaining.len() {
            return Err(invalid_data("invalid USN record length"));
        }
        let (record, rest) = remaining.split_at(record_len);
        if read_u16(record, 4) != 2 || read_u16(record, 6) != 0 {
            return Err(invalid_data("unsupported USN record version"));
        }
        let name_len = usize::from(read_u16(record, NAME_LENGTH_OFFSET));
        let name_offset = usize::from(read_u16(record, NAME_OFFSET_OFFSET));
        if name_offset < V2_HEADER_BYTES
            || name_offset % 2 != 0
            || name_len % 2 != 0
            || name_offset > record_len
            || name_len > record_len - name_offset
        {
            return Err(invalid_data("invalid USN filename bounds"));
        }

        let name = record[name_offset..name_offset + name_len]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();

        let decoded = Record {
            file: FileReference(read_u64(record, FILE_REFERENCE_OFFSET)),
            parent: FileReference(read_u64(record, PARENT_REFERENCE_OFFSET)),
            usn: i64::from_le_bytes(
                record[USN_OFFSET..USN_OFFSET + 8]
                    .try_into()
                    .expect("header"),
            ),
            attributes: read_u32(record, ATTRIBUTES_OFFSET),
            name,
        };
        accept(decoded, read_u32(record, REASON_OFFSET))?;
        remaining = rest;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

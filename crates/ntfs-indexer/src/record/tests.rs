// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/record/tests.rs
// Amac: Sentetik USN bloklarini sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Sinirlar, kimlikler, UTF-16 ve cursor kontrati.
// Bagimli Oldugu Katman: NTFS Adapter

use super::*;

fn fixture_record(file: u64, parent: u64, name: &[u16], attributes: u32) -> Vec<u8> {
    let size = (V2_HEADER_BYTES + name.len() * 2).next_multiple_of(8);
    let mut bytes = vec![0; size];
    bytes[0..4].copy_from_slice(&(size as u32).to_le_bytes());
    bytes[4..6].copy_from_slice(&2_u16.to_le_bytes());
    bytes[8..16].copy_from_slice(&file.to_le_bytes());
    bytes[16..24].copy_from_slice(&parent.to_le_bytes());
    bytes[24..32].copy_from_slice(&123_i64.to_le_bytes());
    bytes[52..56].copy_from_slice(&attributes.to_le_bytes());
    bytes[56..58].copy_from_slice(&((name.len() * 2) as u16).to_le_bytes());
    bytes[58..60].copy_from_slice(&(V2_HEADER_BYTES as u16).to_le_bytes());
    for (pair, unit) in bytes[60..60 + name.len() * 2].chunks_exact_mut(2).zip(name) {
        pair.copy_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn page(cursor: u64, records: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = cursor.to_le_bytes().to_vec();
    for record in records {
        bytes.extend(record);
    }
    bytes
}

fn assert_invalid(data: &[u8], current_cursor: u64) {
    assert!(matches!(
        decode_batch(data, current_cursor),
        Err(error) if error.kind() == io::ErrorKind::InvalidData
    ));
}

#[test]
fn preserves_full_references_names_and_attributes() {
    let parent = 0x001c_0000_0000_0005;
    let name = [0x00c7, 0x0061, 0xd800];
    let records = [
        fixture_record(parent, parent, &[0x0064], FILE_ATTRIBUTE_DIRECTORY),
        fixture_record(0x007f_0000_0000_0020, parent, &name, 0),
    ];
    let batch = decode_batch(&page(200, &records), 0).unwrap();
    assert_eq!(batch.next_cursor, 200);
    assert_eq!(batch.records.len(), 2);
    assert!(batch.records[0].is_directory());
    assert_eq!(batch.records[1].file, FileReference(0x007f_0000_0000_0020));
    assert_eq!(batch.records[1].parent, FileReference(parent));
    assert_eq!(batch.records[1].usn, 123);
    assert_eq!(batch.records[1].name, name);
    assert!(!batch.records[1].is_directory());
}

#[test]
fn accepts_empty_advancing_page() {
    let batch = decode_batch(&page(20, &[]), 10).unwrap();
    assert!(batch.records.is_empty());
    assert_eq!(batch.next_cursor, 20);
}

#[test]
fn rejects_missing_or_non_advancing_cursor() {
    assert_invalid(&[0; 7], 0);
    assert_invalid(&page(0, &[]), 0);
    assert_invalid(&page(5, &[]), 5);
    assert_invalid(&page(5, &[]), 6);
}

#[test]
fn rejects_zero_short_and_oversized_record_lengths() {
    for length in [0_u32, 59, u32::MAX] {
        let mut record = fixture_record(10, 5, &[65], 0);
        record[0..4].copy_from_slice(&length.to_le_bytes());
        assert_invalid(&page(20, &[record]), 0);
    }
}

#[test]
fn rejects_unsupported_major_or_minor_version() {
    for (major, minor) in [(3_u16, 0_u16), (2, 1), (1, 0)] {
        let mut record = fixture_record(10, 5, &[65], 0);
        record[4..6].copy_from_slice(&major.to_le_bytes());
        record[6..8].copy_from_slice(&minor.to_le_bytes());
        assert_invalid(&page(20, &[record]), 0);
    }
}

#[test]
fn rejects_odd_overflowing_or_header_overlapping_filenames() {
    for (offset, length) in [(59_u16, 2_u16), (61, 2), (60, 3), (66, 2), (60, 8)] {
        let mut record = fixture_record(10, 5, &[65], 0);
        record[56..58].copy_from_slice(&length.to_le_bytes());
        record[58..60].copy_from_slice(&offset.to_le_bytes());
        assert_invalid(&page(20, &[record]), 0);
    }
}

#[test]
fn accepts_filename_offset_within_extended_record() {
    let mut record = fixture_record(10, 5, &[65], 0);
    record[58..60].copy_from_slice(&62_u16.to_le_bytes());
    record[60..62].copy_from_slice(&0_u16.to_le_bytes());
    record[62..64].copy_from_slice(&66_u16.to_le_bytes());
    let batch = decode_batch(&page(20, &[record]), 0).unwrap();
    assert_eq!(batch.records[0].name, [66]);
}

#[test]
fn rejects_every_incomplete_record_prefix() {
    let record = fixture_record(10, 5, &[65, 66, 67], 0);
    for size in 1..record.len() {
        let bytes = page(20, &[record[..size].to_vec()]);
        assert_invalid(&bytes, 0);
    }
}

#[test]
fn rejects_whole_page_when_last_record_is_invalid() {
    let good = fixture_record(10, 5, &[65], 0);
    let mut bad = fixture_record(11, 5, &[66], 0);
    bad[0..4].fill(0);
    assert_invalid(&page(30, &[good, bad]), 0);
}

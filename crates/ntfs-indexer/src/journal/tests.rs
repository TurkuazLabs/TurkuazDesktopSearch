// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/journal/tests.rs
// Amac: USN sayfa ve checkpoint parserini sentetik verilerle sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Cursor, record sirasi, journal reset ve bozuk veri.
// Bagimli Oldugu Katman: NTFS Journal

use super::*;

fn info_bytes() -> Vec<u8> {
    let mut bytes = vec![0; JOURNAL_V0_BYTES];
    bytes[0..8].copy_from_slice(&7_u64.to_le_bytes());
    bytes[8..16].copy_from_slice(&10_i64.to_le_bytes());
    bytes[16..24].copy_from_slice(&100_i64.to_le_bytes());
    bytes[24..32].copy_from_slice(&20_i64.to_le_bytes());
    bytes[32..40].copy_from_slice(&i64::MAX.to_le_bytes());
    bytes
}

fn record(usn: i64, reason: u32) -> Vec<u8> {
    let mut bytes = vec![0; 64];
    bytes[0..4].copy_from_slice(&64_u32.to_le_bytes());
    bytes[4..6].copy_from_slice(&2_u16.to_le_bytes());
    bytes[8..16].copy_from_slice(&0x007f_0000_0000_0020_u64.to_le_bytes());
    bytes[16..24].copy_from_slice(&0x001c_0000_0000_0005_u64.to_le_bytes());
    bytes[24..32].copy_from_slice(&usn.to_le_bytes());
    bytes[40..44].copy_from_slice(&reason.to_le_bytes());
    bytes[52..56].copy_from_slice(&0x10_u32.to_le_bytes());
    bytes[56..58].copy_from_slice(&2_u16.to_le_bytes());
    bytes[58..60].copy_from_slice(&60_u16.to_le_bytes());
    bytes[60..62].copy_from_slice(&0xd800_u16.to_le_bytes());
    bytes
}

fn page(next: i64, records: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = next.to_le_bytes().to_vec();
    for record in records {
        bytes.extend(record);
    }
    bytes
}

#[test]
fn checks_journal_identity_and_available_range() {
    let info = decode_info(&info_bytes()).unwrap();
    assert_eq!(
        info.checkpoint(),
        JournalCheckpoint {
            journal_id: 7,
            next_usn: 100
        }
    );
    for (id, next) in [(8, 100), (7, 19), (7, 101), (7, -1)] {
        assert!(info
            .validate(JournalCheckpoint {
                journal_id: id,
                next_usn: next
            })
            .is_err());
    }
    assert!(info
        .validate(JournalCheckpoint {
            journal_id: 7,
            next_usn: 20
        })
        .is_ok());
}

#[test]
fn rejects_truncated_and_inconsistent_journal_information() {
    for size in 0..JOURNAL_V0_BYTES {
        assert!(decode_info(&info_bytes()[..size]).is_err());
    }
    for (offset, value) in [(8, -1_i64), (24, 101), (16, 9), (32, 99)] {
        let mut bytes = info_bytes();
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        assert!(decode_info(&bytes).is_err());
    }
}

#[test]
fn preserves_reason_full_identity_and_raw_name() {
    let data = page(
        200,
        &[record(100, FILE_CREATE), record(170, RENAME_NEW_NAME)],
    );
    let decoded = decode_page(&data, 100).unwrap();
    assert_eq!(decoded.next_usn, 200);
    assert_eq!(decoded.records.len(), 2);
    let event = &decoded.records[1];
    assert_eq!(event.reason, RENAME_NEW_NAME);
    assert_eq!(event.record.usn, 170);
    assert_eq!(event.record.file.0, 0x007f_0000_0000_0020);
    assert_eq!(event.record.parent.0, 0x001c_0000_0000_0005);
    assert_eq!(event.record.attributes, 0x10);
    assert_eq!(event.record.name, [0xd800]);
}

#[test]
fn accepts_empty_tail_and_empty_advancing_page() {
    for next in [100, 200] {
        let decoded = decode_page(&page(next, &[]), 100).unwrap();
        assert_eq!(decoded.next_usn, next);
        assert!(decoded.records.is_empty());
    }
}

#[test]
fn rejects_bad_order_cursor_reason_and_record_length() {
    assert!(decode_page(&[0; 7], 0).is_err());
    assert!(decode_page(&page(90, &[]), 100).is_err());
    assert!(decode_page(&page(100, &[record(100, FILE_CREATE)]), 100).is_err());
    assert!(decode_page(&page(200, &[record(99, FILE_CREATE)]), 100).is_err());
    assert!(decode_page(&page(200, &[record(200, FILE_CREATE)]), 100).is_err());
    assert!(decode_page(&page(200, &[record(100, 0)]), 100).is_err());
    for second in [140, 150] {
        let data = page(
            200,
            &[record(150, FILE_CREATE), record(second, FILE_DELETE)],
        );
        assert!(decode_page(&data, 100).is_err());
    }
    let data = page(200, &[record(100, FILE_CREATE)]);
    assert!(decode_page(&data[..data.len() - 1], 100).is_err());
}

// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/snapshot/tests.rs
// Amac: Klasor snapshot kodlama ve guvenli geri yukleme sozlesmesini sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Sentetik disk fixture ve kaynak sinirlari; gercek kullanici verisi yok.
// Bagimli Oldugu Katman: Folder Snapshot

use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const BINDING: SnapshotBinding = SnapshotBinding {
    volume_serial: 7,
    file_id: [42; 16],
};
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "tds-snapshot-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn single_file(root: &Path, cancel: &AtomicBool) -> Vec<u8> {
    fs::write(root.join("sample.txt"), b"fixture").unwrap();
    FolderIndex::scan(root, cancel)
        .unwrap()
        .encode_snapshot(BINDING, cancel)
        .unwrap()
}

fn resign(mut body: Vec<u8>) -> Vec<u8> {
    let crc = checksum(&body, &AtomicBool::new(false)).unwrap();
    body.extend_from_slice(&crc.to_le_bytes());
    body
}

fn first_row(bytes: &[u8]) -> usize {
    let mut reader = Reader {
        remaining: &bytes[40..],
    };
    reader.units(MAX_SCOPE_UNITS).unwrap();
    reader.units(MAX_SCOPE_UNITS).unwrap();
    bytes.len() - reader.remaining.len()
}

#[test]
fn synthetic_file_roundtrip_preserves_unicode_and_rechecks_deleted_paths() {
    let fixture = Fixture::new();
    let storage = Fixture::new();
    let nested = fixture.0.join("örnek");
    fs::create_dir(&nested).unwrap();
    let file = nested.join("ÇÖZÜM 📁.txt");
    fs::write(&file, b"fixture").unwrap();
    let cancel = AtomicBool::new(false);
    let original = FolderIndex::scan(&fixture.0, &cancel).unwrap();
    assert!(!original.is_cached());
    let bytes = original.encode_snapshot(BINDING, &cancel).unwrap();
    // Only synthetic data is written; production storage must encrypt the payload.
    let cache_file = storage.0.join("synthetic-fixture.bin");
    fs::write(&cache_file, bytes).unwrap();
    let restored =
        FolderIndex::restore_snapshot(&fixture.0, BINDING, &fs::read(cache_file).unwrap(), &cancel)
            .unwrap();
    assert!(restored.is_cached());
    assert_eq!(restored.stats().indexed, original.stats().indexed);
    assert_eq!(restored.search("çözüm", &cancel), vec![file.clone()]);
    fs::remove_file(file).unwrap();
    fs::write(nested.join("new.txt"), b"fixture").unwrap();
    assert!(restored.search("çözüm", &cancel).is_empty());
    assert!(restored.search("new", &cancel).is_empty());
    assert_eq!(
        restored.encode_snapshot(BINDING, &cancel).err(),
        Some(SnapshotError::InvalidScope)
    );
    let fresh = FolderIndex::scan(&fixture.0, &cancel).unwrap();
    assert_eq!(fresh.search("new", &cancel), vec![nested.join("new.txt")]);
}

#[test]
fn rejects_wrong_scope_or_binding_and_missing_root() {
    let fixture = Fixture::new();
    let other = Fixture::new();
    let cancel = AtomicBool::new(false);
    let root = fixture.0.join("root");
    fs::create_dir(&root).unwrap();
    let bytes = single_file(&root, &cancel);
    let wrong = SnapshotBinding {
        file_id: [43; 16],
        ..BINDING
    };
    for (scope, binding) in [(other.0.as_path(), BINDING), (root.as_path(), wrong)] {
        assert_eq!(
            FolderIndex::restore_snapshot(scope, binding, &bytes, &cancel).err(),
            Some(SnapshotError::ScopeMismatch)
        );
    }
    assert_eq!(
        FolderIndex::restore_snapshot(
            &root,
            SnapshotBinding {
                volume_serial: 0,
                ..BINDING
            },
            &bytes,
            &cancel,
        )
        .err(),
        Some(SnapshotError::InvalidScope)
    );
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(
        FolderIndex::restore_snapshot(&root, BINDING, &bytes, &cancel).err(),
        Some(SnapshotError::InvalidScope)
    );
}

#[test]
fn corruption_and_truncation_never_publish() {
    let fixture = Fixture::new();
    let cancel = AtomicBool::new(false);
    let bytes = single_file(&fixture.0, &cancel);
    let mut corrupted = bytes.clone();
    let row = first_row(&bytes);
    corrupted[row + 2] ^= 1;
    assert_eq!(
        FolderIndex::restore_snapshot(&fixture.0, BINDING, &corrupted, &cancel).err(),
        Some(SnapshotError::Checksum)
    );
    for end in [0, 3, 8, bytes.len() - 1] {
        assert!(
            FolderIndex::restore_snapshot(&fixture.0, BINDING, &bytes[..end], &cancel).is_err()
        );
    }
}

#[test]
fn structurally_invalid_payload_is_rejected_even_with_valid_checksum() {
    let fixture = Fixture::new();
    let cancel = AtomicBool::new(false);
    let bytes = single_file(&fixture.0, &cancel);
    let body = &bytes[..bytes.len() - CHECKSUM_BYTES];
    let restore =
        |body| FolderIndex::restore_snapshot(&fixture.0, BINDING, &resign(body), &cancel).err();

    let mut invalid = body.to_vec();
    invalid[0] ^= 1;
    assert_eq!(restore(invalid), Some(SnapshotError::InvalidFormat));

    let mut next_version = body.to_vec();
    next_version[8..10].copy_from_slice(&2u16.to_le_bytes());
    assert_eq!(
        restore(next_version),
        Some(SnapshotError::UnsupportedVersion)
    );

    let mut flags = body.to_vec();
    flags[10..12].copy_from_slice(&1u16.to_le_bytes());
    assert_eq!(restore(flags), Some(SnapshotError::UnsupportedVersion));

    let mut over_count = body.to_vec();
    over_count[COUNT_OFFSET..COUNT_OFFSET + 4]
        .copy_from_slice(&((ENTRY_LIMIT + 1) as u32).to_le_bytes());
    assert_eq!(restore(over_count), Some(SnapshotError::Limit));

    let mut trailing = body.to_vec();
    trailing.push(0);
    assert_eq!(restore(trailing), Some(SnapshotError::InvalidFormat));

    let mut truncated = body.to_vec();
    truncated.pop();
    assert_eq!(restore(truncated), Some(SnapshotError::InvalidFormat));

    let mut rooted = body.to_vec();
    let row = first_row(&bytes);
    rooted[row + 2..row + 4].copy_from_slice(&u16::from(b'\\').to_le_bytes());
    assert_eq!(restore(rooted), Some(SnapshotError::InvalidFormat));

    let mut zero_len = body.to_vec();
    zero_len[row..row + 2].copy_from_slice(&0u16.to_le_bytes());
    assert_eq!(restore(zero_len), Some(SnapshotError::InvalidFormat));
}

#[test]
fn cancellation_and_resource_limits_fail_closed() {
    let fixture = Fixture::new();
    let cancel = AtomicBool::new(false);
    let bytes = single_file(&fixture.0, &cancel);
    let index = FolderIndex::scan(&fixture.0, &cancel).unwrap();
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(
        index.encode_snapshot(BINDING, &cancel).err(),
        Some(SnapshotError::Cancelled)
    );
    assert_eq!(
        FolderIndex::restore_snapshot(&fixture.0, BINDING, &bytes, &cancel).err(),
        Some(SnapshotError::Cancelled)
    );
    assert_eq!(
        reserve(&mut Vec::new(), MAX_SNAPSHOT_BYTES + 1),
        Err(SnapshotError::Limit)
    );
    let mut total = MAX_ABSOLUTE_UNITS - 1;
    assert_eq!(
        add_absolute_units(&mut total, 2, 2),
        Err(SnapshotError::Limit)
    );
    assert_eq!(total, MAX_ABSOLUTE_UNITS - 1);
}

#[cfg(unix)]
#[test]
fn rejects_root_replaced_by_symlink() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let root = fixture.0.join("selected");
    let moved = fixture.0.join("moved");
    fs::create_dir(&root).unwrap();
    let cancel = AtomicBool::new(false);
    let bytes = single_file(&root, &cancel);
    fs::rename(&root, &moved).unwrap();
    symlink(&moved, &root).unwrap();
    assert_eq!(
        FolderIndex::restore_snapshot(&root, BINDING, &bytes, &cancel).err(),
        Some(SnapshotError::InvalidScope)
    );
}

#[test]
fn checksum_known_vector_and_empty_catalogue_roundtrip() {
    let cancel = AtomicBool::new(false);
    assert_eq!(checksum(b"123456789", &cancel).unwrap(), 0xcbf43926);
    let fixture = Fixture::new();
    let bytes = FolderIndex::scan(&fixture.0, &cancel)
        .unwrap()
        .encode_snapshot(BINDING, &cancel)
        .unwrap();
    let restored = FolderIndex::restore_snapshot(&fixture.0, BINDING, &bytes, &cancel).unwrap();
    assert!(restored.is_cached());
    assert_eq!(restored.stats().indexed, 0);
}

#[test]
#[ignore = "explicit release-profile synthetic codec benchmark"]
fn benchmark_folder_snapshot() {
    use std::time::Instant;
    const COUNT: usize = 100_000;
    const SAMPLES: usize = 7;
    let fixture = Fixture::new();
    let cancel = AtomicBool::new(false);
    let mut index = FolderIndex::scan(&fixture.0, &cancel).unwrap();
    // No real file enumeration: only generated path candidates below a synthetic root.
    for i in 0..COUNT {
        index.index.insert(
            fixture
                .0
                .join(format!("group-{:04}", i / 100))
                .join(format!("file-{i:07}.txt")),
        );
    }
    index.stats.indexed = COUNT;
    let start = Instant::now();
    let bytes = index.encode_snapshot(BINDING, &cancel).unwrap();
    let encode_ms = start.elapsed().as_secs_f64() * 1000.0;
    let mut samples = [0.0; SAMPLES];
    for sample in &mut samples {
        let start = Instant::now();
        let restored = FolderIndex::restore_snapshot(&fixture.0, BINDING, &bytes, &cancel).unwrap();
        *sample = start.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(restored.stats().indexed, COUNT);
        std::hint::black_box(restored);
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "BENCH folder_snapshot rows={COUNT} bytes={} encode_ms={encode_ms:.4} restore_p50_ms={:.4} restore_max_ms={:.4} samples={SAMPLES} os={}",
        bytes.len(), samples[SAMPLES / 2], samples[SAMPLES - 1], std::env::consts::OS
    );
}

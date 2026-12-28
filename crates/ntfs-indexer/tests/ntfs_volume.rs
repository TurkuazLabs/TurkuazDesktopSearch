// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/tests/ntfs_volume.rs
// Amac: Ayrilmis NTFS test biriminde native adaptor davranisini sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Varsayilan CI'da calismaz; acik operator secimi gerekir.
// Bagimli Oldugu Katman: Windows NTFS Adapter

#![cfg(windows)]

use std::path::PathBuf;
use turkuaz_ntfs_indexer::{
    DeltaLimits, DriveLetter, FileReference, NtfsEnumerator, PathLimits, RefreshStatus,
};
use turkuaz_search_core::IndexLimits;

const MARKER: &str = "tds-ntfs-fixture.marker";
const DIRECTORY: &str = "tds-ntfs-fixture-dir";
const FILE: &str = "tds-ntfs-fixture-child.txt";

fn fixture_drive() -> DriveLetter {
    let value = std::env::var("TDS_TEST_NTFS_DRIVE").expect("select the disposable fixture drive");
    let mut chars = value.chars();
    let drive = DriveLetter::new(chars.next().expect("expected one drive letter")).unwrap();
    assert!(chars.next().is_none(), "expected one drive letter");
    let root = PathBuf::from(format!("{}:\\", drive.as_char()));
    assert!(root.join(MARKER).is_file(), "fixture marker is missing");
    assert!(
        root.join(DIRECTORY).join(FILE).is_file(),
        "fixture child is missing"
    );

    drive
}

#[test]
#[ignore = "requires an explicitly selected disposable NTFS fixture volume"]
fn enumerates_fixture_parent_and_child() {
    let drive = fixture_drive();
    let directory_name: Vec<u16> = DIRECTORY.encode_utf16().collect();
    let file_name: Vec<u16> = FILE.encode_utf16().collect();
    let mut directory_ids = Vec::<FileReference>::new();
    let mut child_parents = Vec::<FileReference>::new();
    let mut enumerator = NtfsEnumerator::open(drive).expect("open disposable NTFS fixture");
    while let Some(batch) = enumerator.next_batch().expect("enumerate fixture volume") {
        for record in batch.records {
            if record.name == directory_name && record.is_directory() {
                directory_ids.push(record.file);
            } else if record.name == file_name && !record.is_directory() {
                child_parents.push(record.parent);
            }
        }
    }

    assert_eq!(directory_ids.len(), 1, "fixture directory not unique");
    assert_eq!(child_parents.len(), 1, "fixture child not unique");
    assert_eq!(
        child_parents[0], directory_ids[0],
        "parent identity mismatch"
    );
    assert!(enumerator.next_batch().unwrap().is_none());
}

#[test]
#[ignore = "requires an explicitly selected disposable NTFS fixture volume"]
fn compact_index_matches_fixture_parent_and_child() {
    let drive = fixture_drive();
    let index = NtfsEnumerator::open(drive)
        .expect("open disposable NTFS fixture")
        .build_index(
            IndexLimits {
                max_records: 1_000_000,
                max_name_units: 32_000_000,
                max_folded_bytes: 64_000_000,
            },
            || false,
        )
        .expect("build fixture volume index");

    let directories = index.search(DIRECTORY, 10);
    let children = index.search(FILE, 10);
    assert_eq!(directories.len(), 1, "fixture directory not unique");
    assert_eq!(children.len(), 1, "fixture child not unique");
    assert_eq!(children[0].parent, directories[0].file);
}

#[test]
#[ignore = "requires disposable NTFS fixture volume with an active USN journal"]
fn journal_catchup_matches_fixture_parent_and_child() {
    let drive = fixture_drive();
    let mut live = NtfsEnumerator::open(drive)
        .expect("open disposable NTFS fixture")
        .into_live_index(
            IndexLimits {
                max_records: 1_000_000,
                max_name_units: 32_000_000,
                max_folded_bytes: 64_000_000,
            },
            DeltaLimits {
                max_changed_files: 100_000,
                max_name_units: 3_200_000,
                max_folded_bytes: 6_400_000,
            },
            || false,
        )
        .expect("build tracked fixture index");
    assert!(live.search(FILE, 10).is_err());
    assert_eq!(
        live.refresh(256, || false)
            .expect("catch up fixture journal"),
        RefreshStatus::CaughtUp
    );
    assert!(live.checkpoint().is_some());
    let directories = live.search(DIRECTORY, 10).unwrap();
    let children = live.search(FILE, 10).unwrap();
    assert_eq!(directories.len(), 1);
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].parent, directories[0].file);
    let child = FileReference(children[0].file);
    let verified_root = live.bind_root().expect("bind original raw volume root");
    let candidate = live
        .resolve_bound_candidate(child, PathLimits::default())
        .expect("resolve fixture path on bound root");
    assert_eq!(candidate.root(), verified_root);
    assert_eq!(
        candidate.relative_utf16().unwrap(),
        format!("{DIRECTORY}\\{FILE}")
            .encode_utf16()
            .collect::<Vec<_>>()
    );
    // This fixture may run elevated to enumerate MFT. It does not authorize
    // user-visible results or pretend to verify a different user's token.
}

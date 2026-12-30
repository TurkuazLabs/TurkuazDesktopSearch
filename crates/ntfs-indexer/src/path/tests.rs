// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/path/tests.rs
// Amac: Ham NTFS ebeveyn zinciri ve negatif yol senaryolarini sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05c sentetik; disk I/O yok.
// Bagimli Oldugu Katman: NTFS Path Resolver

use super::*;
use turkuaz_search_core::{IndexLimits, VolumeIndexBuilder};

const ROOT: u64 = 0x0005_0000_0000_0005;
const DIR: u64 = 0x0002_0000_0000_0020;
const FILE: u64 = 0x0003_0000_0000_0040;

struct Row {
    file: u64,
    parent: u64,
    attributes: u32,
    name: Vec<u16>,
}

fn row(file: u64, parent: u64, attributes: u32, name: &str) -> Row {
    Row {
        file,
        parent,
        attributes,
        name: name.encode_utf16().collect(),
    }
}

fn fixture() -> Vec<Row> {
    vec![
        row(FILE, DIR, 0, "Çözüm 😀.txt"),
        row(ROOT, ROOT, DIRECTORY, "."),
        row(DIR, ROOT, DIRECTORY, "Veri ve Belgeler"),
    ]
}

fn candidate(
    rows: &[Row],
    root: u64,
    file: u64,
    limits: PathLimits,
) -> Result<CandidatePath<'_>, CandidateError> {
    resolve(
        FileReference(root),
        FileReference(file),
        limits,
        |reference| {
            rows.iter()
                .find(|entry| entry.file == reference.0)
                .map(|entry| LiveEntryRef {
                    file: entry.file,
                    parent: entry.parent,
                    attributes: entry.attributes,
                    name: &entry.name,
                })
        },
    )
}

fn error(rows: &[Row], root: u64, file: u64, limits: PathLimits) -> CandidateError {
    candidate(rows, root, file, limits)
        .err()
        .expect("candidate must be rejected")
}

#[test]
fn preserves_full_ids_and_exact_utf16_components_in_root_order() {
    let rows = fixture();
    let result = candidate(&rows, ROOT, FILE, PathLimits::default()).unwrap();
    assert_eq!(result.root(), FileReference(ROOT));
    assert_eq!(result.components().len(), 2);
    assert_eq!(result.components()[0].file, FileReference(DIR));
    assert_eq!(result.components()[0].attributes, DIRECTORY);
    assert_eq!(result.components()[1].file, FileReference(FILE));
    assert_eq!(result.components()[1].name, rows[0].name);
    let expected = "Veri ve Belgeler\\Çözüm 😀.txt"
        .encode_utf16()
        .collect::<Vec<_>>();
    assert_eq!(result.relative_units(), expected.len());
    assert_eq!(result.relative_utf16().unwrap(), expected);
}

#[test]
fn missing_and_reused_sequence_are_not_guessed() {
    let mut rows = fixture();
    rows[2].file = DIR ^ (1 << 48);
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::MissingReference
    );
    assert_eq!(
        error(&rows, ROOT, FILE ^ (1 << 48), PathLimits::default()),
        CandidateError::MissingReference
    );
}

#[test]
fn requires_explicit_self_parent_directory_root() {
    let mut rows = fixture();
    assert_eq!(
        error(&rows, DIR, FILE, PathLimits::default()),
        CandidateError::InvalidRoot
    );
    assert_eq!(
        error(&rows, ROOT ^ (1 << 48), FILE, PathLimits::default()),
        CandidateError::InvalidRoot
    );
    assert_eq!(
        error(&rows, ROOT, ROOT, PathLimits::default()),
        CandidateError::RootIsNotResult
    );
    rows[1].attributes = 0;
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::InvalidRoot
    );
    rows[1].attributes = DIRECTORY | REPARSE_POINT;
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::InvalidRoot
    );
}

#[test]
fn rejects_cycles_and_non_directory_parents() {
    let mut rows = fixture();
    rows[2].parent = DIR;
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::Cycle
    );
    rows[0].attributes = DIRECTORY;
    rows[2].parent = FILE;
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::Cycle
    );
    rows[2].parent = ROOT;
    rows[2].attributes = 0;
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::NonDirectoryParent
    );
}

#[test]
fn rejects_observed_reparse_leaf_and_parent() {
    let mut rows = fixture();
    rows[0].attributes = REPARSE_POINT;
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::ReparsePoint
    );
    rows[0].attributes = 0;
    rows[2].attributes = DIRECTORY | REPARSE_POINT;
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::ReparsePoint
    );
}

#[test]
fn rejects_all_ambiguous_windows_components() {
    for name in [
        "",
        ".",
        "..",
        "a/b",
        "a\\b",
        "C:relative",
        "file:stream",
        "\\\\?\\C:",
        "CON",
        "con.txt",
        "PRN",
        "AUX",
        "NUL .txt",
        "COM1",
        "com¹.txt",
        "LPT0",
        "LPT².txt",
        "CONIN$",
        "CONOUT$.txt",
        "CLOCK$",
        "bad.",
        "bad ",
        "bad\0name",
        "bad\u{001f}",
        "bad\u{007f}",
        "a<b",
        "a>b",
        "a\"b",
        "a*b",
        "a?b",
        "a|b",
    ] {
        let mut rows = fixture();
        rows[0].name = name.encode_utf16().collect();
        assert_eq!(
            error(&rows, ROOT, FILE, PathLimits::default()),
            CandidateError::InvalidComponent
        );
    }
    let mut rows = fixture();
    rows[0].name = vec![0xd800];
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::InvalidComponent
    );
    rows[0].name = vec![u16::from(b'a'); MAX_COMPONENT_UNITS + 1];
    assert_eq!(
        error(&rows, ROOT, FILE, PathLimits::default()),
        CandidateError::InvalidComponent
    );
    rows[0].name = "COM10.txt".encode_utf16().collect();
    assert!(candidate(&rows, ROOT, FILE, PathLimits::default()).is_ok());
}

#[test]
fn enforces_depth_length_and_hard_bounds() {
    let rows = fixture();
    let actual = candidate(&rows, ROOT, FILE, PathLimits::default())
        .unwrap()
        .relative_units();
    assert!(candidate(
        &rows,
        ROOT,
        FILE,
        PathLimits {
            max_depth: 2,
            max_relative_units: actual
        }
    )
    .is_ok());
    assert_eq!(
        error(
            &rows,
            ROOT,
            FILE,
            PathLimits {
                max_depth: 1,
                max_relative_units: actual
            }
        ),
        CandidateError::DepthLimit
    );
    assert_eq!(
        error(
            &rows,
            ROOT,
            FILE,
            PathLimits {
                max_depth: 2,
                max_relative_units: actual - 1
            }
        ),
        CandidateError::LengthLimit
    );
    for limits in [
        PathLimits {
            max_depth: 0,
            ..PathLimits::default()
        },
        PathLimits {
            max_depth: MAX_DEPTH + 1,
            ..PathLimits::default()
        },
        PathLimits {
            max_relative_units: 0,
            ..PathLimits::default()
        },
        PathLimits {
            max_relative_units: MAX_RELATIVE_UNITS + 1,
            ..PathLimits::default()
        },
    ] {
        assert_eq!(
            error(&rows, ROOT, FILE, limits),
            CandidateError::InvalidLimits
        );
    }
}

#[test]
fn sorted_lookup_retains_original_ordinals_and_rejects_duplicates() {
    let make = |refs: &[u64]| {
        let mut builder = VolumeIndexBuilder::new(IndexLimits {
            max_records: 10,
            max_name_units: 100,
            max_folded_bytes: 100,
        });
        for &file in refs {
            builder.push(file, ROOT, 0, &[65]).unwrap();
        }
        builder.finish()
    };
    let reused = FILE ^ (1 << 48);
    let lookup = ReferenceLookup::build(&make(&[FILE, ROOT, reused, DIR])).unwrap();
    assert_eq!(lookup.ordinal(FileReference(FILE)), Some(0));
    assert_eq!(lookup.ordinal(FileReference(ROOT)), Some(1));
    assert_eq!(lookup.ordinal(FileReference(reused)), Some(2));
    assert_eq!(lookup.ordinal(FileReference(DIR)), Some(3));
    assert_eq!(lookup.ordinal(FileReference(42)), None);
    assert!(lookup.allocated_bytes() >= 4 * size_of::<(u64, u32)>());
    assert!(ReferenceLookup::build(&make(&[FILE, FILE])).is_err());
}

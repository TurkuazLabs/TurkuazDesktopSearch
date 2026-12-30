// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/live/tests.rs
// Amac: Canli indeks delta ve journal kurtarma akisini sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Tamamen sentetik kaynak; disk erisimi yok.
// Bagimli Oldugu Katman: Live Catalogue

use super::*;
use crate::journal::JournalInfo;
use crate::FileReference;
use std::collections::VecDeque;
use turkuaz_search_core::{IndexLimits, VolumeIndexBuilder};

const INITIAL: JournalCheckpoint = JournalCheckpoint {
    journal_id: 7,
    next_usn: 100,
};

fn info(next: i64) -> JournalInfo {
    JournalInfo {
        id: 7,
        first: 10,
        next,
        lowest_valid: 10,
    }
}

fn delta_limits() -> DeltaLimits {
    DeltaLimits {
        max_changed_files: 100,
        max_name_units: 1000,
        max_folded_bytes: 1000,
    }
}

fn baseline(duplicate: bool) -> VolumeIndex {
    let mut builder = VolumeIndexBuilder::new(IndexLimits {
        max_records: 10,
        max_name_units: 100,
        max_folded_bytes: 100,
    });
    for (file, name) in [(11, "old.txt"), (12, "keep.txt"), (13, "delete.txt")] {
        builder
            .push(file, 5, 0, &name.encode_utf16().collect::<Vec<_>>())
            .unwrap();
    }
    if duplicate {
        builder.push(11, 6, 0, &[65]).unwrap();
    }
    builder.finish()
}

fn catalogue() -> LiveCatalogue {
    LiveCatalogue::new(baseline(false), INITIAL, delta_limits()).unwrap()
}

fn event(file: u64, parent: u64, usn: i64, reason: u32, name: &str) -> JournalRecord {
    JournalRecord {
        record: Record {
            file: FileReference(file),
            parent: FileReference(parent),
            usn,
            attributes: 0x10,
            name: name.encode_utf16().collect(),
        },
        reason,
    }
}

fn page(next_usn: i64, records: Vec<JournalRecord>) -> JournalPage {
    JournalPage { next_usn, records }
}

struct Source {
    infos: VecDeque<JournalInfo>,
    pages: VecDeque<(i64, io::Result<JournalPage>)>,
}

impl JournalSource for Source {
    fn query(&mut self) -> io::Result<JournalInfo> {
        Ok(self.infos.pop_front().expect("unexpected query"))
    }

    fn read(&mut self, checkpoint: JournalCheckpoint) -> io::Result<JournalPage> {
        let (start, result) = self.pages.pop_front().expect("unexpected read");
        assert_eq!(checkpoint.journal_id, 7);
        assert_eq!(checkpoint.next_usn, start);
        result
    }
}

fn source(infos: Vec<JournalInfo>, pages: Vec<(i64, JournalPage)>) -> Source {
    Source {
        infos: infos.into(),
        pages: pages
            .into_iter()
            .map(|(start, page)| (start, Ok(page)))
            .collect(),
    }
}

fn ids(catalogue: &LiveCatalogue, query: &str, limit: usize) -> Vec<u64> {
    catalogue
        .search(query, limit)
        .unwrap()
        .iter()
        .map(|entry| entry.file)
        .collect()
}

#[test]
fn creates_deletes_renames_and_moves_without_rebuilding_base() {
    let mut catalogue = catalogue();
    assert!(catalogue.search("old", 1).is_err());
    assert!(catalogue.checkpoint().is_none());
    let mut changes = source(
        vec![info(200), info(200)],
        vec![(
            100,
            page(
                200,
                vec![
                    event(11, 5, 101, RENAME_OLD_NAME, "old.txt"),
                    event(11, 9, 120, RENAME_OLD_NAME | RENAME_NEW_NAME, "renamed.txt"),
                    event(
                        11,
                        9,
                        130,
                        RENAME_OLD_NAME | RENAME_NEW_NAME | CLOSE,
                        "renamed.txt",
                    ),
                    event(13, 5, 140, FILE_DELETE, "delete.txt"),
                    event(14, 5, 150, FILE_CREATE, "ÇÖZÜM.txt"),
                    event(14, 5, 160, FILE_CREATE | CLOSE, "ÇÖZÜM.txt"),
                    event(12, 5, 170, 1, "keep.txt"),
                ],
            ),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut changes, 2, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert_eq!(catalogue.checkpoint().unwrap().next_usn, 200);
    assert!(ids(&catalogue, "old", 10).is_empty());
    assert!(ids(&catalogue, "delete", 10).is_empty());
    assert_eq!(ids(&catalogue, ".txt", 10), [12, 11, 14]);
    assert_eq!(ids(&catalogue, ".txt", 1), [12]);
    let renamed = catalogue.search("renamed", 1).unwrap();
    assert_eq!(renamed[0].file, 11);
    assert_eq!(renamed[0].parent, 9);
    assert_eq!(renamed[0].attributes, 0x10);
    assert_eq!(String::from_utf16_lossy(renamed[0].name), "renamed.txt");
    assert_eq!(ids(&catalogue, "çözüm", 1), [14]);
    assert_eq!(catalogue.base.len(), 3);
}

#[test]
fn incomplete_rename_at_tail_hides_results_until_new_name() {
    let mut catalogue = catalogue();
    let mut first = source(
        vec![info(150), info(150)],
        vec![(
            100,
            page(150, vec![event(11, 5, 110, RENAME_OLD_NAME, "old.txt")]),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut first, 1, || false).unwrap(),
        RefreshStatus::AwaitingRename
    );
    assert!(catalogue.search("old", 1).is_err());
    assert!(catalogue.checkpoint().is_none());
    let mut second = source(
        vec![info(200), info(200)],
        vec![(
            150,
            page(200, vec![event(11, 8, 151, RENAME_NEW_NAME, "new.txt")]),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut second, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert!(ids(&catalogue, "old", 1).is_empty());
    assert_eq!(ids(&catalogue, "new", 1), [11]);
}

#[test]
fn page_budget_stops_publication_and_resumes_from_last_cursor() {
    let mut catalogue = catalogue();
    let mut first = source(
        vec![info(300), info(300)],
        vec![(
            100,
            page(200, vec![event(13, 5, 110, FILE_DELETE, "delete.txt")]),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut first, 1, || false).unwrap(),
        RefreshStatus::MorePending
    );
    assert!(catalogue.search("delete", 1).is_err());
    let mut second = source(vec![info(300), info(300)], vec![(200, page(300, vec![]))]);
    assert_eq!(
        catalogue.refresh(&mut second, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert!(ids(&catalogue, "delete", 1).is_empty());
}

#[test]
fn journal_reset_or_truncation_invalidates_previously_ready_results() {
    for latest in [
        JournalInfo { id: 8, ..info(200) },
        JournalInfo {
            first: 101,
            ..info(200)
        },
        JournalInfo {
            lowest_valid: 101,
            ..info(200)
        },
        info(99),
    ] {
        let mut catalogue = catalogue();
        let mut initial = source(vec![info(100)], vec![]);
        assert_eq!(
            catalogue.refresh(&mut initial, 1, || false).unwrap(),
            RefreshStatus::CaughtUp
        );
        let mut reset = source(vec![latest], vec![]);
        assert!(catalogue.refresh(&mut reset, 1, || false).is_err());
        assert!(catalogue.search("keep", 1).is_err());
        assert!(catalogue.checkpoint().is_none());
        let mut valid = source(vec![], vec![]);
        assert!(catalogue.refresh(&mut valid, 1, || false).is_err());
    }
}

#[test]
fn trim_during_read_and_invalid_next_cursor_fail_closed() {
    for (after, cursor) in [
        (
            JournalInfo {
                first: 101,
                ..info(200)
            },
            200,
        ),
        (info(199), 200),
        (info(200), 100),
    ] {
        let mut catalogue = catalogue();
        let mut changes = source(vec![info(200), after], vec![(100, page(cursor, vec![]))]);
        assert!(catalogue.refresh(&mut changes, 1, || false).is_err());
        assert!(catalogue.search("keep", 1).is_err());
    }
}

#[test]
fn source_error_never_publishes_a_partial_delta() {
    let mut catalogue = catalogue();
    let mut changes = Source {
        infos: vec![info(300), info(300)].into(),
        pages: vec![
            (
                100,
                Ok(page(
                    200,
                    vec![event(13, 5, 110, FILE_DELETE, "delete.txt")],
                )),
            ),
            (200, Err(io::Error::other("synthetic source error"))),
        ]
        .into(),
    };
    assert!(catalogue.refresh(&mut changes, 2, || false).is_err());
    assert!(catalogue.search("old", 10).is_err());
    assert!(catalogue.checkpoint().is_none());
}

#[test]
fn cancellation_after_read_replays_uncommitted_page() {
    let mut catalogue = catalogue();
    let mut first = source(
        vec![info(200)],
        vec![(
            100,
            page(200, vec![event(13, 5, 110, FILE_DELETE, "delete.txt")]),
        )],
    );
    let mut checks = 0;
    assert_eq!(
        catalogue
            .refresh(&mut first, 1, || {
                checks += 1;
                checks == 3
            })
            .unwrap(),
        RefreshStatus::Cancelled
    );
    assert!(catalogue.search("delete", 1).is_err());
    let mut second = source(
        vec![info(200), info(200)],
        vec![(
            100,
            page(200, vec![event(13, 5, 110, FILE_DELETE, "delete.txt")]),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut second, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert!(ids(&catalogue, "delete", 1).is_empty());
}

#[test]
fn refuses_ambiguous_rename_and_hardlink_changes() {
    for reason in [RENAME_NEW_NAME | RENAME_OLD_NAME, HARD_LINK_CHANGE] {
        let mut catalogue = catalogue();
        let mut changes = source(
            vec![info(200), info(200)],
            vec![(100, page(200, vec![event(11, 5, 110, reason, "other.txt")]))],
        );
        assert!(catalogue.refresh(&mut changes, 1, || false).is_err());
        assert!(catalogue.search("other", 1).is_err());
    }
    assert!(LiveCatalogue::new(baseline(true), INITIAL, delta_limits()).is_err());
}

#[test]
fn enforces_delta_count_and_name_pool_limits() {
    for limits in [
        DeltaLimits {
            max_changed_files: 1,
            ..delta_limits()
        },
        DeltaLimits {
            max_name_units: 1,
            ..delta_limits()
        },
        DeltaLimits {
            max_folded_bytes: 1,
            ..delta_limits()
        },
    ] {
        let mut catalogue = LiveCatalogue::new(baseline(false), INITIAL, limits).unwrap();
        let mut changes = source(
            vec![info(200), info(200)],
            vec![(
                100,
                page(
                    200,
                    vec![
                        event(11, 5, 110, FILE_DELETE, "old.txt"),
                        event(14, 5, 120, FILE_CREATE, "long.txt"),
                    ],
                ),
            )],
        );
        assert!(catalogue.refresh(&mut changes, 1, || false).is_err());
        assert!(catalogue.search("keep", 1).is_err());
    }
}

#[test]
fn refuses_resurrection_and_conflicting_create() {
    for events in [
        vec![
            event(11, 5, 110, FILE_DELETE, "old.txt"),
            event(11, 5, 120, FILE_CREATE, "other.txt"),
        ],
        vec![
            event(14, 5, 110, FILE_CREATE, "new.txt"),
            event(14, 6, 120, FILE_CREATE | CLOSE, "other.txt"),
        ],
    ] {
        let mut catalogue = catalogue();
        let mut changes = source(vec![info(200), info(200)], vec![(100, page(200, events))]);
        assert!(catalogue.refresh(&mut changes, 1, || false).is_err());
        assert!(catalogue.search("other", 1).is_err());
    }
}

#[test]
fn distinct_reference_sequence_bits_are_not_conflated() {
    let mut catalogue = catalogue();
    let reused = 0x0001_0000_0000_000b;
    let mut changes = source(
        vec![info(200), info(200)],
        vec![(
            100,
            page(
                200,
                vec![
                    event(11, 5, 110, FILE_DELETE, "old.txt"),
                    event(reused, 5, 120, FILE_CREATE, "new.txt"),
                ],
            ),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut changes, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert!(ids(&catalogue, "old", 1).is_empty());
    assert_eq!(ids(&catalogue, "new", 1), [reused]);
}

// Opt-in release-profile benchmark, invoked explicitly by CI. Simulated
// decoded journal pages only; no filesystem or kernel I/O.
#[test]
#[ignore = "run explicitly in release profile for synthetic timing"]
fn benchmark_live_delta() {
    use std::hint::black_box;
    use std::time::{Duration, Instant};

    const COUNT: u64 = 1_000_000;
    const SAMPLES: usize = 21;
    let mut builder = VolumeIndexBuilder::new(IndexLimits {
        max_records: COUNT as u32,
        max_name_units: (COUNT * 64) as u32,
        max_folded_bytes: (COUNT * 128) as u32,
    });
    for file in 1..=COUNT {
        let name: Vec<_> = format!("base-{file:07}.txt").encode_utf16().collect();
        builder.push(file, 5, 0, &name).unwrap();
    }
    let mut catalogue = LiveCatalogue::new(
        builder.finish(),
        INITIAL,
        DeltaLimits {
            max_changed_files: 10_000,
            max_name_units: 1_000_000,
            max_folded_bytes: 1_000_000,
        },
    )
    .unwrap();

    let mut cursor = INITIAL.next_usn;
    let mut events = Vec::new();
    for file in 1..=5_000 {
        events.push(event(
            file,
            5,
            cursor,
            FILE_DELETE,
            &format!("base-{file:07}.txt"),
        ));
        cursor += 1;
    }
    for file in 5_001..=7_500 {
        events.push(event(
            file,
            5,
            cursor,
            RENAME_OLD_NAME,
            &format!("base-{file:07}.txt"),
        ));
        cursor += 1;
        events.push(event(
            file,
            9,
            cursor,
            RENAME_NEW_NAME,
            &format!("renamed-{file:07}.txt"),
        ));
        cursor += 1;
    }
    for file in COUNT + 1..=COUNT + 2_500 {
        events.push(event(
            file,
            5,
            cursor,
            FILE_CREATE,
            &format!("created-{file:07}.txt"),
        ));
        cursor += 1;
    }

    let event_count = events.len();
    let tail = cursor;
    let mut events = events.into_iter();
    let mut pages = Vec::new();
    let mut start = INITIAL.next_usn;
    loop {
        let records: Vec<_> = events.by_ref().take(100).collect();
        if records.is_empty() {
            break;
        }
        let next = records.last().unwrap().record.usn + 1;
        pages.push((start, page(next, records)));
        start = next;
    }
    let page_count = pages.len();
    let mut simulated = source(vec![info(tail); page_count + 1], pages);

    let started = Instant::now();
    assert_eq!(
        catalogue
            .refresh(&mut simulated, page_count, || false)
            .unwrap(),
        RefreshStatus::CaughtUp
    );
    let apply_ms = started.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(catalogue.base.len(), COUNT as usize);
    assert_eq!(catalogue.edits.len(), 10_000);
    assert_eq!(catalogue.checkpoint().unwrap().next_usn, tail);
    assert!(simulated.pages.is_empty());
    assert!(simulated.infos.is_empty());
    assert!(ids(&catalogue, "base-0000001.txt", 1).is_empty());
    assert!(ids(&catalogue, "base-0005001.txt", 1).is_empty());
    assert_eq!(ids(&catalogue, "renamed-0005001.txt", 1), [5001]);
    assert_eq!(ids(&catalogue, "created-1002500.txt", 1), [COUNT + 2500]);
    println!(
        "BENCH live os={} arch={} base={COUNT} changed_files=10000 events={event_count} pages={page_count} apply_ms={apply_ms:.4}",
        std::env::consts::OS,
        std::env::consts::ARCH,
    );

    for (label, query, expected) in [
        ("deleted", "base-0000001.txt", vec![]),
        ("renamed", "renamed-0007500.txt", vec![7500]),
        ("created", "created-1002500.txt", vec![COUNT + 2500]),
        ("unchanged", "base-1000000.txt", vec![COUNT]),
    ] {
        assert_eq!(ids(&catalogue, query, 1), expected);
        drop(black_box(catalogue.search(query, 1).unwrap()));
        let mut samples = [Duration::ZERO; SAMPLES];
        for sample in &mut samples {
            let started = Instant::now();
            drop(black_box(catalogue.search(black_box(query), 1).unwrap()));
            *sample = started.elapsed();
        }
        samples.sort_unstable();
        let p95 = samples[(SAMPLES * 95).div_ceil(100) - 1].as_secs_f64() * 1000.0;
        println!("BENCH live_query={label} p95_ms={p95:.4}");
    }
}

const PATH_ROOT: u64 = 0x0005_0000_0000_0005;
const PATH_DIR: u64 = 0x0002_0000_0000_0040;
const PATH_LEAF: u64 = 0x0003_0000_0000_0041;
const PATH_NEW_DIR: u64 = 0x0004_0000_0000_0042;

fn path_catalogue() -> LiveCatalogue {
    let mut builder = VolumeIndexBuilder::new(IndexLimits {
        max_records: 10,
        max_name_units: 100,
        max_folded_bytes: 100,
    });
    for (file, parent, attributes, name) in [
        (PATH_LEAF, PATH_DIR, 0, "fixture.txt"),
        (PATH_ROOT, PATH_ROOT, 0x10, "."),
        (PATH_DIR, PATH_ROOT, 0x10, "original"),
    ] {
        builder
            .push(
                file,
                parent,
                attributes,
                &name.encode_utf16().collect::<Vec<_>>(),
            )
            .unwrap();
    }
    LiveCatalogue::new(builder.finish(), INITIAL, delta_limits()).unwrap()
}

fn path_for(catalogue: &LiveCatalogue, file: u64) -> Result<Vec<u16>, CandidateError> {
    catalogue
        .resolve_candidate(
            FileReference(PATH_ROOT),
            FileReference(file),
            PathLimits::default(),
        )?
        .relative_utf16()
}

#[test]
fn descendant_path_uses_live_parent_rename_move_and_delete() {
    let mut catalogue = path_catalogue();
    assert_eq!(
        path_for(&catalogue, PATH_LEAF),
        Err(CandidateError::NotCaughtUp)
    );
    let mut initial = source(vec![info(100)], vec![]);
    assert_eq!(
        catalogue.refresh(&mut initial, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert_eq!(
        path_for(&catalogue, PATH_LEAF).unwrap(),
        "original\\fixture.txt".encode_utf16().collect::<Vec<_>>()
    );

    let mut rename = source(
        vec![info(200), info(200)],
        vec![(
            100,
            page(
                200,
                vec![
                    event(PATH_NEW_DIR, PATH_ROOT, 101, FILE_CREATE, "outer"),
                    event(PATH_DIR, PATH_ROOT, 102, RENAME_OLD_NAME, "original"),
                    event(PATH_DIR, PATH_NEW_DIR, 103, RENAME_NEW_NAME, "renamed"),
                ],
            ),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut rename, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert_eq!(
        path_for(&catalogue, PATH_LEAF).unwrap(),
        "outer\\renamed\\fixture.txt"
            .encode_utf16()
            .collect::<Vec<_>>()
    );
    let candidate = catalogue
        .resolve_candidate(
            FileReference(PATH_ROOT),
            FileReference(PATH_LEAF),
            PathLimits::default(),
        )
        .unwrap();
    assert_eq!(candidate.components()[0].file, FileReference(PATH_NEW_DIR));
    assert_eq!(candidate.components()[1].file, FileReference(PATH_DIR));
    // The leaf itself was not edited; its parent chain came entirely from current state.
    assert!(!catalogue.edits.contains_key(&PATH_LEAF));

    let mut delete = source(
        vec![info(300), info(300)],
        vec![(
            200,
            page(
                300,
                vec![event(PATH_DIR, PATH_NEW_DIR, 201, FILE_DELETE, "renamed")],
            ),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut delete, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert_eq!(
        path_for(&catalogue, PATH_LEAF),
        Err(CandidateError::MissingReference)
    );
}

#[test]
fn pending_rename_and_reparse_change_block_path_candidates() {
    let mut catalogue = path_catalogue();
    let mut pending = source(
        vec![info(150), info(150)],
        vec![(
            100,
            page(
                150,
                vec![event(PATH_DIR, PATH_ROOT, 110, RENAME_OLD_NAME, "original")],
            ),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut pending, 1, || false).unwrap(),
        RefreshStatus::AwaitingRename
    );
    assert_eq!(
        path_for(&catalogue, PATH_LEAF),
        Err(CandidateError::NotCaughtUp)
    );

    let mut renamed = source(
        vec![info(200), info(200)],
        vec![(
            150,
            page(
                200,
                vec![event(PATH_DIR, PATH_ROOT, 151, RENAME_NEW_NAME, "renamed")],
            ),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut renamed, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert!(path_for(&catalogue, PATH_LEAF).is_ok());

    let mut changed = event(PATH_DIR, PATH_ROOT, 201, REPARSE_POINT_CHANGE, "renamed");
    changed.record.attributes = 0x410;
    let mut reparse = source(
        vec![info(300), info(300)],
        vec![(200, page(300, vec![changed]))],
    );
    assert!(catalogue.refresh(&mut reparse, 1, || false).is_err());
    assert_eq!(
        path_for(&catalogue, PATH_LEAF),
        Err(CandidateError::CatalogueInvalid)
    );
    assert!(catalogue.search("fixture", 1).is_err());
}

#[test]
fn deleted_leaf_never_falls_back_to_base_or_reused_reference() {
    let mut catalogue = path_catalogue();
    let reused = PATH_LEAF ^ (1 << 48);
    let mut changes = source(
        vec![info(200), info(200)],
        vec![(
            100,
            page(
                200,
                vec![
                    event(PATH_LEAF, PATH_DIR, 101, FILE_DELETE, "fixture.txt"),
                    event(reused, PATH_DIR, 102, FILE_CREATE, "new.txt"),
                ],
            ),
        )],
    );
    assert_eq!(
        catalogue.refresh(&mut changes, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert_eq!(
        path_for(&catalogue, PATH_LEAF),
        Err(CandidateError::MissingReference)
    );
    assert_eq!(
        path_for(&catalogue, reused).unwrap(),
        "original\\new.txt".encode_utf16().collect::<Vec<_>>()
    );
}

#[test]
#[ignore = "run explicitly in release profile for synthetic parent-lookup timing"]
fn benchmark_candidate_paths() {
    use std::hint::black_box;
    use std::time::{Duration, Instant};

    const COUNT: u64 = 1_000_000;
    const DIRS: u64 = 1_000;
    const FILES: u64 = COUNT - DIRS - 1;
    const DIR_START: u64 = 0x0001_0000_0000_0100;
    const FILE_START: u64 = 0x0001_0000_0010_0000;
    const RESULTS: u64 = 200;
    const SAMPLES: u64 = 21;
    let mut builder = VolumeIndexBuilder::new(IndexLimits {
        max_records: COUNT as u32,
        max_name_units: (COUNT * 32) as u32,
        max_folded_bytes: (COUNT * 32) as u32,
    });
    builder.push(PATH_ROOT, PATH_ROOT, 0x10, &[46]).unwrap();
    for index in 0..DIRS {
        let name: Vec<_> = format!("d-{index:04}").encode_utf16().collect();
        builder
            .push(DIR_START + index, PATH_ROOT, 0x10, &name)
            .unwrap();
    }
    for index in 0..FILES {
        let name: Vec<_> = format!("f-{index:07}.txt").encode_utf16().collect();
        builder
            .push(FILE_START + index, DIR_START + index % DIRS, 0, &name)
            .unwrap();
    }
    let base = builder.finish();
    let start = Instant::now();
    let mut catalogue = LiveCatalogue::new(base, INITIAL, delta_limits()).unwrap();
    let build = start.elapsed();
    let mut initial = source(vec![info(100)], vec![]);
    assert_eq!(
        catalogue.refresh(&mut initial, 1, || false).unwrap(),
        RefreshStatus::CaughtUp
    );
    assert_eq!(catalogue.base.len(), COUNT as usize);
    let mut samples: Vec<Duration> = Vec::new();
    for sample in 0..SAMPLES {
        let start = Instant::now();
        for item in 0..RESULTS {
            let index = (sample * 9973 + item * 7919) % FILES;
            let file = FILE_START + index;
            let candidate = catalogue
                .resolve_candidate(
                    FileReference(PATH_ROOT),
                    FileReference(file),
                    PathLimits::default(),
                )
                .unwrap();
            assert_eq!(candidate.components().len(), 2);
            assert_eq!(candidate.components()[1].file, FileReference(file));
            black_box(candidate.relative_utf16().unwrap());
        }
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
    println!(
        "BENCH paths os={} arch={} base={} batch={} samples={} lookup_bytes={} lookup_build_ms={:.4} batch_p95_ms={:.4}",
        std::env::consts::OS, std::env::consts::ARCH, COUNT, RESULTS, SAMPLES,
        catalogue.reference_lookup_bytes(), build.as_secs_f64() * 1000.0, p95.as_secs_f64() * 1000.0,
    );
}

mod publication {
    use super::*;
    use crate::path::CandidatePath;
    use crate::publication::{publish, PublicationError, PublicationLimits, PublishedResults};
    use crate::verification::VerificationError;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn fixture() -> LiveCatalogue {
        let mut builder = VolumeIndexBuilder::new(IndexLimits {
            max_records: 20,
            max_name_units: 1000,
            max_folded_bytes: 1000,
        });
        for (file, parent, attributes, name) in [
            (PATH_ROOT, PATH_ROOT, 0x10, "."),
            (1, PATH_ROOT, 0, "denied.txt"),
            (2, 99, 0, "missing.txt"),
            (3, PATH_ROOT, 0x400, "reparse.txt"),
            (4, PATH_ROOT, 0, "keep.txt"),
            (5, PATH_ROOT, 0, "delete.txt"),
            (6, PATH_ROOT, 0, "old.txt"),
        ] {
            builder
                .push(
                    file,
                    parent,
                    attributes,
                    &name.encode_utf16().collect::<Vec<_>>(),
                )
                .unwrap();
        }
        LiveCatalogue::new(builder.finish(), INITIAL, delta_limits()).unwrap()
    }

    fn ready() -> LiveCatalogue {
        let mut catalogue = fixture();
        let mut changes = source(
            vec![info(200), info(200)],
            vec![(
                100,
                page(
                    200,
                    vec![
                        event(5, PATH_ROOT, 101, FILE_DELETE, "delete.txt"),
                        event(6, PATH_ROOT, 102, RENAME_OLD_NAME, "old.txt"),
                        event(6, PATH_ROOT, 103, RENAME_NEW_NAME, "ÇÖZÜM.txt"),
                        event(7, PATH_ROOT, 104, FILE_CREATE, "new.txt"),
                    ],
                ),
            )],
        );
        assert_eq!(
            catalogue.refresh(&mut changes, 1, || false).unwrap(),
            RefreshStatus::CaughtUp
        );
        catalogue
    }

    fn run(
        catalogue: &LiveCatalogue,
        query: &str,
        limits: PublicationLimits,
        cancel: &AtomicBool,
        verify: impl FnMut(&CandidatePath<'_>) -> Result<(), VerificationError>,
    ) -> Result<PublishedResults, PublicationError> {
        publish(
            catalogue,
            FileReference(PATH_ROOT),
            query,
            limits,
            cancel,
            verify,
        )
    }

    fn names(results: &PublishedResults) -> Vec<String> {
        results
            .paths()
            .iter()
            .map(|path| String::from_utf16(path).unwrap())
            .collect()
    }

    #[test]
    fn denied_and_invalid_candidates_do_not_consume_result_slots() {
        let catalogue = ready();
        let cancel = AtomicBool::new(false);
        let mut observed = Vec::new();
        let result = run(
            &catalogue,
            ".txt",
            PublicationLimits {
                max_results: 2,
                ..PublicationLimits::default()
            },
            &cancel,
            |path| {
                let file = path.components().last().unwrap().file.0;
                observed.push(file);
                if file == 1 {
                    Err(VerificationError::AccessDenied)
                } else {
                    Ok(())
                }
            },
        )
        .unwrap();
        // Missing parent and reparse never reach native verification; renamed
        // base and tombstone are suppressed; delta rows retain insertion order.
        assert_eq!(observed, [1, 4, 6]);
        assert_eq!(names(&result), ["keep.txt", "ÇÖZÜM.txt"]);
        let shared = result.into_relative_paths();
        assert_eq!(
            shared.paths(),
            &[
                "keep.txt".encode_utf16().collect::<Vec<_>>(),
                "ÇÖZÜM.txt".encode_utf16().collect::<Vec<_>>(),
            ]
        );
    }

    #[test]
    fn denied_rows_and_no_matches_have_the_same_empty_result_shape() {
        let catalogue = ready();
        let cancel = AtomicBool::new(false);
        for query in ["denied", "not-present"] {
            let result = run(
                &catalogue,
                query,
                PublicationLimits::default(),
                &cancel,
                |_| Err(VerificationError::AccessDenied),
            )
            .unwrap();
            assert!(result.paths().is_empty());
        }
    }

    #[test]
    fn work_budget_counts_invalid_and_denied_current_matches() {
        let catalogue = ready();
        let cancel = AtomicBool::new(false);
        let mut calls = 0;
        let result = run(
            &catalogue,
            ".txt",
            PublicationLimits {
                max_candidates: 3,
                ..PublicationLimits::default()
            },
            &cancel,
            |_| {
                calls += 1;
                Err(VerificationError::AccessDenied)
            },
        )
        .unwrap();
        assert_eq!(calls, 1);
        assert!(result.paths().is_empty());
    }

    #[test]
    fn total_path_budget_stops_at_whole_verified_rows() {
        let catalogue = ready();
        let cancel = AtomicBool::new(false);
        let result = run(
            &catalogue,
            ".txt",
            PublicationLimits {
                max_result_units: 8,
                ..PublicationLimits::default()
            },
            &cancel,
            |path| {
                if path.components().last().unwrap().file.0 == 1 {
                    Err(VerificationError::AccessDenied)
                } else {
                    Ok(())
                }
            },
        )
        .unwrap();
        assert_eq!(names(&result), ["keep.txt"]);
    }

    #[test]
    fn fatal_verification_errors_discard_previously_verified_rows() {
        let catalogue = ready();
        let cancel = AtomicBool::new(false);
        for error in [
            VerificationError::NotNormalUser,
            VerificationError::InvalidVolumeRoot,
            VerificationError::UnboundRoot,
            VerificationError::Allocation,
            VerificationError::Cancelled,
        ] {
            let mut calls = 0;
            let result = run(
                &catalogue,
                ".txt",
                PublicationLimits::default(),
                &cancel,
                |_| {
                    calls += 1;
                    if calls == 1 {
                        Ok(())
                    } else {
                        Err(error)
                    }
                },
            );
            assert_eq!(calls, 2);
            assert_eq!(
                result.err(),
                Some(if error == VerificationError::Cancelled {
                    PublicationError::Cancelled
                } else {
                    PublicationError::Unavailable
                })
            );
        }
    }

    #[test]
    fn cancellation_after_first_verified_row_discards_the_batch() {
        let catalogue = ready();
        let cancel = AtomicBool::new(false);
        let mut calls = 0;
        let result = run(
            &catalogue,
            ".txt",
            PublicationLimits::default(),
            &cancel,
            |_| {
                calls += 1;
                if calls == 2 {
                    cancel.store(true, Ordering::Relaxed);
                }
                Ok(())
            },
        );
        assert_eq!(calls, 2);
        assert_eq!(result.err(), Some(PublicationError::Cancelled));
    }

    #[test]
    fn rejects_invalid_bounds_and_query_before_verification() {
        let catalogue = ready();
        let cancel = AtomicBool::new(false);
        let default = PublicationLimits::default();
        for limits in [
            PublicationLimits {
                max_results: 0,
                ..default
            },
            PublicationLimits {
                max_results: 1001,
                ..default
            },
            PublicationLimits {
                max_candidates: 0,
                ..default
            },
            PublicationLimits {
                max_candidates: 10_001,
                ..default
            },
            PublicationLimits {
                max_result_units: 0,
                ..default
            },
            PublicationLimits {
                max_result_units: usize::MAX,
                ..default
            },
            PublicationLimits {
                path: PathLimits {
                    max_depth: 0,
                    ..default.path
                },
                ..default
            },
        ] {
            assert_eq!(
                run(&catalogue, ".txt", limits, &cancel, |_| panic!(
                    "invalid request verified"
                ))
                .err(),
                Some(PublicationError::InvalidRequest)
            );
        }
        assert_eq!(
            run(&catalogue, &"q".repeat(1025), default, &cancel, |_| panic!(
                "oversized query verified"
            ))
            .err(),
            Some(PublicationError::InvalidRequest)
        );
    }

    #[test]
    fn pending_and_invalid_catalogues_do_not_publish() {
        let mut catalogue = fixture();
        let cancel = AtomicBool::new(false);
        let limits = PublicationLimits::default();
        assert_eq!(
            run(&catalogue, ".txt", limits, &cancel, |_| panic!(
                "pending catalogue verified"
            ))
            .err(),
            Some(PublicationError::Unavailable)
        );
        let mut changes = source(
            vec![info(200), info(200)],
            vec![(
                100,
                page(
                    200,
                    vec![event(1, PATH_ROOT, 101, HARD_LINK_CHANGE, "denied.txt")],
                ),
            )],
        );
        assert!(catalogue.refresh(&mut changes, 1, || false).is_err());
        assert_eq!(
            run(&catalogue, ".txt", limits, &cancel, |_| panic!(
                "invalid catalogue verified"
            ))
            .err(),
            Some(PublicationError::Unavailable)
        );
    }

    #[test]
    fn empty_query_verifies_nothing_and_bad_root_fails_closed() {
        let catalogue = ready();
        let cancel = AtomicBool::new(false);
        let limits = PublicationLimits::default();
        assert!(run(&catalogue, "", limits, &cancel, |_| panic!(
            "empty query verified"
        ))
        .unwrap()
        .paths()
        .is_empty());
        assert_eq!(
            publish(
                &catalogue,
                FileReference(99),
                ".txt",
                limits,
                &cancel,
                |_| panic!("bad root verified")
            )
            .err(),
            Some(PublicationError::Unavailable)
        );
    }
}

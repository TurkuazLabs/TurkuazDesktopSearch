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

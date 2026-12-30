// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/search-core/src/compact/tests.rs
// Amac: Kompakt indeks davranisini sentetik girdilerle sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Kimlik, Unicode, limit, arama esdegerligi ve maske dogrulugu.
// Bagimli Oldugu Katman: Search Core

use super::*;

fn limits() -> IndexLimits {
    IndexLimits {
        max_records: 100,
        max_name_units: 10_000,
        max_folded_bytes: 10_000,
    }
}

fn add(builder: &mut VolumeIndexBuilder, file: u64, name: &str) {
    builder
        .push(file, 5, 0, &name.encode_utf16().collect::<Vec<_>>())
        .unwrap();
}

fn ordinals(index: &VolumeIndex, query: &str, limit: usize) -> Vec<usize> {
    index
        .search(query, limit)
        .iter()
        .map(|entry| entry.ordinal)
        .collect()
}

#[test]
fn preserves_full_references_raw_names_and_duplicate_identity() {
    let mut builder = VolumeIndexBuilder::new(limits());
    let raw = [0x00c7, 0xd800, 0x0058];
    let file = 0x007f_0000_0000_0020;
    let parent = 0x001c_0000_0000_0005;
    assert_eq!(builder.push(file, parent, 0x10, &raw).unwrap(), 0);
    assert_eq!(builder.push(file, parent, 0, &[65]).unwrap(), 1);
    let index = builder.finish();
    assert_eq!(index.len(), 2);
    let entry = index.get(0).unwrap();
    assert_eq!(entry.file, file);
    assert_eq!(entry.parent, parent);
    assert_eq!(entry.attributes, 0x10);
    assert_eq!(entry.name, raw);
    assert_eq!(index.get(1).unwrap().file, file);
    assert_eq!(ordinals(&index, "ç�x", 10), [0]);
    assert!(index.get(2).is_none());
}

#[test]
fn preserves_order_limit_and_empty_behavior() {
    let mut builder = VolumeIndexBuilder::new(limits());
    add(&mut builder, 10, "ALPHA.txt");
    add(&mut builder, 11, "alpha2.txt");
    add(&mut builder, 12, "");
    add(&mut builder, 13, "Beta.txt");
    let index = builder.finish();
    assert_eq!(ordinals(&index, "aLpHa", 1), [0]);
    assert_eq!(ordinals(&index, "alpha", 10), [0, 1]);
    assert!(ordinals(&index, "", 100).is_empty());
    assert!(ordinals(&index, "alpha", 0).is_empty());
    assert!(index.get(2).unwrap().name.is_empty());
    assert!(!index.is_empty());
    assert!(VolumeIndexBuilder::new(limits()).finish().is_empty());
}

#[test]
fn matches_reference_scan_for_mixed_unicode_and_short_queries() {
    let names = [
        "FATURA.PDF",
        "ÇÖZÜM.txt",
        "İstanbul",
        "Istanbul",
        "ΟΣ",
        "ΟΣΑ",
        "emoji-🧩",
        "a",
        "AaA",
        "zzzz",
        "alpha_beta.alpha",
        "",
    ];
    let mut builder = VolumeIndexBuilder::new(limits());
    for (ordinal, name) in names.iter().enumerate() {
        add(&mut builder, ordinal as u64, name);
    }
    let index = builder.finish();
    for query in [
        "a", "A", "α", "Σ", "ος", "Ο", "i", "İ", "ç", "çöz", "🧩", ".txt", "zz", "alpha", "xyz",
        "", "_",
    ] {
        for limit in [0, 1, 3, 100] {
            let expected: Vec<_> = names
                .iter()
                .enumerate()
                .filter(|(_, name)| {
                    !query.is_empty() && name.to_lowercase().contains(&query.to_lowercase())
                })
                .take(limit)
                .map(|(ordinal, _)| ordinal)
                .collect();
            assert_eq!(ordinals(&index, query, limit), expected);
        }
    }
}

#[test]
fn checks_every_substring_of_a_mixed_name() {
    let name = "Fatura-Çözüm-2026-🧩.PDF";
    let mut builder = VolumeIndexBuilder::new(limits());
    add(&mut builder, 1, name);
    let index = builder.finish();
    let folded = name.to_lowercase();
    let offsets: Vec<_> = folded
        .char_indices()
        .map(|(offset, _)| offset)
        .chain(std::iter::once(folded.len()))
        .collect();
    for (i, start) in offsets.iter().enumerate() {
        for end in offsets.iter().skip(i + 1) {
            assert_eq!(ordinals(&index, &folded[*start..*end], 1), [0]);
        }
    }
}

#[test]
fn mask_collisions_do_not_create_false_results() {
    // These names may have the same mask but cannot pass exact matching.
    let mut builder = VolumeIndexBuilder::new(limits());
    add(&mut builder, 1, "ab");
    let index = builder.finish();
    assert_eq!(gram_mask(b"ab"), gram_mask(b"bs"));
    assert!(ordinals(&index, "bs", 10).is_empty());
    assert!(ordinals(&index, "ba", 10).is_empty());
    assert!(ordinals(&index, "abc", 10).is_empty());
}

#[test]
fn limit_failures_leave_existing_entries_unchanged() {
    for (limits, expected) in [
        (
            IndexLimits {
                max_records: 1,
                ..limits()
            },
            IndexLimit::Records,
        ),
        (
            IndexLimits {
                max_name_units: 2,
                ..limits()
            },
            IndexLimit::NamePool,
        ),
        (
            IndexLimits {
                max_folded_bytes: 2,
                ..limits()
            },
            IndexLimit::FoldedPool,
        ),
    ] {
        let mut builder = VolumeIndexBuilder::new(limits);
        add(&mut builder, 1, "a");
        assert!(matches!(
            builder.push(2, 5, 0, &[65, 66]),
            Err(IndexError::Limit(limit)) if limit == expected
        ));
        let index = builder.finish();
        assert_eq!(index.len(), 1);
        assert_eq!(index.get(0).unwrap().name, [97]);
        assert_eq!(ordinals(&index, "a", 10), [0]);
    }
}

#[test]
fn rejects_name_larger_than_v2_can_represent() {
    let mut builder = VolumeIndexBuilder::new(limits());
    let name = vec![65; MAX_NAME_UNITS + 1];
    assert!(matches!(
        builder.push(1, 5, 0, &name),
        Err(IndexError::Limit(IndexLimit::Name))
    ));
    assert!(builder.finish().is_empty());
}

#[test]
fn rejects_offset_overflow_before_storage_mutation() {
    assert!(matches!(
        checked_end(usize::MAX, 1, u32::MAX, IndexLimit::NamePool),
        Err(IndexError::Limit(IndexLimit::NamePool))
    ));
    assert!(matches!(
        checked_end(u32::MAX as usize, 1, u32::MAX, IndexLimit::FoldedPool),
        Err(IndexError::Limit(IndexLimit::FoldedPool))
    ));
}

#[test]
fn reports_owned_capacity_for_shared_pools() {
    let mut builder = VolumeIndexBuilder::new(limits());
    for file in 0..100 {
        add(&mut builder, file, "A.txt");
    }
    let index = builder.finish();
    let minimum = size_of::<VolumeIndex>()
        + 100 * (size_of::<Metadata>() + size_of::<SearchKey>() + 5 * 2 + 5);
    assert!(index.allocated_bytes() >= minimum);
}

#[test]
fn unicode_expansion_is_checked_against_folded_pool_limit() {
    let mut builder = VolumeIndexBuilder::new(IndexLimits {
        max_folded_bytes: 2,
        ..limits()
    });
    assert!(matches!(
        builder.push(1, 5, 0, &[0x0130]),
        Err(IndexError::Limit(IndexLimit::FoldedPool))
    ));
    assert!(builder.finish().is_empty());
}

#[test]
fn applies_overlay_filter_before_result_limit() {
    let mut builder = VolumeIndexBuilder::new(limits());
    add(&mut builder, 10, "same.txt");
    add(&mut builder, 11, "same2.txt");
    add(&mut builder, 12, "same3.txt");
    let index = builder.finish();
    let results = index.search_where("same", 1, |entry| entry.file != 10);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].file, 11);
}

#[test]
fn streaming_matches_preserve_order_and_stop_without_collecting() {
    let mut builder = VolumeIndexBuilder::new(limits());
    add(&mut builder, 1, "Alpha.txt");
    add(&mut builder, 2, "other.bin");
    add(&mut builder, 3, "ALPHA2.txt");
    let index = builder.finish();
    let mut observed = Vec::new();
    assert_eq!(
        index.visit_matches(
            "alpha",
            || false,
            |entry| {
                observed.push(entry.ordinal);
                true
            },
        ),
        MatchVisit::Complete
    );
    assert_eq!(observed, [0, 2]);
    assert_eq!(
        index.visit_matches("alpha", || false, |_| false),
        MatchVisit::Stopped
    );
}

#[test]
fn streaming_checks_cancellation_even_without_matching_records() {
    let mut builder = VolumeIndexBuilder::new(IndexLimits {
        max_records: 1024,
        max_name_units: 10_000,
        max_folded_bytes: 10_000,
    });
    for file in 0..1024 {
        add(&mut builder, file, "sample");
    }
    let index = builder.finish();
    let mut polls = 0;
    assert_eq!(
        index.visit_matches(
            "absent",
            || {
                polls += 1;
                polls >= 3
            },
            |_| panic!("nonmatching record visited"),
        ),
        MatchVisit::Cancelled
    );
    assert_eq!(polls, 3);
    assert_eq!(
        index.visit_matches("", || true, |_| panic!("empty query visited")),
        MatchVisit::Cancelled
    );
}

// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/search-core/benches/compact_index.rs
// Amac: Bir milyon sentetik kayitta kompakt indeks performansini olcer.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Esdeger heap tabanli dogruluk referansiyla karsilastirma.
// Bagimli Oldugu Katman: Search Core

use std::hint::black_box;
use std::mem::size_of;
use std::time::{Duration, Instant};
use turkuaz_search_core::{EntryRef, IndexLimits, VolumeIndexBuilder};

const COUNT: usize = 1_000_000;
const RESULT_LIMIT: usize = 100;
const SAMPLES: usize = 21;

struct HeapEntry {
    file: u64,
    parent: u64,
    attributes: u32,
    name: Vec<u16>,
    folded: String,
}

fn fixture_name(ordinal: usize) -> String {
    if ordinal == COUNT - 1 {
        return format!("unique-last-entry-{ordinal:07}.z");
    }
    match ordinal % 6 {
        0 => format!("invoice-{ordinal:07}.pdf"),
        1 => format!("vacation-photo-{ordinal:07}.jpg"),
        2 => format!("project-report-{ordinal:07}.docx"),
        3 => format!("ÇÖZÜM-{ordinal:07}.txt"),
        4 => format!("archive-{ordinal:07}.zip"),
        _ => format!("source-{ordinal:07}.rs"),
    }
}

fn heap_search<'a>(heap: &'a [HeapEntry], query: &str) -> Vec<EntryRef<'a>> {
    let folded = query.to_lowercase();
    heap.iter()
        .enumerate()
        .filter(|(_, entry)| entry.folded.contains(folded.as_str()))
        .take(RESULT_LIMIT)
        .map(|(ordinal, entry)| EntryRef {
            ordinal,
            file: entry.file,
            parent: entry.parent,
            attributes: entry.attributes,
            name: &entry.name,
        })
        .collect()
}

fn heap_allocated_bytes(heap: &Vec<HeapEntry>) -> usize {
    size_of::<Vec<HeapEntry>>()
        + heap.capacity() * size_of::<HeapEntry>()
        + heap
            .iter()
            .map(|entry| entry.name.capacity() * size_of::<u16>() + entry.folded.capacity())
            .sum::<usize>()
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn measure(mut run: impl FnMut()) -> (f64, f64) {
    run(); // Untimed warmup.
    let mut samples = [Duration::ZERO; SAMPLES];
    for sample in &mut samples {
        let start = Instant::now();
        run();
        *sample = start.elapsed();
    }
    samples.sort_unstable();
    // Nearest-rank percentile, with 21 samples.
    (
        ms(samples[SAMPLES / 2]),
        ms(samples[(SAMPLES * 95).div_ceil(100) - 1]),
    )
}

fn main() {
    let started = Instant::now();
    let mut builder = VolumeIndexBuilder::new(IndexLimits {
        max_records: COUNT as u32,
        max_name_units: (COUNT * 64) as u32,
        max_folded_bytes: (COUNT * 128) as u32,
    });
    for ordinal in 0..COUNT {
        let name: Vec<u16> = fixture_name(ordinal).encode_utf16().collect();
        builder.push(ordinal as u64 + 1, 5, 0, &name).unwrap();
    }
    let compact = builder.finish();
    let compact_build = started.elapsed();

    let started = Instant::now();
    let mut heap = Vec::new();
    for ordinal in 0..COUNT {
        let name: Vec<u16> = fixture_name(ordinal).encode_utf16().collect();
        let folded = String::from_utf16_lossy(&name).to_lowercase();
        heap.push(HeapEntry {
            file: ordinal as u64 + 1,
            parent: 5,
            attributes: 0,
            name,
            folded,
        });
    }
    let heap_build = started.elapsed();
    assert_eq!(compact.len(), COUNT);
    println!(
        "BENCH environment os={} arch={} entries={COUNT} limit={RESULT_LIMIT} samples={SAMPLES}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    println!(
        "BENCH compact build_ms={:.3} owned_bytes={}",
        ms(compact_build),
        compact.allocated_bytes()
    );
    println!(
        "BENCH heap build_ms={:.3} owned_bytes={}",
        ms(heap_build),
        heap_allocated_bytes(&heap)
    );

    for (label, query, expected_count) in [
        ("common", "invoice", RESULT_LIMIT),
        ("late_hit", "unique-last-entry", 1),
        ("missing", "never-present", 0),
        ("short_missing", "w", 0),
        ("unicode", "çözüm", RESULT_LIMIT),
    ] {
        let expected = heap_search(&heap, query);
        let actual = compact.search(query, RESULT_LIMIT);
        assert_eq!(expected.len(), expected_count, "fixture count mismatch");
        assert_eq!(actual.len(), expected.len());
        for (actual, expected) in actual.iter().zip(&expected) {
            assert_eq!(actual.ordinal, expected.ordinal);
            assert_eq!(actual.file, expected.file);
            assert_eq!(actual.parent, expected.parent);
            assert_eq!(actual.attributes, expected.attributes);
            assert_eq!(actual.name, expected.name);
        }

        let (compact_p50, compact_p95) = measure(|| {
            drop(black_box(compact.search(black_box(query), RESULT_LIMIT)));
        });
        let (heap_p50, heap_p95) = measure(|| {
            drop(black_box(heap_search(&heap, black_box(query))));
        });
        println!(
            "BENCH query={label} matches={} compact_p50_ms={compact_p50:.4} compact_p95_ms={compact_p95:.4} heap_p50_ms={heap_p50:.4} heap_p95_ms={heap_p95:.4}",
            actual.len()
        );
    }
}

// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/search-core/src/query/tests.rs
// Amac: Sorgu bicimi ve eslestirme regresyonlarini sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.07 sentetik, platform bagimsiz testler.
// Bagimli Oldugu Katman: Search Core

use super::*;
use crate::{MatchVisit, SearchIndex};
use std::path::PathBuf;

fn matches(text: &str, case: CaseMode, name: &str) -> bool {
    NameQuery::parse(text, case)
        .unwrap()
        .matches(Path::new(name), &NameKeys::new(name))
}

#[test]
fn and_terms_and_quoted_phrase_match_only_filename() {
    assert!(matches("fatura 2026", CaseMode::Unicode, "2026_fatura.pdf"));
    assert!(!matches("fatura 2026", CaseMode::Unicode, "fatura.pdf"));
    assert!(matches(
        "\"ocak raporu\" ext:pdf",
        CaseMode::Unicode,
        "2026 Ocak Raporu.PDF"
    ));
    assert!(!matches(
        "\"ocak raporu\"",
        CaseMode::Unicode,
        "ocak-aylik-raporu.pdf"
    ));
    assert!(!NameQuery::parse("ancestor", CaseMode::Unicode)
        .unwrap()
        .matches(Path::new("ancestor/photo.jpg"), &NameKeys::new("photo.jpg")));
}

#[test]
fn extension_or_and_glob_anchoring() {
    assert!(matches("ext:.pdf,xlsx", CaseMode::Unicode, "FATURA.PDF"));
    assert!(matches("EXT:pdf,xlsx", CaseMode::Unicode, "FATURA.XLSX"));
    assert!(!matches("ext:pdf", CaseMode::Unicode, "fatura.pdf.bak"));
    assert!(!matches("ext:pdf", CaseMode::Unicode, ".pdf"));
    assert!(matches("*.pdf", CaseMode::Unicode, "a.PDF"));
    assert!(!matches("*.pdf", CaseMode::Unicode, "a.pdf.bak"));
    assert!(matches("rapor?.pdf", CaseMode::Unicode, "Raporç.PDF"));
    assert!(!matches("rapor?.pdf", CaseMode::Unicode, "rapor22.pdf"));
    assert!(matches("ra*or?*.pdf", CaseMode::Unicode, "rapor2_2026.pdf"));
    assert!(matches("**", CaseMode::Unicode, "a"));
}

#[test]
fn turkish_case_equivalence_is_not_accent_stripping() {
    let mode = CaseMode::Turkish;
    assert!(matches("istanbul", mode, "İSTANBUL.txt"));
    assert!(matches("ışık", mode, "IŞIK.txt"));
    assert!(matches("IŞIK", mode, "ışık.txt"));
    assert!(!matches("işik", mode, "IŞIK.txt"));
    assert!(matches("ÇÖZÜM", mode, "çözüm.txt"));
    assert!(!matches("cozum", mode, "çözüm.txt"));
    assert!(!matches("PDF", CaseMode::Sensitive, "a.pdf"));
    assert!(matches("ext:PDF", CaseMode::Sensitive, "a.PDF"));
    assert!(!matches("ext:PDF", CaseMode::Sensitive, "a.pdf"));
}

#[test]
fn turkish_keys_are_prepared_only_when_different() {
    let shared = NameKeys::new("Çözüm.pdf");
    assert_eq!(shared.unicode(), shared.turkish());
    assert_eq!(shared.bytes.len(), shared.unicode_len);
    let distinct = NameKeys::new("IŞIK-İSTANBUL");
    assert_eq!(distinct.unicode(), "işik-i\u{307}stanbul");
    assert_eq!(distinct.turkish(), "ışık-istanbul");
    assert_eq!(
        distinct.bytes.len(),
        distinct.unicode().len() + distinct.turkish().len()
    );
}

#[test]
fn query_limits_and_malformed_input() {
    for invalid in [
        "ext:",
        "ext:pdf,",
        "ext:pdf ext:xlsx",
        "ext:../pdf",
        "ext:a.b",
        "abc\"def",
        "\"\"",
        "\"not closed",
        "\"abc\"def",
        "unknown:pdf",
    ] {
        assert!(
            NameQuery::parse(invalid, CaseMode::Unicode).is_err(),
            "{invalid}"
        );
    }
    assert!(NameQuery::parse("   ", CaseMode::Unicode)
        .unwrap()
        .is_empty());
    assert!(matches!(
        NameQuery::parse(&"x".repeat(MAX_QUERY_UNITS + 1), CaseMode::Unicode),
        Err(QueryError::TooLong)
    ));
    assert!(matches!(
        NameQuery::parse(&"x ".repeat(MAX_TERMS + 1), CaseMode::Unicode),
        Err(QueryError::TooManyTerms)
    ));
    let extension_list = format!("ext:{}", ["pdf"; MAX_EXTENSIONS + 1].join(","));
    assert!(matches!(
        NameQuery::parse(&extension_list, CaseMode::Unicode),
        Err(QueryError::TooManyTerms)
    ));
}

#[test]
fn compiled_visitor_keeps_order_and_cancellation() {
    let mut index = SearchIndex::new();
    let first = PathBuf::from("b2026.pdf");
    let second = PathBuf::from("a2026.pdf");
    index.insert(first.clone());
    index.insert(PathBuf::from("c2026.jpg"));
    index.insert(second.clone());
    let query = NameQuery::parse("2026 ext:pdf", CaseMode::Unicode).unwrap();
    let mut results = Vec::new();
    assert_eq!(
        index.visit_query(
            &query,
            || false,
            |path| {
                results.push(path.to_path_buf());
                true
            }
        ),
        MatchVisit::Complete
    );
    assert_eq!(results, vec![first, second]);
    for _ in 0..1024 {
        index.insert(PathBuf::from("sample.txt"));
    }
    let missing = NameQuery::parse("absent*?", CaseMode::Unicode).unwrap();
    let mut calls = 0;
    assert_eq!(
        index.visit_query(
            &missing,
            || {
                calls += 1;
                calls >= 3
            },
            |_| panic!("unexpected match")
        ),
        MatchVisit::Cancelled
    );
}

// Compare the iterative matcher against a simple dynamic-programming oracle
// on all small patterns, including multibyte scalars.
#[test]
fn wildcard_agrees_with_small_exhaustive_oracle() {
    fn sequences(alphabet: &[char], max: usize) -> Vec<String> {
        let mut all = vec![String::new()];
        let mut level = vec![String::new()];
        for _ in 0..max {
            level = level
                .iter()
                .flat_map(|prefix| alphabet.iter().map(move |ch| format!("{prefix}{ch}")))
                .collect();
            all.extend(level.iter().cloned());
        }
        all
    }
    fn oracle(pattern: &str, name: &str) -> bool {
        let name: Vec<_> = name.chars().collect();
        let mut row = vec![false; name.len() + 1];
        row[0] = true;
        for token in pattern.chars() {
            let mut next = vec![false; name.len() + 1];
            next[0] = token == '*' && row[0];
            for i in 1..=name.len() {
                next[i] = if token == '*' {
                    row[i] || next[i - 1]
                } else {
                    row[i - 1] && (token == '?' || token == name[i - 1])
                };
            }
            row = next;
        }
        row[name.len()]
    }
    let patterns = sequences(&['a', 'ç', '*', '?'], 4);
    let names = sequences(&['a', 'ç'], 4);
    for pattern in patterns {
        for name in &names {
            assert_eq!(
                glob(&pattern, name),
                oracle(&pattern, name),
                "{pattern:?} {name:?}"
            );
        }
    }
}

#[test]
#[ignore = "explicit release-profile synthetic benchmark"]
fn benchmark_advanced_query() {
    use std::time::Instant;
    const ROWS: usize = 250_000;
    let mut index = SearchIndex::new();
    for ordinal in 0..ROWS {
        let name = if ordinal % 2 == 0 {
            format!("RAPOR_{ordinal:06}_2026.PDF")
        } else {
            format!("IŞIK_{ordinal:06}.txt")
        };
        index.insert(PathBuf::from(name));
    }
    for (label, query, case, expected) in [
        ("substring", "rapor", CaseMode::Unicode, ROWS / 2),
        (
            "terms_ext",
            "rapor 2026 ext:pdf",
            CaseMode::Unicode,
            ROWS / 2,
        ),
        ("suffix_glob", "*.pdf", CaseMode::Unicode, ROWS / 2),
        ("turkish", "ışık", CaseMode::Turkish, ROWS / 2),
        ("absent", "absent ext:pdf", CaseMode::Unicode, 0),
    ] {
        let compiled = NameQuery::parse(query, case).unwrap();
        let mut samples = Vec::new();
        for _ in 0..7 {
            let start = Instant::now();
            let mut count = 0;
            assert_eq!(
                index.visit_query(
                    &compiled,
                    || false,
                    |_| {
                        count += 1;
                        true
                    }
                ),
                MatchVisit::Complete
            );
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(count, expected);
        }
        samples.sort_by(f64::total_cmp);
        println!("BENCH advanced_query case={label} rows={ROWS} matches={expected} p50_ms={:.4} max_ms={:.4} samples={} os={}", samples[samples.len() / 2], samples[samples.len() - 1], samples.len(), std::env::consts::OS);
    }
}
